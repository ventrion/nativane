//! A widget of the platform for a NativeHost, so that no scenario has to know
//! the platform.
//!
//! - `put_into(host, width, height)` puts one into the host whose natural size
//!   this is.
//! - `put_field_into(host)` puts one in that holds a text field, which takes
//!   the focus, unlike that of `put_into`.
//! - `take_out_of(host)` takes it out again.
//!
//! Without the capability `native_host` they do nothing.

pub(crate) use platform::{put_field_into, put_into, take_out_of};

#[cfg(all(target_os = "linux", feature = "gtk"))]
mod platform {
    use nativane::NativeHost;
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::prelude::*;
    use nativane::gtk::gtk4::{Box, DrawingArea, Entry, Orientation};

    pub(crate) fn put_into(host: NativeHost, width: u16, height: u16) {
        let area = DrawingArea::builder()
            .content_width(width.into())
            .content_height(height.into())
            .build();
        host.content(&area);
    }

    /// In a Box, so that the widget itself takes none.
    pub(crate) fn put_field_into(host: NativeHost) {
        let around = Box::new(Orientation::Vertical, 0);
        around.append(&Entry::new());
        host.content(&around);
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

    /// In a `div`, so that the element itself takes none.
    pub(crate) fn put_field_into(host: NativeHost) {
        let content = || {
            let document = web_sys::window()?.document()?;
            let element = document.create_element("div").ok()?;
            element.set_inner_html("<input aria-label='Field'>");
            Some(element)
        };
        if let Some(element) = content() {
            host.content(&element);
        }
    }

    pub(crate) fn take_out_of(host: NativeHost) {
        host.remove_content();
    }
}

#[cfg(all(windows, feature = "win32"))]
mod platform {
    use nativane::NativeHost;
    use nativane::win32::windows::Win32::UI::WindowsAndMessaging::{
        CBS_DROPDOWN, WINDOW_STYLE, WS_TABSTOP,
    };
    use nativane::win32::{HostContent, control};

    /// Shows a control. Without it the host stays empty, which a check finds.
    fn put(host: NativeHost, class: &str, style: WINDOW_STYLE, width: u16, height: u16) {
        if let Ok(window) = control(class, "", style, width.into(), height.into()) {
            host.content(window);
        }
    }

    pub(crate) fn put_into(host: NativeHost, width: u16, height: u16) {
        put(host, "Static", WINDOW_STYLE::default(), width, height);
    }

    /// A combo box, which hands the focus on to the text field in it.
    pub(crate) fn put_field_into(host: NativeHost) {
        let style = WS_TABSTOP | WINDOW_STYLE(CBS_DROPDOWN as u32);
        put(host, "ComboBox", style, 120, 100);
    }

    pub(crate) fn take_out_of(host: NativeHost) {
        host.remove_content();
    }
}

#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(target_arch = "wasm32", feature = "web"),
    all(windows, feature = "win32")
)))]
mod platform {
    use nativane::NativeHost;

    pub(crate) fn put_into(_: NativeHost, _: u16, _: u16) {}

    pub(crate) fn put_field_into(_: NativeHost) {}

    pub(crate) fn take_out_of(_: NativeHost) {}
}
