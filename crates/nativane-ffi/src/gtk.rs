//! Widgets of the program in a NativeHost, and those of embedded Windows: the functions of
//! `nativane_gtk.h`.

use nativane_core::{NodeId, WidgetKind};
pub(crate) use nativane_gtk::gtk4::ffi::GtkWidget;
use nativane_gtk::gtk4::glib::gobject_ffi::{
    GObject, GTypeInstance, g_object_is_floating, g_object_ref_sink, g_object_unref,
    g_type_check_instance_is_a,
};
use nativane_gtk::gtk4::glib::translate::{Borrowed, ToGlibPtr, from_glib, from_glib_borrow};
use nativane_gtk::gtk4::{self, ffi::gtk_widget_get_type};

use crate::application::{self, App};
use crate::error::{Failure, Outcome, Returned};
use crate::generated::status;
use crate::node::with_kind;

/// A widget from the caller, not looked at so far.
#[derive(Clone, Copy)]
pub(crate) struct Widget(*mut GtkWidget);

impl Widget {
    /// # Safety
    ///
    /// Until the exported function returns, `widget` is NULL or points to an
    /// object of the GTK that this library uses, on the thread of GTK, and the
    /// caller or somebody else keeps it, by a reference or a floating one.
    pub unsafe fn new(widget: *mut GtkWidget) -> Widget {
        Widget(widget)
    }

    /// Hands the widget to `attach`, which takes references of its own if it
    /// succeeds. A floating one has no owner, so the host is to be the only one
    /// then. If it fails, the widget stays as it is.
    fn give(self, attach: impl FnOnce(&gtk4::Widget) -> Outcome<()>) -> Outcome<()> {
        let refuse = |message: &str| Err(Failure::new(status::VALUE, message));
        if self.0.is_null() {
            return refuse("the widget is NULL");
        }
        // SAFETY: the caller of `new` has promised an object, and each starts with
        // its type.
        let is_widget: bool = unsafe {
            let instance: *mut GTypeInstance = self.0.cast();
            from_glib(g_type_check_instance_is_a(instance, gtk_widget_get_type()))
        };
        if !is_widget {
            return refuse("the object is not a GtkWidget");
        }
        // SAFETY: it is a widget, and neither this nor its drop changes the count.
        let borrowed: Borrowed<gtk4::Widget> = unsafe { from_glib_borrow(self.0) };
        // A plain reference, which leaves a floating one floating. The widget may
        // leave the host again before `attach` returns.
        let widget = (*borrowed).clone();
        attach(&widget)?;
        let object: *mut GObject = self.0.cast();
        // SAFETY: `widget` keeps the object. If its first reference is floating,
        // nobody owns that: `g_object_ref_sink` makes it an ordinary one without
        // another count, which is given up here.
        unsafe {
            if g_object_is_floating(object) != 0 {
                g_object_ref_sink(object);
                g_object_unref(object);
            }
        }
        Ok(())
    }
}

/// A widget for the caller, who gets no reference, or NULL.
impl Returned for *mut GtkWidget {
    type Raw = *mut GtkWidget;
    fn succeeded(self) -> *mut GtkWidget {
        self
    }
    fn failed(_: i32) -> *mut GtkWidget {
        std::ptr::null_mut()
    }
}

fn with_host(node: u64, call: impl FnOnce(&App, NodeId) -> Outcome<()>) -> Outcome<()> {
    with_kind(WidgetKind::NativeHost, node, call)
}

pub(crate) fn native_host_set_content(node: u64, widget: Widget) -> Outcome<()> {
    with_host(node, |app, node| {
        widget.give(|widget| Ok(nativane_gtk::attach(&app.core, node, widget)?))
    })
}

pub(crate) fn native_host_remove_content(node: u64) -> Outcome<()> {
    with_host(node, |app, node| {
        nativane_gtk::detach(&app.core, node)?;
        Ok(())
    })
}

pub(crate) fn window_widget(node: u64) -> Outcome<*mut GtkWidget> {
    let (app, node) = application::of_node(node)?;
    let widget = nativane_gtk::widget_to_place(&app.core, node)?;
    // Whoever keeps it goes on to do so when the reference of `widget` is given up.
    Ok(widget.to_glib_none().0)
}
