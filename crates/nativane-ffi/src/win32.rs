//! Windows of the program in a NativeHost, and those of embedded Windows: the functions of
//! `nativane_win32.h`.
//!
//! An `HWND` is a number that Windows looks up, so one that is wrong is an error and
//! nothing unsafe.

use nativane_core::{NodeId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::ERROR_CANNOT_FIND_WND_CLASS;
pub(crate) use nativane_win32::windows::Win32::Foundation::HWND as Window;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE;

use crate::application::{self, App};
use crate::error::{Failure, Outcome, Returned};
use crate::generated::status;
use crate::node::with_kind;
use crate::text::Text;

/// A window or NULL.
impl Returned for Window {
    type Raw = Window;
    fn succeeded(self) -> Window {
        self
    }
    fn failed(_: i32) -> Window {
        Window::default()
    }
}

/// The application is there for its errors, and because the windows of the thread
/// have the scale of their monitor only once there is one.
pub(crate) fn control(
    app: u64,
    class_name: Text,
    text: Text,
    style: u32,
    width: f64,
    height: f64,
) -> Outcome<Window> {
    application::of_handle(app)?;
    let (class_name, text) = (class_name.read()?, text.read()?);
    let is_size = |size: f64| size.is_finite() && size >= 0.0;
    if !is_size(width) || !is_size(height) {
        let message = format!("a control cannot have the size {width} x {height}");
        return Err(Failure::new(status::VALUE, message));
    }
    let made = nativane_win32::control(class_name, text, WINDOW_STYLE(style), width, height);
    made.map_err(|error| {
        let is_unknown = error.code() == ERROR_CANNOT_FIND_WND_CLASS.to_hresult();
        let status = if is_unknown {
            status::VALUE
        } else {
            status::PLATFORM
        };
        let message = format!("Windows makes no control of the class {class_name:?}: {error}");
        Failure::new(status, message)
    })
}

fn with_host(node: u64, call: impl FnOnce(&App, NodeId) -> Outcome<()>) -> Outcome<()> {
    with_kind(WidgetKind::NativeHost, node, call)
}

pub(crate) fn native_host_set_content(node: u64, window: Window) -> Outcome<()> {
    with_host(node, |app, node| {
        if window.is_invalid() {
            return Err(Failure::new(status::VALUE, "the window is NULL"));
        }
        Ok(nativane_win32::attach(&app.core, node, window)?)
    })
}

pub(crate) fn native_host_remove_content(node: u64) -> Outcome<()> {
    with_host(node, |app, node| {
        nativane_win32::detach(&app.core, node)?;
        Ok(())
    })
}

pub(crate) fn window_widget(node: u64) -> Outcome<Window> {
    let (app, node) = application::of_node(node)?;
    Ok(nativane_win32::widget(&app.core, node)?)
}

pub(crate) fn sizes(
    widget: Window,
    width: i32,
    least_width: Option<&mut i32>,
    least_height: Option<&mut i32>,
    natural_width: Option<&mut i32>,
    natural_height: Option<&mut i32>,
) -> Outcome<()> {
    let sizes = nativane_win32::sizes(widget, (width >= 0).then_some(width));
    let ((least, height), (natural, natural_high)) = (sizes.least, sizes.natural);
    let places = [
        (least_width, least),
        (least_height, height),
        (natural_width, natural),
        (natural_height, natural_high),
    ];
    for (place, size) in places {
        if let Some(place) = place {
            *place = size;
        }
    }
    Ok(())
}
