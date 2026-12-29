//! The picture of an Image: decoded and scaled by the Windows Imaging Component,
//! and drawn here.
//!
//! GDI draws pixels as large as they are, or scales them badly. So a picture is
//! scaled to the size that it has on the screen, and laid over the background.

use std::sync::Arc;

use nativane_core::{Bytes, ImageFile, ImageFileError};
use windows::Win32::Foundation::{
    E_INVALIDARG, E_OUTOFMEMORY, RECT, WINCODEC_ERR_PALETTEUNAVAILABLE,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, ExcludeClipRect, GetClipBox, HDC,
    RestoreDC, SaveDC, SetDIBitsToDevice,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource,
    IWICBitmapSource_Impl, IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
    WICRect,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{GUID, Ref, Result};
use windows_core::implement;

use super::{Area, Theme};

/// A picture, line after line from the top without gaps, each pixel blue, green, red
/// and how opaque it is, which the others are multiplied with.
#[derive(Debug)]
pub(crate) struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// COM on another thread than that of the interface, for as long as this lives.
struct Com(bool);

impl Com {
    fn new() -> Com {
        // SAFETY: takes a constant.
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: goes with the successful call in `new`, on the same thread, as
            // `decode_beside` does not hand this on.
            unsafe { CoUninitialize() };
        }
    }
}

fn factory() -> Result<IWICImagingFactory> {
    // SAFETY: the class is that of the interface.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Memory for as many bytes, or `None` where there is not enough.
fn room(length: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).ok()?;
    bytes.resize(length, 0);
    Some(bytes)
}

/// Whether a file is a PNG without its last chunk. Windows would show one that is cut
/// off with transparent or black pixels in place of those that are missing.
fn is_cut_off(file: &[u8]) -> bool {
    /// The name of the chunk and its check sum. It has no content.
    const END: &[u8] = b"IEND\xae\x42\x60\x82";
    file.starts_with(b"\x89PNG") && !file.windows(END.len()).rev().any(|part| part == END)
}

/// The pixels of the picture in a file as it is stored, into `pixels`. `false` if it
/// has another size than its header says.
fn copy_pixels(file: &Bytes, (width, height): (u32, u32), pixels: &mut [u8]) -> Result<bool> {
    // SAFETY: the file lives longer than the stream and what reads from it, which all
    // end with this block. The other pointers are only used during the calls.
    unsafe {
        let factory = factory()?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let how = WICDecodeMetadataCacheOnDemand;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), how)?;
        let frame = decoder.GetFrame(0)?;
        let (mut real_width, mut real_height) = (0, 0);
        frame.GetSize(&mut real_width, &mut real_height)?;
        if (real_width, real_height) != (width, height) {
            return Ok(false);
        }
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        converter.CopyPixels(std::ptr::null(), width * 4, pixels)?;
    }
    Ok(true)
}

/// The picture in a file, upright, or why there is none.
pub(crate) fn decode(
    header: ImageFile,
    file: &Bytes,
) -> std::result::Result<Picture, ImageFileError> {
    if is_cut_off(file) {
        return Err(ImageFileError::Content);
    }
    let (width, height) = header.stored();
    let row = width as usize * 4;
    let mut pixels = room(row * height as usize).ok_or(ImageFileError::Memory)?;
    match copy_pixels(file, (width, height), &mut pixels) {
        Ok(true) => {}
        // Also what the Imaging Component says for it.
        Err(error) if error.code() == E_OUTOFMEMORY => return Err(ImageFileError::Memory),
        Ok(false) | Err(_) => return Err(ImageFileError::Content),
    }
    if header.is_turned() {
        let turned = header.turn::<4>(&pixels, row);
        pixels = turned.ok_or(ImageFileError::Memory)?;
    }
    let (width, height) = header.shown();
    Ok(Picture {
        width,
        height,
        pixels,
    })
}

/// The same on a thread of its own.
pub(crate) fn decode_beside(
    header: ImageFile,
    file: &Bytes,
) -> std::result::Result<Picture, ImageFileError> {
    let _com = Com::new();
    decode(header, file)
}

