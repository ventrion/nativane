//! The control of an Image: a widget that draws the picture where the core says.
//! A GtkPicture would place it by whole pixels, and ask for a size of its own.
//!
//! GTK decodes, into a texture that all Images with the same file share. A large
//! picture is decoded on a thread of GIO, and the Image shows nothing meanwhile.

use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gdk, gio, glib};
use nativane_core::{
    Bytes, ImageFile, ImageFileError, ImageFit, MeasureRequest, NodeId, ShownFile, Size,
};

use crate::backend::Shared;

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;
    use gtk4::{gdk, glib, graphene, gsk};
    use nativane_core::{ImageFit, ShownFile, Size};

    pub struct ImageView {
        pub(super) file: RefCell<Option<ShownFile<gdk::Texture>>>,
        pub(super) fit: Cell<ImageFit>,
        pub(super) is_named: Cell<bool>,
    }

    impl Default for ImageView {
        fn default() -> ImageView {
            ImageView {
                file: RefCell::default(),
                fit: Cell::new(ImageFit::Contain),
                is_named: Cell::new(false),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ImageView {
        const NAME: &'static str = "NativaneImage";
        type Type = super::ImageView;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk4::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for ImageView {}

    impl WidgetImpl for ImageView {
        fn map(&self) {
            self.parent_map();
            // Once this returns, GTK says that the widget is there for screen readers.
            let view = self.obj().downgrade();
            glib::spawn_future_local(async move {
                if let Some(view) = view.upgrade() {
                    view.tell_whether_named();
                }
            });
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let file = self.file.borrow();
            let Some(file) = file.as_ref() else {
                return;
            };
            let (Some(picture), Some(texture)) = (file.picture(), file.decoded()) else {
                return;
            };
            let size = Size {
                width: self.obj().width().into(),
                height: self.obj().height().into(),
            };
            let place = picture.place(self.fit.get(), size);
            let rect = |x, y, width, height| {
                graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
            };
            snapshot.push_clip(&rect(0.0, 0.0, size.width, size.height));
            let area = rect(place.x, place.y, place.width, place.height);
            let scale = f64::from(self.obj().scale_factor());
            if place.width * scale * 2.0 >= f64::from(texture.width()) {
                snapshot.append_texture(&*texture, &area);
            } else {
                // With mipmaps, so that one that gets much smaller does not flicker. The
                // renderer without a graphics card draws this as if the scale were 1.
                snapshot.append_scaled_texture(&*texture, gsk::ScalingFilter::Trilinear, &area);
            }
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct ImageView(ObjectSubclass<imp::ImageView>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl ImageView {
    pub(crate) fn new() -> ImageView {
        glib::Object::new()
    }

    pub(crate) fn set_fit(&self, fit: ImageFit) {
        self.imp().fit.set(fit);
        self.queue_draw();
    }

    pub(crate) fn set_named(&self, is_named: bool) {
        self.imp().is_named.set(is_named);
        self.tell_whether_named();
    }

    /// Without a name it is decoration, which screen readers pass over.
    fn tell_whether_named(&self) {
        let is_shown = self.is_mapped() && self.imp().is_named.get();
        self.update_state(&[gtk4::accessible::State::Hidden(!is_shown)]);
    }

    /// The file that it shows, if it has one.
    pub(crate) fn file(&self) -> Option<ShownFile<gdk::Texture>> {
        self.imp().file.borrow().clone()
    }

    pub(crate) fn is_broken(&self) -> bool {
        self.file()
            .is_some_and(|file| file.decode_error().is_some())
    }

    pub(crate) fn is_decoding(&self) -> bool {
        self.file().is_some_and(|file| file.is_decoding())
    }
}

/// Has an Image show a file.
pub(crate) fn set_file(shared: &Rc<Shared>, node: NodeId, view: &ImageView, file: &Bytes) {
    let now = |header| decode(header, file);
    let shown = shared.pictures.show(node, file, now, |header, shown| {
        let (shared, file) = (Rc::downgrade(shared), file.clone());
        let wanted = shown.upgrade().map(|shown| shown.wanted());
        let wanted = wanted.unwrap_or_default();
        // The pool starts a few at a time. One whose turn comes when nobody shows its
        // file any more is not decoded.
        let texture = gio::spawn_blocking(move || {
            let is_wanted = wanted.strong_count() > 0;
            is_wanted.then(|| decode(header, &file))
        });
        glib::spawn_future_local(async move {
            // An error is a panic of the thread, which has said why.
            let texture = texture.await.ok().flatten();
            let texture = texture.unwrap_or(Err(ImageFileError::Content));
            // If no Image has the file any more by then, nothing is kept.
            if let (Some(shared), Some(shown)) = (shared.upgrade(), shown.upgrade()) {
                for node in shown.arrive(texture) {
                    shared.picture_arrived(node);
                }
            }
        });
    });
    // The picture before is given back only now, so the same one is not decoded again.
    view.imp().file.replace(shown);
    view.queue_draw();
}

/// The texture of a file, upright and with at most 8 bits a channel, or why there
/// is none.
///
/// What is changed of a picture needs a second one for a moment, so the first goes
/// as soon as it can.
fn decode(header: ImageFile, file: &Bytes) -> Result<gdk::Texture, ImageFileError> {
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_owned(file.clone()));
    let texture = texture.map_err(|error| {
        // What its loaders say if they get no memory for the pixels.
        if error.matches(gdk::TextureError::TooLarge) {
            ImageFileError::Memory
        } else {
            ImageFileError::Content
        }
    })?;
    let sides = |(width, height): (u32, u32)| (i64::from(width), i64::from(height));
    if (i64::from(texture.width()), i64::from(texture.height())) != sides(header.stored()) {
        return Err(ImageFileError::Content);
    }
    if header.is_turned() {
        // It is a JPEG, which has no transparency. GTK has decoded most of them
        // into this format, and then gives these pixels without a copy.
        let format = gdk::MemoryFormat::R8g8b8;
        let (pixels, stride) = download(texture, format);
        let upright = header
            .turn::<3>(&pixels, stride)
            .ok_or(ImageFileError::Memory)?;
        drop(pixels);
        let (width, _) = header.shown();
        return texture_of(
            header,
            format,
            glib::Bytes::from_owned(upright),
            width as usize * 3,
        );
    }
    if is_deep(texture.format()) {
        let format = gdk::MemoryFormat::R8g8b8a8;
        let (pixels, stride) = download(texture, format);
        return texture_of(header, format, pixels, stride);
    }
    Ok(texture)
}

/// Whether it has more than 8 bits a channel, and so more than four bytes a pixel.
fn is_deep(format: gdk::MemoryFormat) -> bool {
    use gdk::MemoryFormat::{R16g16b16, R16g16b16a16, R16g16b16a16Premultiplied};
    matches!(format, R16g16b16 | R16g16b16a16 | R16g16b16a16Premultiplied)
}

/// The pixels of a texture, and how far its rows are from each other.
fn download(texture: gdk::Texture, format: gdk::MemoryFormat) -> (glib::Bytes, usize) {
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(format);
    downloader.download_bytes()
}

fn texture_of(
    header: ImageFile,
    format: gdk::MemoryFormat,
    pixels: glib::Bytes,
    stride: usize,
) -> Result<gdk::Texture, ImageFileError> {
    let (width, height) = header.shown();
    let side = |side| i32::try_from(side).map_err(|_| ImageFileError::Content);
    let (width, height) = (side(width)?, side(height)?);
    let texture = gdk::MemoryTexture::new(width, height, format, &pixels, stride);
    Ok(texture.upcast())
}

/// How large it is for the layout.
pub(crate) fn measure(view: &ImageView, request: MeasureRequest) -> Size {
    ImageFile::measure(view.file().and_then(|file| file.picture()), request)
}
