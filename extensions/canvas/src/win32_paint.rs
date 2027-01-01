//! The picture: Direct2D and DirectWrite draw into a bitmap of the memory, and GDI copies that
//! to where Windows wants it. So the same goes to the screen and into a picture that
//! `PrintWindow` or `WM_PRINT` takes, and nothing flickers. Direct2D does it without the
//! graphics card, from which the picture would have to come back each time.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::{COLORREF, D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_WINDING, D2D1_PIXEL_FORMAT,
    ID2D1SimplifiedGeometrySink,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1CreateFactory, ID2D1Brush,
    ID2D1DCRenderTarget, ID2D1Factory, ID2D1PathGeometry, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_METRICS, DWRITE_GLYPH_RUN,
    DWRITE_GLYPH_RUN_DESCRIPTION, DWRITE_MATRIX, DWRITE_MEASURING_MODE, DWRITE_STRIKETHROUGH,
    DWRITE_TEXT_METRICS, DWRITE_UNDERLINE, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteInlineObject, IDWritePixelSnapping_Impl, IDWriteTextLayout,
    IDWriteTextRenderer, IDWriteTextRenderer_Impl,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, COLOR_BTNSHADOW, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, DrawFocusRect,
    GetBkColor, GetObjectW, GetSysColor, GetTextColor, HDC, HGDIOBJ, LOGFONTW, SRCCOPY,
    SYS_COLOR_INDEX, SelectObject, SetBkColor, SetTextColor,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{BOOL, IUnknown, Ref, Result, w};
use windows_core::implement;
use windows_numerics::{Matrix3x2, Vector2};

use super::{is_enabled, scale_of, send};
use crate::library::{CanvasShape, ShapeColor};

pub struct Painter {
    factory: ID2D1Factory,
    texts: IDWriteFactory,
    round: ID2D1StrokeStyle,
    /// Made with the first picture, and again when it is lost.
    target: RefCell<Option<ID2D1DCRenderTarget>>,
    /// That of a Label, a font of GDI, which Nativane gives every widget that has none. 0 is
    /// that of the messages of Windows, which is the same.
    font: Cell<isize>,
    /// The font that was there last, by what Windows says of it.
    look: Cell<Option<LOGFONTW>>,
    /// Has the next picture fail as if the device were gone.
    #[cfg(test)]
    pub is_lost: Cell<bool>,
}

/// A bitmap in the memory with its context, both of which end with it.
struct Sheet(HDC, HGDIOBJ);

impl Sheet {
    fn new([width, height]: [i32; 2]) -> Result<Sheet> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative for lines from the top.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `info` lives until the call returns, and nobody uses the address of the
        // pixels. What the calls return is freed once, when this is dropped.
        unsafe {
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            let context = CreateCompatibleDC(None);
            SelectObject(context, bitmap.into());
            Ok(Sheet(context, bitmap.into()))
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: both are those of `new`. The bitmap is free once its context is gone.
        unsafe {
            let _ = DeleteDC(self.0);
            let _ = DeleteObject(self.1);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    // Without what ends it in C, as with the text of a Label.
    text.encode_utf16().filter(|unit| *unit != 0).collect()
}

fn point([x, y]: [f64; 2]) -> Vector2 {
    Vector2 {
        x: x as f32,
        y: y as f32,
    }
}

impl Painter {
    pub fn new() -> Result<Painter> {
        // SAFETY: the calls take constants, and structures that live until they return.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let round = D2D1_STROKE_STYLE_PROPERTIES {
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                ..Default::default()
            };
            Ok(Painter {
                round: factory.CreateStrokeStyle(&round, None)?,
                factory,
                texts: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                target: RefCell::default(),
                font: Cell::default(),
                look: Cell::default(),
                #[cfg(test)]
                is_lost: Cell::default(),
            })
        }
    }

    pub fn font(&self) -> isize {
        self.font.get()
    }

