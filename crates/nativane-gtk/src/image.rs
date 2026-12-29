//! The control of an Image: a widget that draws the picture where the core says.
//! A GtkPicture would place it by whole pixels, and ask for a size of its own.
//!
//! GTK decodes, into a texture that all Images with the same file share. A large
//! picture is decoded on a thread of GIO, and the Image shows nothing meanwhile.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gdk, gio, glib};
use nativane_core::{Bytes, ImageFit, NodeId, Picture, SharedPicture, Size};

use crate::backend::Shared;

/// What has become of a file so far.
#[derive(Debug)]
enum State {
    Decoding,
    Shown(gdk::Texture),
    Broken,
}

/// A file that at least one Image shows.
#[derive(Debug)]
pub(crate) struct Decoded {
    header: Option<Picture>,
    state: RefCell<State>,
    /// The Images that wait for it.
    waiting: RefCell<Vec<NodeId>>,
}

impl Decoded {
    /// The picture as the layout sees it: none if nothing is shown.
    fn picture(&self) -> Option<Picture> {
        let is_broken = matches!(*self.state.borrow(), State::Broken);
        self.header.filter(|_| !is_broken)
    }
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;
    use gtk4::{glib, graphene, gsk};
    use nativane_core::{ImageFit, SharedPicture, Size};

    use super::{Decoded, State};

    pub struct ImageView {
        pub(super) decoded: RefCell<Option<Rc<SharedPicture<Decoded>>>>,
        pub(super) fit: Cell<ImageFit>,
    }

    impl Default for ImageView {
        fn default() -> ImageView {
            ImageView {
                decoded: RefCell::default(),
                fit: Cell::new(ImageFit::Contain),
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
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let decoded = self.decoded.borrow();
            let Some(decoded) = decoded.as_ref() else {
                return;
            };
            let (Some(picture), State::Shown(texture)) =
                (decoded.picture(), &*decoded.state.borrow())
            else {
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
            // With mipmaps, so that a large picture in a small frame does not flicker.
            snapshot.append_scaled_texture(
                texture,
                gsk::ScalingFilter::Trilinear,
                &rect(place.x, place.y, place.width, place.height),
            );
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
        let view: ImageView = glib::Object::new();
        view.set_named(false);
        view
    }

    pub(crate) fn set_fit(&self, fit: ImageFit) {
        self.imp().fit.set(fit);
        self.queue_draw();
    }

    /// Without a name it is decoration, which screen readers pass over.
    pub(crate) fn set_named(&self, is_named: bool) {
        self.update_state(&[gtk4::accessible::State::Hidden(!is_named)]);
    }

    /// The picture that the layout measures.
    pub(crate) fn picture(&self) -> Option<Picture> {
        let decoded = self.imp().decoded.borrow();
        decoded.as_ref().and_then(|decoded| decoded.picture())
    }

    /// Whether the header is fine but not what follows.
    pub(crate) fn is_broken(&self) -> bool {
        let decoded = self.imp().decoded.borrow();
        decoded
            .as_ref()
            .is_some_and(|decoded| decoded.header.is_some() && decoded.picture().is_none())
    }

    pub(crate) fn is_decoding(&self) -> bool {
        let decoded = self.imp().decoded.borrow();
        decoded
            .as_ref()
            .is_some_and(|decoded| matches!(*decoded.state.borrow(), State::Decoding))
    }

    fn set_decoded(&self, decoded: Option<Rc<SharedPicture<Decoded>>>) {
        self.imp().decoded.replace(decoded);
        self.queue_draw();
    }
}

/// Has an Image show a file.
pub(crate) fn set_file(shared: &Rc<Shared>, node: NodeId, view: &ImageView, file: &Bytes) {
    if file.is_empty() {
        view.set_decoded(None);
        return;
    }
    let decoded = shared.pictures.get(file, || {
        let header = Picture::read(file).ok();
        let state = match header {
            None => State::Broken,
            Some(header) if header.is_slow() => State::Decoding,
            Some(header) => state_of(decode(header, file)),
        };
        Decoded {
            header,
            state: RefCell::new(state),
            waiting: RefCell::default(),
        }
    });
    let is_new = decoded.waiting.borrow().is_empty();
    if matches!(*decoded.state.borrow(), State::Decoding) {
        decoded.waiting.borrow_mut().push(node);
        if is_new && let Some(header) = decoded.header {
            decode_beside(shared, &decoded, header, file.clone());
        }
    }
    view.set_decoded(Some(decoded));
}

fn state_of(texture: Option<gdk::Texture>) -> State {
    texture.map_or(State::Broken, State::Shown)
}

/// Decodes on another thread, and tells the Images that wait when it is done. If
/// none has the file any more by then, nothing is kept.
fn decode_beside(
    shared: &Rc<Shared>,
    decoded: &Rc<SharedPicture<Decoded>>,
    header: Picture,
    file: Bytes,
) {
    let (shared, decoded) = (Rc::downgrade(shared), Rc::downgrade(decoded));
    let texture = gio::spawn_blocking(move || decode(header, &file));
    glib::spawn_future_local(async move {
        // An error is a panic of the thread, which has said why.
        let state = state_of(texture.await.ok().flatten());
        let (Some(shared), Some(decoded)) = (shared.upgrade(), decoded.upgrade()) else {
            return;
        };
        decoded.state.replace(state);
        for node in decoded.waiting.take() {
            shared.picture_arrived(node);
        }
    });
}

/// The texture of a file, upright. `None` if GTK cannot decode it.
fn decode(header: Picture, file: &Bytes) -> Option<gdk::Texture> {
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_owned(file.clone())).ok()?;
    let sides = |(width, height): (u32, u32)| (i64::from(width), i64::from(height));
    if (i64::from(texture.width()), i64::from(texture.height())) != sides(header.stored()) {
        return None;
    }
    if !header.is_turned() {
        return Some(texture);
    }
    let mut downloader = gdk::TextureDownloader::new(&texture);
    let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
    downloader.set_format(format);
    let (pixels, stride) = downloader.download_bytes();
    let row = usize::try_from(texture.width()).ok()? * 4;
    let rows = pixels.chunks(stride).filter_map(|line| line.get(..row));
    let stored: Vec<[u8; 4]> = rows
        .flat_map(|line| line.as_chunks::<4>().0.iter().copied())
        .collect();
    let upright = header.turn(&stored)?.into_flattened();
    let (width, height) = header.shown();
    let texture = gdk::MemoryTexture::new(
        i32::try_from(width).ok()?,
        i32::try_from(height).ok()?,
        format,
        &glib::Bytes::from_owned(upright),
        width as usize * 4,
    );
    Some(texture.upcast())
}

/// How large it is for the layout.
pub(crate) fn measure(view: &ImageView, request: nativane_core::MeasureRequest) -> Size {
    Picture::measure(view.picture(), request)
}
