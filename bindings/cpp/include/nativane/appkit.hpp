// Views of AppKit inside an interface, on macOS.
//
// This header completes `native_host::content` and `remove_content` for an
// `NSView *`. It needs the library that has the backend for macOS, and nothing else:
// `nativane::nativane` in CMake.
//
//     #import <AppKit/AppKit.h>
//
//     #include <nativane.hpp>
//     #include <nativane/appkit.hpp>
//
//     ui.window().child(ui.native_host().content([[NSDatePicker alloc] init]));
//
// The file is one of Objective-C++ then, with the ending `.mm`. In C++ alone, where
// the runtime of Objective-C or a library makes the view, `NSView` is a type of which
// nothing is known: `content(reinterpret_cast<NSView *>(view))`.
//
// The host retains the view until it lets it go, as any view of AppKit does with those
// in it. So with ARC there is nothing to do, and without it a program that has made the
// view releases it when it needs it no longer. Its events, its focus and its looks are
// those of the application.
//
// It also completes `window::widget`, for a program that takes a page from Nativane, see
// `app::start`: an `NSView *` for `addSubview:`, with a frame or with constraints. The
// caller owns no reference: Nativane keeps the view until it is in another one for the
// first time, and then that does. So the page closes with the window around it, and also
// when `NSApplication` terminates. A program that keeps the view keeps the page.
#ifndef NATIVANE_APPKIT_HPP
#define NATIVANE_APPKIT_HPP

#include <nativane_appkit.h>

#include "../nativane.hpp"

namespace nativane::detail {

struct include_the_header_of_the_platform {
    using widget = NSView;

    static nva_status set_content(nva_node host, NSView* view)
    {
        return nva_appkit_native_host_set_content(host, view);
    }
    /// The view of an extension, whose library gives its address.
    static NSView* of(void* address)
    {
#if defined(__OBJC__) && __has_feature(objc_arc)
        return (__bridge NSView*)address;
#else
        return static_cast<NSView*>(address);
#endif
    }
    static nva_status remove_content(nva_node host)
    {
        return nva_appkit_native_host_remove_content(host);
    }
    /// Null, and an error, if the window has none.
    static NSView* widget_of(nva_node window) { return nva_appkit_window_widget(window); }
};

} // namespace nativane::detail

#endif