    /// Takes a font of GDI, and returns whether it looks different.
    pub fn set_font(&self, font: isize) -> bool {
        self.font.set(font);
        let look = Self::look_of(font);
        let same = |a: &LOGFONTW, b: &LOGFONTW| {
            let numbers = |of: &LOGFONTW| (of.lfHeight, of.lfWeight, of.lfItalic, of.lfCharSet);
            numbers(a) == numbers(b) && a.lfFaceName == b.lfFaceName
        };
        let before = self.look.replace(look);
        !before.zip(look).is_some_and(|(a, b)| same(&a, &b))
    }

    fn look_of(font: isize) -> Option<LOGFONTW> {
        let mut look = LOGFONTW::default();
        let size = size_of::<LOGFONTW>() as i32;
        let into = (&raw mut look).cast::<c_void>();
        // SAFETY: writes so many bytes into `look`, or none for a font that is gone.
        let count = unsafe { GetObjectW(HGDIOBJ(font as *mut c_void), size, Some(into)) };
        (count == size).then_some(look)
    }

    /// A text in the font of a Label, or in another size of it. Its letters are as wide as GDI
    /// has them, which draws the Labels.
    fn layout(&self, text: &str, size: f64, dpi: u32) -> Result<IDWriteTextLayout> {
        let scale = scale_of(dpi);
        let look = Self::look_of(self.font.get()).unwrap_or_else(|| message_font(dpi));
        // SAFETY: the calls take texts and structures that live until they return.
        unsafe {
            let font = self.texts.GetGdiInterop()?.CreateFontFromLOGFONT(&look)?;
            let names = font.GetFontFamily()?.GetFamilyNames()?;
            let mut name = vec![0; names.GetStringLength(0)? as usize + 1];
            names.GetString(0, &mut name)?;
            let size = match size > 0.0 {
                true => size,
                false => in_pixels(&look, &font) / scale,
            };
            let name = windows::core::PCWSTR(name.as_ptr());
            let (weight, style, stretch) = (font.GetWeight(), font.GetStyle(), font.GetStretch());
            let format = self.texts.CreateTextFormat(
                name,
                None,
                weight,
                style,
                stretch,
                size as f32,
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            self.texts.CreateGdiCompatibleTextLayout(
                &wide(text),
                &format,
                0.0,
                0.0,
                scale as f32,
                None,
                false,
            )
        }
    }

    pub fn measure(&self, text: &str, size: f64, dpi: u32) -> Result<[f64; 2]> {
        let layout = self.layout(text, size, dpi)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: writes into `metrics`.
        unsafe { layout.GetMetrics(&mut metrics) }?;
        // A Label is as wide as its text with the spaces at the end.
        Ok([metrics.widthIncludingTrailingWhitespace, metrics.height].map(f64::from))
    }

    /// Draws this area of the window, and the ring, if there is one.
    pub fn paint(
        &self,
        window: HWND,
        onto: HDC,
        area: RECT,
        dpi: u32,
        shapes: &[CanvasShape],
        ring: Option<RECT>,
    ) {
        let size = [area.right - area.left, area.bottom - area.top];
        if size.iter().any(|length| *length <= 0) {
            return;
        }
        let Ok(sheet) = Sheet::new(size) else {
            return;
        };
        let palette = Palette::of(window, sheet.0);
        let is_lost = |done: &Result<()>| {
            let error = done.as_ref().err();
            error.is_some_and(|error| error.code() == D2DERR_RECREATE_TARGET)
        };
        let draw = || {
            let done = self.draw(&sheet, area, dpi, shapes, &palette);
            if done.is_err() {
                self.target.take();
            }
            done
        };
        let mut done = draw();
        if is_lost(&done) {
            // Once more on a new device.
            done = draw();
        }
        if done.is_err() {
            // The picture before stays, instead of an empty sheet, which is black.
            return;
        }
        // SAFETY: the calls take contexts, of which Windows refuses one that is none.
        unsafe {
            if let Some(mut ring) = ring {
                for (at, by) in [
                    (&mut ring.left, area.left),
                    (&mut ring.right, area.left),
                    (&mut ring.top, area.top),
                    (&mut ring.bottom, area.top),
                ] {
                    *at -= by;
                }
                // The dotted line of the controls of Windows.
                let _ = DrawFocusRect(sheet.0, &ring);
            }
            let (from, [width, height]) = (Some(sheet.0), size);
            let _ = BitBlt(
                onto, area.left, area.top, width, height, from, 0, 0, SRCCOPY,
            );
        }
    }

    fn target(&self) -> Result<ID2D1DCRenderTarget> {
        if let Some(target) = &*self.target.borrow() {
            return Ok(target.clone());
        }
        let how = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            // Nothing is seen through it, so letters can be as smooth as those of a Label.
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            ..Default::default()
        };
        // SAFETY: `how` lives until the call returns.
        let target = unsafe { self.factory.CreateDCRenderTarget(&how) }?;
        self.target.replace(Some(target.clone()));
        Ok(target)
    }

