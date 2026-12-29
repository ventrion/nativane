//! What is in the element of an Image: two elements without content that give it the
//! size that the header of the file says, and the `<img>`, which fills it.
//!
//! The browser decodes when it likes to. So the layout asks the core for the size,
//! and the page does not move when the picture comes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Array, Uint8Array};
use nativane_core::{BackendError, Bytes, FileShown, FilesShown, ImageFile, ImageFit, InputSink};
use web_sys::{Blob, Document, HtmlElement, Url};

use crate::backend::{create_element, failed, set_attribute};
use crate::input::Listener;

/// The address under which the browser has a file, as long as an Image shows it.
#[derive(Debug)]
pub(crate) struct Address(Option<String>);

impl Address {
    fn new(file: &Bytes) -> Address {
        let parts = Array::of1(&Uint8Array::from(&file[..]));
        let blob = Blob::new_with_u8_array_sequence(&parts).ok();
        Address(blob.and_then(|blob| Url::create_object_url_with_blob(&blob).ok()))
    }
}

impl Drop for Address {
    fn drop(&mut self) {
        if let Some(address) = &self.0 {
            // It is one that the browser has made.
            let _ = Url::revoke_object_url(address);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// No file, or one whose header is refused.
    Empty,
    Decoding,
    Shown,
    Broken,
}

pub(crate) struct ImageView {
    img: HtmlElement,
    /// As wide as the picture by nature, and without height.
    width: HtmlElement,
    /// As wide as the element, and in the proportions of the picture.
    height: HtmlElement,
    state: Rc<Cell<State>>,
    address: RefCell<Option<Rc<FileShown<Address>>>>,
    _listeners: Vec<Listener>,
}

impl ImageView {
    /// Fills the element of an Image.
    pub fn new(
        document: &Document,
        element: &HtmlElement,
        sink: &InputSink,
    ) -> Result<ImageView, BackendError> {
        let [width, height] = [
            create_element(document, "div")?,
            create_element(document, "div")?,
        ];
        let img = create_element(document, "img")?;
        // The element around it has the name.
        img.set_attribute("alt", "").map_err(failed)?;
        img.set_draggable(false);
        // The browser would stretch the picture.
        show_as(&img, ImageFit::Contain)?;
        for child in [&width, &height, &img] {
            element.append_child(child).map_err(failed)?;
        }
        let state = Rc::new(Cell::new(State::Empty));
        let follow = |event, then| {
            let (state, sink) = (Rc::clone(&state), sink.clone());
            let (img, sizes) = (img.clone(), [width.clone(), height.clone()]);
            Listener::new(&img.clone(), event, move |_| {
                // One without a file has no picture to wait for.
                if state.get() != State::Decoding {
                    return;
                }
                state.set(then);
                img.set_hidden(then != State::Shown);
                if then == State::Broken {
                    for size in &sizes {
                        size.style().set_css_text("");
                    }
                }
                sink.drawn();
            })
        };
        let listeners = [follow("load", State::Shown), follow("error", State::Broken)];
        Ok(ImageView {
            _listeners: listeners.into_iter().flatten().collect(),
            img,
            width,
            height,
            state,
            address: RefCell::new(None),
        })
    }

    pub fn set_file(&self, files: &FilesShown<Address>, file: &Bytes) -> Result<(), BackendError> {
        let address = ImageFile::read(file)
            .ok()
            .map(|picture| (picture, files.get(file, || Address::new(file))));
        let mut sizes = [String::new(), String::new()];
        let mut state = State::Empty;
        if let Some((picture, address)) = &address {
            let (width, height) = picture.shown();
            sizes = [
                format!("width:{width}px"),
                format!("aspect-ratio:{width}/{height}"),
            ];
            // The browser turns it where the core has found that it lies on its side.
            // That of a PNG does not count, and some browsers look at it.
            let turned = if picture.is_turned() {
                "from-image"
            } else {
                "none"
            };
            let style = self.img.style();
            style
                .set_property("image-orientation", turned)
                .map_err(failed)?;
            state = if address.0.is_some() {
                State::Decoding
            } else {
                State::Broken
            };
        }
        self.state.set(state);
        for (element, css) in [&self.width, &self.height].into_iter().zip(sizes) {
            element.style().set_css_text(&css);
        }
        // Until then the browser would go on to show the picture before.
        self.img.set_hidden(true);
        let source = address
            .as_ref()
            .and_then(|(_, address)| address.0.as_deref());
        match source {
            Some(source) => set_attribute(&self.img, "src", source)?,
            None => self.img.remove_attribute("src").map_err(failed)?,
        }
        // The one before is given back only now.
        self.address.replace(address.map(|(_, address)| address));
        Ok(())
    }

    pub fn set_fit(&self, fit: ImageFit) -> Result<(), BackendError> {
        show_as(&self.img, fit)
    }

    pub fn is_decoding(&self) -> bool {
        self.state.get() == State::Decoding
    }

    pub fn is_broken(&self) -> bool {
        self.state.get() == State::Broken
    }
}

fn show_as(img: &HtmlElement, fit: ImageFit) -> Result<(), BackendError> {
    let style = img.style();
    style.set_property("object-fit", fit.name()).map_err(failed)
}
