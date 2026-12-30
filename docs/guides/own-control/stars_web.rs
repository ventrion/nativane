//! The rating in a browser: a custom element, whose class is in `stars_web.js`.

use nativane::NativeHost;
use nativane::web::HostContent;
use nativane::web::web_sys::Element;
use wasm_bindgen::prelude::*;

// snippet: widget
// The path counts from the directory of `Cargo.toml`.
#[wasm_bindgen(module = "/../../docs/guides/own-control/stars_web.js")]
extern "C" {
    #[wasm_bindgen(js_name = makeStars)]
    fn make_stars(name: &str, on_change: JsValue) -> Element;
}

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Element);

impl Stars {
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        // Freed with the element, by the garbage collector.
        let on_change = Closure::<dyn Fn(u32)>::new(on_change);
        Stars(make_stars(name, on_change.into_js_value()))
    }

    pub fn put_into(&self, host: NativeHost) {
        host.content(&self.0);
    }

    // end: widget

    // snippet: value
    /// Shows a value, without a call of `on_change`.
    pub fn show(&self, value: u32) {
        // Fails only for a name that is none.
        let _ = self.0.set_attribute("value", &value.to_string());
    }

    /// The host takes it from the user, but does not change how it looks.
    pub fn enable(&self, on: bool) {
        let _ = self.0.set_attribute("aria-disabled", &(!on).to_string());
    }
    // end: value
}
