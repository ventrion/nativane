//! The clipboard, for texts, through `navigator.clipboard`. The browser decides who may use
//! it: only a secure page has it, and only soon after the user has done something.

use std::cell::RefCell;

use js_sys::futures::{JsFuture, spawn_local};
use js_sys::{Promise, Reflect};
use nativane_core::{CopyRequest, PasteRequest};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::DomException;

/// What a page that is not secure hears, and one in an old browser.
const MISSING: &str = "the browser has no clipboard for this page: it needs https or localhost";

#[derive(Default)]
pub(crate) struct Clipboard {
    /// The last text on its way to the clipboard, for which every question after it waits.
    last_copy: RefCell<Option<Promise>>,
}

impl Clipboard {
    pub fn copy(&self, request: CopyRequest) {
        let Some(clipboard) = clipboard_with("writeText") else {
            request.fail(MISSING);
            return;
        };
        // Now, as the browser allows it for a moment after the user has done something.
        let written = clipboard.write_text(request.text());
        *self.last_copy.borrow_mut() = Some(written.clone());
        spawn_local(async move {
            if let Err(error) = JsFuture::from(written).await {
                request.fail(reason(&error));
            }
        });
    }

    pub fn paste(&self, request: PasteRequest) {
        let Some(clipboard) = clipboard_with("readText") else {
            request.fail(MISSING);
            return;
        };
        // Stays for the next question, which may be asked before the browser has written it.
        let last_copy = self.last_copy.borrow().clone();
        spawn_local(async move {
            if let Some(written) = last_copy {
                // It has told of its error itself.
                let _ = JsFuture::from(written).await;
            }
            match JsFuture::from(clipboard.read_text()).await {
                Ok(text) => request.answer(text.as_string().unwrap_or_default()),
                Err(error) => request.fail(reason(&error)),
            }
        });
    }
}

/// The clipboard, if the page has one with this method.
fn clipboard_with(method: &str) -> Option<web_sys::Clipboard> {
    let clipboard = web_sys::window()?.navigator().clipboard();
    let is_there = clipboard.is_object()
        && Reflect::get(&clipboard, &method.into()).is_ok_and(|method| method.is_function());
    is_there.then_some(clipboard)
}

/// Such as "NotAllowedError: Write permission denied."
fn reason(error: &JsValue) -> String {
    match error.dyn_ref::<DomException>() {
        Some(error) => format!("{}: {}", error.name(), error.message()),
        None => "the browser refuses it".to_owned(),
    }
}
