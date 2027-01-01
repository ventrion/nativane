// Widgets of GTK4 inside an interface, on Linux.
//
// This header completes `native_host::content` and `remove_content` for a
// `GtkWidget *`. It needs the headers of GTK4, and the library that uses it:
// `nativane::gtk` in CMake, or `nativane-gtk` with pkg-config.
//
//     #include <nativane.hpp>
//     #include <nativane/gtk.hpp>
//
//     ui.window().child(ui.native_host().grow(1).content(gtk_drawing_area_new()));
//
// The widget belongs to the application, as do its events, its focus and its
// looks. As with any container of GTK, a new widget needs no other owner: the
// host takes the floating reference. With gtkmm, pass `widget.gobj()`.
//
// It also completes `window::widget`, for a program of GTK that takes a page from
// Nativane, see `app::start`:
//
//     auto page = nativane::app("org.example.Files").start([=](nativane::ui ui) {
//         auto window = ui.window().child(ui.checkbox().text("Show hidden files"));
//         gtk_box_append(box, window.widget());
//     });
//
// The caller gets no reference of its own ("transfer none"): Nativane keeps the
// widget until it has a parent for the first time, and then the container does. So
// it ends with the window around it, and the page with it. A program that keeps a
// reference keeps the page.
#ifndef NATIVANE_GTK_HPP
#define NATIVANE_GTK_HPP

#include <nativane_gtk.h>

#include "../nativane.hpp"

namespace nativane::detail {

struct include_the_header_of_the_platform {
    using widget = GtkWidget;

    static nva_status set_content(nva_node host, GtkWidget* widget)
    {
        return nva_gtk_native_host_set_content(host, widget);
    }
    /// The widget of an extension, whose library gives its address.
    static GtkWidget* of(void* address) { return static_cast<GtkWidget*>(address); }
    static nva_status remove_content(nva_node host)
    {
        return nva_gtk_native_host_remove_content(host);
    }
    /// Null, and an error, if the window has none.
    static GtkWidget* widget_of(nva_node window) { return nva_gtk_window_widget(window); }
};

} // namespace nativane::detail

#endif