/// A picture as the scaler of Windows reads it.
#[implement(IWICBitmapSource)]
struct Source(Arc<Picture>);

impl IWICBitmapSource_Impl for Source_Impl {
    fn GetSize(&self, width: *mut u32, height: *mut u32) -> Result<()> {
        if width.is_null() || height.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: by the contract of the interface, there is a place for both.
        unsafe {
            *width = self.0.width;
            *height = self.0.height;
        }
        Ok(())
    }

    fn GetPixelFormat(&self) -> Result<GUID> {
        Ok(GUID_WICPixelFormat32bppPBGRA)
    }

    fn GetResolution(&self, across: *mut f64, down: *mut f64) -> Result<()> {
        if across.is_null() || down.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: as in `GetSize`.
        unsafe {
            *across = 96.0;
            *down = 96.0;
        }
        Ok(())
    }

    fn CopyPalette(&self, _: Ref<IWICPalette>) -> Result<()> {
        Err(WINCODEC_ERR_PALETTEUNAVAILABLE.into())
    }

    fn CopyPixels(
        &self,
        part: *const WICRect,
        stride: u32,
        length: u32,
        buffer: *mut u8,
    ) -> Result<()> {
        // SAFETY: by the contract of the interface, it is a rectangle or nothing.
        let part = unsafe { part.as_ref() }.map(|part| Area {
            x: part.X,
            y: part.Y,
            width: part.Width,
            height: part.Height,
        });
        let part = part.unwrap_or_else(|| self.0.area());
        let is_within = part.x >= 0
            && part.y >= 0
            && part.width > 0
            && part.height > 0
            && part.width <= self.0.area().width - part.x
            && part.height <= self.0.area().height - part.y;
        let (stride, row) = (stride as usize, part.width.max(0) as usize * 4);
        let lines = part.height.max(1) as usize;
        if !is_within
            || buffer.is_null()
            || stride < row
            || (length as usize) < stride * (lines - 1) + row
        {
            return Err(E_INVALIDARG.into());
        }
        for (line, pixels) in self.0.lines(part).enumerate() {
            // SAFETY: by the contract of the interface, the buffer has `length` bytes,
            // in which this row lies, as was checked above.
            unsafe {
                let to = buffer.add(line * stride);
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), to, row);
            }
        }
        Ok(())
    }
}

impl Picture {
    fn area(&self) -> Area {
        // No picture is larger than 32,767 on a side.
        Area {
            x: 0,
            y: 0,
            width: self.width as i32,
            height: self.height as i32,
        }
    }

    /// The pixels of a part of it, which has to be within it, line after line.
    fn lines(&self, part: Area) -> impl Iterator<Item = &[u8]> {
        let row = self.width as usize * 4;
        let (start, end) = (part.x as usize * 4, (part.x + part.width) as usize * 4);
        let lines = part.y as usize..(part.y + part.height) as usize;
        lines.map(move |line| &self.pixels[line * row + start..line * row + end])
    }
}

/// A part of a picture that was scaled to a size, over the colour of the background.
#[derive(Debug)]
pub(crate) struct Scaled {
    size: (i32, i32),
    /// Which part it is, in pixels of the scaled picture.
    part: Area,
    background: u32,
    pixels: Vec<u8>,
}

