//! What an Image shows, and how the pictures that other threads decode get there.

use std::sync::Arc;

use nativane_core::{
    Bytes, ImageFile, ImageFileError, ImageFit, MeasureRequest, NodeId, ShownFile, Size,
};
use windows::Win32::Graphics::Gdi::HDC;

use crate::backend::Shared;
use crate::event_loop::PICTURE;
use crate::sys::{self, Area, Picture, Scaled};

/// The part of a node that only an Image uses.
#[derive(Debug)]
pub(crate) struct Image {
    file: Option<ShownFile<Arc<Picture>>>,
    fit: ImageFit,
    /// What was drawn last, at the size of its frame.
    scaled: Option<Scaled>,
}

impl Default for Image {
    fn default() -> Image {
        Image {
            file: None,
            fit: ImageFit::Contain,
            scaled: None,
        }
    }
}

impl Image {
    pub fn decode_error(&self) -> Option<ImageFileError> {
        self.file.as_ref().and_then(|file| file.decode_error())
    }

    fn is_decoding(&self) -> bool {
        self.file.as_ref().is_some_and(|file| file.is_decoding())
    }

    pub fn measure(&self, request: MeasureRequest) -> Size {
        let picture = self.file.as_ref().and_then(|file| file.picture());
        ImageFile::measure(picture, request)
    }
}

impl Shared {
    /// Gives an Image a file.
    pub fn set_file(&self, node: NodeId, file: &Bytes) {
        let now = |header| sys::decode(header, file).map(Arc::new);
        let same = file.clone();
        let beside = move |header| sys::decode_beside(header, &same).map(Arc::new);
        let requests = Arc::clone(&self.requests);
        let wake = move || requests.tell(PICTURE);
        let shown = self.pictures.show(node, file, now, beside, wake);
        self.change_image(node, |image| {
            image.scaled = None;
            // The file before goes only now, so the same one is not decoded again.
            std::mem::replace(&mut image.file, shown)
        });
    }

    pub fn set_fit(&self, node: NodeId, fit: ImageFit) {
        self.change_image(node, |image| image.fit = fit);
    }

    /// What `change` returns ends once the nodes can be asked for again.
    fn change_image<T>(&self, node: NodeId, change: impl FnOnce(&mut Image) -> T) {
        let mut nodes = self.nodes.borrow_mut();
        let Some(entry) = nodes.get_mut(&node) else {
            return;
        };
        let _before = change(&mut entry.image);
        let control = entry.control.as_ref().map(|control| control.handle);
        drop(nodes);
        if let Some(control) = control {
            sys::repaint(control);
        }
    }

    /// Hands the Images what other threads have decoded for them.
    pub fn take_pictures(&self) {
        for node in self.pictures.take() {
            // One that is broken has had the size that the header says.
            let mut is_broken = false;
            self.change_image(node, |image| is_broken = image.decode_error().is_some());
            if is_broken {
                self.sink.invalidate_measurement(node);
            }
        }
    }

    /// Whether an Image in a window still waits for its picture.
    pub fn is_decoding_in(&self, window: NodeId) -> bool {
        if !self.pictures.is_decoding() {
            return false;
        }
        let nodes = self.nodes.borrow();
        let mut waiting = nodes.iter().filter(|(_, entry)| entry.image.is_decoding());
        waiting.any(|(node, _)| Shared::top(&nodes, *node) == Some(window))
    }

    /// Draws the picture of an Image, and the background around it.
    pub fn draw_image(&self, node: NodeId, context: HDC, area: Area) {
        // Nothing is borrowed while Windows draws.
        let taken = self.nodes.borrow_mut().get_mut(&node).map(|entry| {
            let image = &mut entry.image;
            (image.file.clone(), image.fit, image.scaled.take())
        });
        let Some((file, fit, mut scaled)) = taken else {
            return;
        };
        let header = file.as_ref().and_then(|file| file.picture());
        let picture = file.as_ref().and_then(|file| Some(file.decoded()?.clone()));
        let shown = picture.as_ref().zip(header).map(|(picture, header)| {
            let frame = Size {
                width: area.width.into(),
                height: area.height.into(),
            };
            let place = header.place(fit, frame);
            // Whole pixels, so that one that is as large as in the file stays sharp.
            let edge = |place: f64| place.round() as i32;
            let (x, y) = (edge(place.x), edge(place.y));
            let place = Area {
                x: area.x + x,
                y: area.y + y,
                width: edge(place.x + place.width) - x,
                height: edge(place.y + place.height) - y,
            };
            (picture, place)
        });
        sys::draw_image(context, area, shown, &self.theme_of(node), &mut scaled);
        if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
            entry.image.scaled = scaled;
        }
    }
}
