//! The picture of an Image: decoded by Image I/O, and drawn in a view of its own.
//!
//! An `NSImage` would take its size from the resolution that the file names, turn it by
//! itself or not, and decode it when it is drawn.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;

use nativane_core::{Bytes, ImageFile, ImageFileError, ImageFit, ShownFile, Size};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAccessibility, NSAccessibilityImageRole, NSGraphicsContext, NSView};
use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFRetained};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGColorSpaceModel,
    CGContext, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
    CGInterpolationQuality, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use objc2_image_io::{CGImageSource, kCGImageSourceShouldCache};

/// A picture that is decoded and upright.
pub(crate) type Picture = CFRetained<CGImage>;

/// How its pixels are stored: blue, green, red and how opaque they are, which the others
/// are multiplied with. No other way is faster to draw.
const LAYOUT: CGBitmapInfo = CGBitmapInfo::from_bits_retain(
    CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0,
);

/// Memory for as many bytes, or `None` where there is not enough.
fn room(length: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).ok()?;
    bytes.resize(length, 0);
    Some(bytes)
}

/// The picture in a file, upright, or why there is none. For any thread.
pub(crate) fn decode(header: ImageFile, file: &Bytes) -> Result<Picture, ImageFileError> {
    use ImageFileError::{Content, Memory};

    let (width, height) = header.stored();
    let (width, height) = (width as usize, height as usize);
    let row = width * 4;
    // SAFETY: the keys are those of the system, and the value is one that they take.
    let image = unsafe {
        let never = CFBoolean::new(false);
        // What it decodes goes right into the pixels below, and is not kept.
        let options = CFDictionary::from_slices(&[kCGImageSourceShouldCache], &[never]);
        let source = CGImageSource::with_data(&CFData::from_bytes(file), Some(options.as_opaque()));
        source.and_then(|source| source.image_at_index(0, Some(options.as_opaque())))
    };
    let image = image.ok_or(Content)?;
    if (CGImage::width(Some(&image)), CGImage::height(Some(&image))) != (width, height) {
        return Err(Content);
    }
    let image = decoded(&image).ok_or(Content)?;
    let space = color_space(&image).ok_or(Content)?;
    let mut pixels = room(row * height).ok_or(Memory)?;
    {
        // SAFETY: there are as many bytes as it is told, and nobody else uses them until
        // the context ends with this block.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                width,
                height,
                8,
                row,
                Some(&space),
                LAYOUT.bits(),
            )
        };
        let context = context.ok_or(Content)?;
        let all = NSRect::new(NSPoint::ZERO, NSSize::new(width as f64, height as f64));
        CGContext::draw_image(Some(&context), all, Some(&image));
    }
    drop(image);
    if header.is_turned() {
        pixels = header.turn::<4>(&pixels, row).ok_or(Memory)?;
    }
    let (width, height) = header.shown();
    // It has nothing to refuse, so only memory can be missing.
    image_of(pixels, width as usize, height as usize, &space).ok_or(Memory)
}

/// A picture with the pixels that this one gets from its file. `None` if there are none:
/// only here Image I/O says that it cannot decode them.
fn decoded(image: &CGImage) -> Option<Picture> {
    let provider = CGImage::data_provider(Some(image));
    let pixels = CGDataProvider::data(provider.as_deref())?;
    let provider = CGDataProvider::with_cf_data(Some(&pixels));
    let image = Some(image);
    // SAFETY: the pixels are those that the picture has described itself, in the same way.
    unsafe {
        CGImage::new(
            CGImage::width(image),
            CGImage::height(image),
            CGImage::bits_per_component(image),
            CGImage::bits_per_pixel(image),
            CGImage::bytes_per_row(image),
            CGImage::color_space(image).as_deref(),
            CGImage::bitmap_info(image),
            provider.as_deref(),
            CGImage::decode(image),
            false,
            CGImage::rendering_intent(image),
        )
    }
}

/// The colours in which the pixels are stored: those of the file, if they are red, green
/// and blue, so that none is lost.
fn color_space(image: &CGImage) -> Option<CFRetained<CGColorSpace>> {
    let own = CGImage::color_space(Some(image));
    let own = own.filter(|space| {
        CGColorSpace::model(Some(space)) == CGColorSpaceModel::RGB && space.supports_output()
    });
    // SAFETY: a constant of the system.
    own.or_else(|| CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })))
}