    fn draw(
        &self,
        sheet: &Sheet,
        area: RECT,
        dpi: u32,
        shapes: &[CanvasShape],
        palette: &Palette,
    ) -> Result<()> {
        let target = self.target()?;
        let whole = RECT {
            left: 0,
            top: 0,
            right: area.right - area.left,
            bottom: area.bottom - area.top,
        };
        let origin = [area.left, area.top].map(|at| -f64::from(at) / scale_of(dpi));
        // SAFETY: the context is that of the sheet, which lives until this returns, and what
        // the calls point to does too. Each `BeginDraw` has its `EndDraw`.
        unsafe {
            target.BindDC(sheet.0, &whole)?;
            target.SetDpi(dpi as f32, dpi as f32);
            target.BeginDraw();
            target.SetTransform(&moved(origin));
            target.Clear(Some(&palette.background()));
            for shape in shapes {
                // What cannot be drawn is no reason to leave out the rest.
                let _ = self.draw_shape(&target, shape, palette, dpi, origin);
            }
            let veil = palette.veil();
            let veil = veil.and_then(|veil| target.CreateSolidColorBrush(&veil, None).ok());
            if let Some(brush) = veil {
                target.SetTransform(&moved([0.0; 2]));
                let [width, height] =
                    [whole.right, whole.bottom].map(|end| f64::from(end) / scale_of(dpi));
                target.FillRectangle(&rect([0.0, 0.0, width, height]), &brush);
            }
            let done = target.EndDraw(None, None);
            #[cfg(test)]
            if self.is_lost.take() {
                return Err(D2DERR_RECREATE_TARGET.into());
            }
            done
        }
    }

    fn draw_shape(
        &self,
        target: &ID2D1DCRenderTarget,
        shape: &CanvasShape,
        palette: &Palette,
        dpi: u32,
        origin: [f64; 2],
    ) -> Result<()> {
        let brush = |color: [ShapeColor; 2], opacity: f64| -> Result<ID2D1Brush> {
            let color = palette.color(color, opacity);
            // SAFETY: the colour lives until the call returns.
            Ok(unsafe { target.CreateSolidColorBrush(&color, None) }?.into())
        };
        match *shape {
            CanvasShape::Rect {
                color,
                opacity,
                width,
                frame,
            } => rounded(target, &brush(color, opacity)?, width, frame, 0.0),
            CanvasShape::RoundRect {
                color,
                opacity,
                width,
                frame,
                radius,
            } => rounded(target, &brush(color, opacity)?, width, frame, radius),
            CanvasShape::Circle {
                color,
                opacity,
                width,
                center,
                radius,
            } if radius >= 0.0 => {
                let brush = brush(color, opacity)?;
                let circle = D2D1_ELLIPSE {
                    point: point(center),
                    radiusX: radius as f32,
                    radiusY: radius as f32,
                };
                // SAFETY: `circle` lives until the calls return.
                unsafe {
                    if width < 0.0 {
                        target.FillEllipse(&circle, &brush);
                    } else if width > 0.0 {
                        target.DrawEllipse(&circle, &brush, width as f32, None);
                    }
                }
            }
            CanvasShape::Polyline {
                color,
                opacity,
                width,
                ref points,
            } => self.lines(target, &brush(color, opacity)?, width, points, false)?,
            CanvasShape::Polygon {
                color,
                opacity,
                width,
                ref points,
            } => self.lines(target, &brush(color, opacity)?, width, points, true)?,
            CanvasShape::Text {
                color,
                opacity,
                width,
                at,
                size,
                ref text,
            } => {
                let (layout, brush) = (self.layout(text, size, dpi)?, brush(color, opacity)?);
                let none = D2D1_DRAW_TEXT_OPTIONS_NONE;
                if width < 0.0 {
                    // SAFETY: takes objects that live until it returns.
                    unsafe { target.DrawTextLayout(point(at), &layout, &brush, none) };
                } else if width > 0.0 {
                    self.outline(target, &layout, &brush, width, at, origin)?;
                }
            }
            CanvasShape::Circle { .. } | CanvasShape::Part { .. } => {}
        }
        Ok(())
    }

