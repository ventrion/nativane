//! How the pictures that other threads decode get into the views of Images.

use nativane_core::{Bytes, ImageFileError, ImageFit, NodeId};
use objc2::rc::{Retained, autoreleasepool};

use crate::backend::Shared;
use crate::controls::Native;
use crate::sys::{self, ImageView};

impl Shared {
    fn image(&self, node: NodeId) -> Option<Retained<ImageView>> {
        let nodes = self.nodes.borrow();
        match &nodes.get(&node)?.control.as_ref()?.native {
            Native::Image(view) => Some(view.clone()),
            _ => None,
        }
    }

    /// Has an Image show what the node says.
    pub fn show_picture(&self, node: NodeId) {
        let Some(view) = self.image(node) else {
            return;
        };
        let nodes = self.nodes.borrow();
        let Some(entry) = nodes.get(&node) else {
            return;
        };
        let (file, fit) = (entry.picture.clone(), entry.fit);
        drop(nodes);
        view.set_file(file);
        view.set_fit(fit);
    }

    /// Gives an Image a file.
    pub fn set_file(&self, node: NodeId, file: &Bytes) {
        let now = |header| sys::decode(header, file);
        let same = file.clone();
        let beside = move |header| autoreleasepool(|_| sys::decode(header, &same));
        let shown = self.pictures.show(node, file, now, beside, sys::wake);
        // The one before goes only now, so the same one is not decoded again.
        if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
            entry.picture = shown;
        }
        self.show_picture(node);
    }

    pub fn set_fit(&self, node: NodeId, fit: ImageFit) {
        if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
            entry.fit = fit;
        }
        self.show_picture(node);
    }

    /// Hands the Images what other threads have decoded for them.
    pub fn take_pictures(&self) {
        for node in self.pictures.take() {
            self.show_picture(node);
            if self.decode_error(node).is_some() {
                // It has had the size that the header says.
                self.sink.invalidate_measurement(node);
            }
        }
    }

    /// Why macOS has no picture of the file of an Image.
    pub fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        let nodes = self.nodes.borrow();
        let picture = nodes.get(&node).and_then(|entry| entry.picture.as_ref());
        picture.and_then(|picture| picture.decode_error())
    }

    /// Whether an Image in a window still waits for its picture.
    pub fn is_decoding_in(&self, window: NodeId) -> bool {
        if !self.pictures.is_decoding() {
            return false;
        }
        let nodes = self.nodes.borrow();
        let mut waiting = nodes.iter().filter(|(_, entry)| {
            let picture = entry.picture.as_ref();
            picture.is_some_and(|picture| picture.is_decoding())
        });
        waiting.any(|(node, _)| Shared::top(&nodes, *node) == Some(window))
    }
}
