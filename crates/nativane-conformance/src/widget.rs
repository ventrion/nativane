//! A widget of the platform for a NativeHost, so that no scenario has to know
//! the platform.
//!
//! - `put_into(host, width, height)` puts one into the host whose natural size
//!   this is.
//! - `take_out_of(host)` takes it out again.
//!
//! Without the capability `native_host` they do nothing.

pub(crate) use platform::{put_into, take_out_of};

#[cfg(all(target_os = "linux", feature = "gtk"))]
mod platform {
    use nativane::NativeHost;
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::DrawingArea;

    pub(crate) fn put_into(host: NativeHost, width: u16, height: u16) {
        let area = DrawingArea::builder()
            .content_width(width.into())
            .content_height(height.into())
            .build();
        host.content(&area);
    }

    pub(crate) fn take_out_of(host: NativeHost) {
        host.remove_content();
    }
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod platform {
    use nativane::NativeHost;
    use nativane::web::{HostContent, web_sys};

    pub(crate) fn put_into(host: NativeHost, width: u16, height: u16) {
        let content = || {
            let document = web_sys::window()?.document()?;
            // The size is that of what is in it, because a width of its own
            // would stay whatever the frame is.
            let element = document.create_element("div").ok()?;
            element.set_inner_html(&format!(
                "<div style='width: {width}px; height: {height}px'></div>"
            ));
            Some(element)
        };
        // Without it the host stays empty, which a check finds.
        if let Some(element) = content() {
            host.content(&element);
        }
    }

    pub(crate) fn take_out_of(host: NativeHost) {
        host.remove_content();
    }
}

#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(target_arch = "wasm32", feature = "web")
)))]
mod platform {
    use nativane::NativeHost;

    pub(crate) fn put_into(_: NativeHost, _: u16, _: u16) {}

    pub(crate) fn take_out_of(_: NativeHost) {}
}