/// A picture with these pixels, without a copy.
fn image_of(pixels: Vec<u8>, width: usize, height: usize, space: &CGColorSpace) -> Option<Picture> {
    unsafe extern "C-unwind" fn release(
        pixels: *mut c_void,
        _: std::ptr::NonNull<c_void>,
        _: usize,
    ) {
        // SAFETY: it is what was handed over below, once.
        drop(unsafe { Box::from_raw(pixels.cast::<Vec<u8>>()) });
    }
    let (start, length) = (pixels.as_ptr().cast(), pixels.len());
    let owner = Box::into_raw(Box::new(pixels)).cast();
    // SAFETY: the pixels stay where they are until they are released, on any thread. If
    // there is no provider, nobody has them, and they are lost with the memory that was
    // missing for it.
    unsafe {
        let provider = CGDataProvider::with_data(owner, start, length, Some(release))?;
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            Some(space),
            LAYOUT,
            Some(&provider),
            std::ptr::null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

/// What an [`ImageView`] shows.
pub(crate) struct Shown {
    file: RefCell<Option<ShownFile<Picture>>>,
    fit: Cell<ImageFit>,
}

define_class!(
    /// The view of an Image.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Shown]
    pub(crate) struct ImageView;

    impl ImageView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            super::classes::guard(|| self.draw());
        }

        /// The mouse goes through it to what is behind it.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

impl ImageView {
    pub fn new(main: MainThreadMarker) -> Retained<ImageView> {
        let this = ImageView::alloc(main).set_ivars(Shown {
            file: RefCell::default(),
            fit: Cell::new(ImageFit::Contain),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<ImageView> = unsafe { msg_send![super(this), init] };
        this.setClipsToBounds(true);
        // SAFETY: a constant of the system.
        this.setAccessibilityRole(Some(unsafe { NSAccessibilityImageRole }));
        this.name("", "");
        this
    }

    /// Without a name it is decoration, which screen readers pass over.
    pub fn name(&self, name: &str, description: &str) {
        let text = |text: &str| (!text.is_empty()).then(|| NSString::from_str(text));
        self.setAccessibilityElement(!name.is_empty());
        self.setAccessibilityLabel(text(name).as_deref());
        self.setAccessibilityHelp(text(description).as_deref());
    }

    pub fn file(&self) -> Option<ShownFile<Picture>> {
        self.ivars().file.borrow().clone()
    }

    pub fn set_file(&self, file: Option<ShownFile<Picture>>) {
        self.ivars().file.replace(file);
        self.setNeedsDisplay(true);
    }

    pub fn set_fit(&self, fit: ImageFit) {
        self.ivars().fit.set(fit);
        self.setNeedsDisplay(true);
    }

    fn draw(&self) -> Option<()> {
        let file = self.file()?;
        let (header, picture) = (file.picture()?, file.decoded()?);
        let bounds = self.bounds();
        let frame = Size {
            width: bounds.size.width,
            height: bounds.size.height,
        };
        let place = header.place(self.ivars().fit.get(), frame);
        let place = NSRect::new(
            NSPoint::new(place.x, place.y),
            NSSize::new(place.width, place.height),
        );
        // Whole pixels, so that one that is as large as in the file stays sharp. It lies
        // in the middle, so it is the same whether the view counts from above or below.
        let place = self.convertRectToBacking(place);
        let edge = |start: f64, extent: f64| {
            let first = start.round();
            (first, (start + extent).round() - first)
        };
        let (x, width) = edge(place.origin.x, place.size.width);
        let (y, height) = edge(place.origin.y, place.size.height);
        let place = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        let size = (
            CGImage::width(Some(&picture)),
            CGImage::height(Some(&picture)),
        );
        // AppKit would smooth also what is as large as in the file.
        let quality = if (width, height) == (size.0 as f64, size.1 as f64) {
            CGInterpolationQuality::None
        } else {
            CGInterpolationQuality::High
        };
        let place = self.convertRectFromBacking(place);

        let context = NSGraphicsContext::currentContext()?.CGContext();
        CGContext::save_g_state(Some(&context));
        CGContext::clip_to_rect(Some(&context), bounds);
        CGContext::set_interpolation_quality(Some(&context), quality);
        CGContext::draw_image(Some(&context), place, Some(&picture));
        CGContext::restore_g_state(Some(&context));
        Some(())
    }
}