    fn lines(
        &self,
        target: &ID2D1DCRenderTarget,
        brush: &ID2D1Brush,
        line: f64,
        points: &[[f64; 2]],
        is_closed: bool,
    ) -> Result<()> {
        let [first, rest @ ..] = points else {
            return Ok(());
        };
        let rest: Vec<Vector2> = rest.iter().map(|to| point(*to)).collect();
        // SAFETY: the calls take points that live until they return.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            sink.BeginFigure(point(*first), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&rest);
            sink.EndFigure(match is_closed {
                true => D2D1_FIGURE_END_CLOSED,
                false => D2D1_FIGURE_END_OPEN,
            });
            sink.Close()?;
            if line < 0.0 {
                target.FillGeometry(&path, brush, None);
            } else if line > 0.0 {
                target.DrawGeometry(&path, brush, line as f32, &self.round);
            }
        }
        Ok(())
    }

    /// Draws the outlines of the letters.
    fn outline(
        &self,
        target: &ID2D1DCRenderTarget,
        layout: &IDWriteTextLayout,
        brush: &ID2D1Brush,
        line: f64,
        at: [f64; 2],
        origin: [f64; 2],
    ) -> Result<()> {
        let letters = Letters {
            factory: self.factory.clone(),
            runs: Mutex::default(),
        };
        let letters = windows_core::ComObject::new(letters);
        // SAFETY: the calls take objects that live until they return.
        unsafe {
            let renderer: IDWriteTextRenderer = letters.to_interface();
            layout.Draw(None, &renderer, at[0] as f32, at[1] as f32)?;
            for (path, [x, y]) in letters.found() {
                target.SetTransform(&moved([origin[0] + x, origin[1] + y]));
                target.DrawGeometry(&path, brush, line as f32, &self.round);
            }
            target.SetTransform(&moved(origin));
        }
        Ok(())
    }
}

fn moved([x, y]: [f64; 2]) -> Matrix3x2 {
    Matrix3x2::translation(x as f32, y as f32)
}

fn rect([x, y, width, height]: [f64; 4]) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x as f32,
        top: y as f32,
        right: (x + width) as f32,
        bottom: (y + height) as f32,
    }
}

/// A rectangle, whose corners may be round. Its line lies on the edge.
fn rounded(
    target: &ID2D1DCRenderTarget,
    brush: &ID2D1Brush,
    line: f64,
    [x, y, width, height]: [f64; 4],
    radius: f64,
) {
    if width < 0.0 || height < 0.0 || radius < 0.0 {
        return;
    }
    let frame = rect([x, y, width, height]);
    let radius = radius.min(width.min(height) / 2.0) as f32;
    let round = D2D1_ROUNDED_RECT {
        rect: frame,
        radiusX: radius,
        radiusY: radius,
    };
    // SAFETY: the calls take what lives until they return.
    unsafe {
        match (line < 0.0, radius > 0.0) {
            (true, true) => target.FillRoundedRectangle(&round, brush),
            (true, false) => target.FillRectangle(&frame, brush),
            _ if line == 0.0 => {}
            (false, true) => target.DrawRoundedRectangle(&round, brush, line as f32, None),
            (false, false) => target.DrawRectangle(&frame, brush, line as f32, None),
        }
    }
}