impl Scaled {
    /// Scales a picture to a size, but only a part of it, over a colour.
    fn new(
        picture: &Arc<Picture>,
        size: (i32, i32),
        part: Area,
        background: u32,
    ) -> Option<Scaled> {
        let row = usize::try_from(part.width).ok()? * 4;
        let mut pixels = room(row * usize::try_from(part.height).ok()?)?;
        if size == (picture.area().width, picture.area().height) {
            // Each pixel as it is.
            for (to, from) in pixels.chunks_exact_mut(row).zip(picture.lines(part)) {
                to.copy_from_slice(from);
            }
        } else {
            let source: IWICBitmapSource = Source(Arc::clone(picture)).into();
            let rect = WICRect {
                X: part.x,
                Y: part.y,
                Width: part.width,
                Height: part.height,
            };
            // SAFETY: takes objects that live until the end, and a rectangle and a
            // buffer that it uses only during the call.
            unsafe {
                let scaler = factory().ok()?.CreateBitmapScaler().ok()?;
                let (width, height) = (size.0 as u32, size.1 as u32);
                // Smooth in both directions, and without the edges that a cubic one adds.
                let mode = WICBitmapInterpolationModeFant;
                scaler.Initialize(&source, width, height, mode).ok()?;
                scaler.CopyPixels(&rect, row as u32, &mut pixels).ok()?;
            }
        }
        // Blue, green and red, as the pixels have them.
        let behind = [16, 8, 0].map(|shift| background >> shift & 0xff);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let through = 255 - u32::from(pixel[3]);
            if through == 0 {
                continue;
            }
            for (channel, behind) in pixel.iter_mut().zip(behind) {
                let sum = u32::from(*channel) + (behind * through + 127) / 255;
                *channel = sum.min(255) as u8;
            }
        }
        Some(Scaled {
            size,
            part,
            background,
            pixels,
        })
    }
}

/// How many pixels of a picture on the screen are kept at most, so that it need not be
/// scaled for each part that has to be drawn again. More than there are on a screen is
/// scaled as far as it can be seen.
const MOST_KEPT: i64 = 4096 * 2304;

/// Draws a picture at a place in an area, which cuts it off, and the background
/// everywhere else. `kept` is what the last call for this area has left.
pub(crate) fn draw_image(
    context: HDC,
    area: Area,
    picture: Option<(&Arc<Picture>, Area)>,
    theme: &Theme,
    kept: &mut Option<Scaled>,
) {
    let mut seen = RECT::default();
    // SAFETY: the rectangle is there for the call to write into. Windows refuses a
    // context that is none.
    unsafe { GetClipBox(context, &mut seen) };
    let place = picture.map(|(_, place)| place.within(area));
    let shown = place.filter(|shown| shown.width > 0 && shown.height > 0);
    let (Some((picture, place)), Some(shown)) = (picture, shown) else {
        *kept = None;
        return theme.erase(context, area);
    };
    let is_kept = i64::from(shown.width) * i64::from(shown.height) <= MOST_KEPT;
    let part = if is_kept {
        shown
    } else {
        shown.within(seen.into())
    };
    if part.width <= 0 || part.height <= 0 {
        return theme.erase(context, area);
    }
    let of_picture = Area {
        x: part.x - place.x,
        y: part.y - place.y,
        ..part
    };
    let (size, background) = ((place.width, place.height), theme.colors.background().0);
    let is_same = |scaled: &Scaled| {
        (scaled.size, scaled.part, scaled.background) == (size, of_picture, background)
    };
    if !kept.as_ref().is_some_and(is_same) {
        *kept = None;
        *kept = Scaled::new(picture, size, of_picture, background);
    }
    let Some(scaled) = &*kept else {
        return theme.erase(context, area);
    };
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: part.width,
            // Negative for lines from the top.
            biHeight: -part.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let (width, height) = (part.width as u32, part.height as u32);
    let bits = scaled.pixels.as_ptr().cast();
    // SAFETY: there are four bytes for each pixel that the header speaks of, and both
    // live until the call returns. What is changed of the context is put back.
    unsafe {
        let lines = SetDIBitsToDevice(
            context,
            part.x,
            part.y,
            width,
            height,
            0,
            0,
            0,
            height,
            bits,
            &info,
            DIB_RGB_COLORS,
        );
        let before = SaveDC(context);
        if lines != 0 {
            ExcludeClipRect(
                context,
                part.x,
                part.y,
                part.x + part.width,
                part.y + part.height,
            );
        }
        theme.erase(context, area);
        let _ = RestoreDC(context, before);
    }
    if !is_kept {
        *kept = None;
    }
}