/// Takes the letters of a text as paths, each run with the place where it begins. The lock is
/// only for the macro, which wants what any thread could have.
#[implement(IDWriteTextRenderer)]
struct Letters {
    factory: ID2D1Factory,
    runs: Mutex<Vec<(ID2D1PathGeometry, [f64; 2])>>,
}

impl Letters {
    fn found(&self) -> Vec<(ID2D1PathGeometry, [f64; 2])> {
        std::mem::take(&mut *self.runs.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl IDWritePixelSnapping_Impl for Letters_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(&self, _: *const c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        let same = DWRITE_MATRIX {
            m11: 1.0,
            m22: 1.0,
            ..Default::default()
        };
        // SAFETY: DirectWrite gives a place for the answer.
        unsafe { transform.write(same) };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Letters_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        // SAFETY: the run and its lists are there until this returns, and have as many
        // entries as it says.
        unsafe {
            let Some(run) = run.as_ref() else {
                return Ok(());
            };
            let Some(face) = &*run.fontFace else {
                return Ok(());
            };
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            let into: ID2D1SimplifiedGeometrySink = windows::core::Interface::cast(&sink)?;
            face.GetGlyphRunOutline(
                run.fontEmSize,
                run.glyphIndices,
                Some(run.glyphAdvances),
                Some(run.glyphOffsets),
                run.glyphCount,
                run.isSideways.as_bool(),
                run.bidiLevel % 2 == 1,
                &into,
            )?;
            sink.Close()?;
            let mut found = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
            found.push((path, [x, y].map(f64::from)));
        }
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}

/// The height of a font without the room above, which is what DirectWrite calls its size.
fn in_pixels(look: &LOGFONTW, font: &windows::Win32::Graphics::DirectWrite::IDWriteFont) -> f64 {
    let height = f64::from(look.lfHeight);
    if height < 0.0 {
        return -height;
    }
    // That of a line, or none.
    let mut metrics = DWRITE_FONT_METRICS::default();
    // SAFETY: writes into `metrics`.
    unsafe { font.GetMetrics(&mut metrics) };
    let line = f64::from(metrics.ascent) + f64::from(metrics.descent);
    let height = if height == 0.0 { 16.0 } else { height };
    height * f64::from(metrics.designUnitsPerEm) / line.max(1.0)
}

/// The font of the messages of Windows, which Labels have.
pub fn message_font(dpi: u32) -> LOGFONTW {
    let mut all = wm::NONCLIENTMETRICSW {
        cbSize: size_of::<wm::NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    let action = wm::SPI_GETNONCLIENTMETRICS.0;
    let into = (&raw mut all).cast();
    // SAFETY: `all` says how large it is, and is there for the call to write into.
    let _ = unsafe { SystemParametersInfoForDpi(action, all.cbSize, Some(into), 0, dpi) };
    all.lfMessageFont
}

/// The colours of the present look, as `nativane-win32` has them.
struct Palette {
    is_dark: bool,
    is_contrast: bool,
    is_enabled: bool,
    /// Accent, text, muted, background and separator.
    roles: [COLORREF; 5],
}

/// How much is left of a colour that is disabled: as much as of the text of a Label.
const FADED: f32 = 0.55;

impl Palette {
    /// `context` is one to ask with, which has the colours that it had when this returns.
    fn of(window: HWND, context: HDC) -> Palette {
        // SAFETY: take handles and constants. Windows refuses what is none.
        let of = |index: SYS_COLOR_INDEX| COLORREF(unsafe { GetSysColor(index) });
        // The window around says what a Label in it would have.
        let (text, background) = unsafe {
            let plain = (GetTextColor(context), GetBkColor(context));
            let around = wm::GetAncestor(window, wm::GA_PARENT);
            let (context_, own) = (context.0 as usize, window.0 as isize);
            send(around, wm::WM_CTLCOLORSTATIC, context_, own);
            let found = (GetTextColor(context), GetBkColor(context));
            SetTextColor(context, plain.0);
            SetBkColor(context, plain.1);
            found
        };
        let is_enabled = is_enabled(window);
        let (is_dark, is_contrast) = (light(text) > light(background), high_contrast());
        let gray = match is_dark && !is_contrast {
            true => COLORREF(0x00a0_a0a0),
            false => of(COLOR_GRAYTEXT),
        };
        let mut roles = [
            match is_contrast {
                true => of(COLOR_HIGHLIGHT),
                false => accent(is_dark),
            },
            text,
            gray,
            background,
            match (is_contrast, is_dark) {
                (true, _) => text,
                (false, true) => COLORREF(0x0050_5050),
                (false, false) => of(COLOR_BTNSHADOW),
            },
        ];
        if is_contrast && !is_enabled {
            // A contrast theme has one colour for all that is disabled.
            for role in [0, 1, 4] {
                roles[role] = gray;
            }
        }
        Palette {
            is_dark,
            is_contrast,
            is_enabled,
            roles,
        }
    }

    fn color(&self, [light, dark]: [ShapeColor; 2], opacity: f64) -> D2D1_COLOR_F {
        let opacity = opacity.clamp(0.0, 1.0) as f32;
        match if self.is_dark { dark } else { light } {
            // The drawing was refused if there is no such role.
            ShapeColor::Role(role) => {
                let role = self.roles.get(role.saturating_sub(1) as usize);
                colored(role.copied().unwrap_or_default(), opacity)
            }
            ShapeColor::Rgba(code) => {
                let [r, g, b, a] = code.to_be_bytes().map(|part| f32::from(part) / 255.0);
                let is_faded = self.is_contrast && !self.is_enabled;
                let left = if is_faded { FADED } else { 1.0 };
                let a = a * opacity * left;
                D2D1_COLOR_F { r, g, b, a }
            }
        }
    }

    fn background(&self) -> D2D1_COLOR_F {
        colored(self.roles[3], 1.0)
    }

    /// What lies over a canvas that is disabled: as the background has one colour, this is the
    /// same as if all had been drawn more faintly at once.
    fn veil(&self) -> Option<D2D1_COLOR_F> {
        let is_faded = !self.is_enabled && !self.is_contrast;
        is_faded.then(|| colored(self.roles[3], 1.0 - FADED))
    }
}

fn parts_of(color: COLORREF) -> [f32; 3] {
    [0, 8, 16].map(|shift| ((color.0 >> shift) & 0xff) as f32 / 255.0)
}

fn colored(color: COLORREF, a: f32) -> D2D1_COLOR_F {
    let [r, g, b] = parts_of(color);
    D2D1_COLOR_F { r, g, b, a }
}

fn light(color: COLORREF) -> f32 {
    let [red, green, blue] = parts_of(color);
    0.299 * red + 0.587 * green + 0.114 * blue
}

/// Whether the user has chosen a contrast theme.
fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let (size, into) = (contrast.cbSize, (&raw mut contrast).cast());
    let action = wm::SPI_GETHIGHCONTRAST;
    // SAFETY: `contrast` says how large it is, and is there for the call to write into.
    let is_known =
        unsafe { wm::SystemParametersInfoW(action, size, Some(into), Default::default()) };
    is_known.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// The shade of the user's accent colour that the settings of Windows have: a dark one where
/// the look is light, a light one where it is dark. That of a new Windows if it says none.
fn accent(is_dark: bool) -> COLORREF {
    // Eight shades of four bytes each, red first, from the lightest on.
    let mut shades = [0_u8; 32];
    let mut size = shades.len() as u32;
    let into = Some(shades.as_mut_ptr().cast());
    // SAFETY: the names are constants, and the bytes and their number are there for the call
    // to write into.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            into,
            Some(&mut size),
        )
    };
    if found.is_err() || size < 20 {
        return COLORREF(if is_dark { 0x00ff_c24c } else { 0x00c0_6700 });
    }
    // The second lightest, and the first that is darker than the colour itself.
    let from = if is_dark { 4 } else { 16 };
    let part = |at: usize| u32::from(shades[from + at]);
    COLORREF(part(0) | part(1) << 8 | part(2) << 16)
}
