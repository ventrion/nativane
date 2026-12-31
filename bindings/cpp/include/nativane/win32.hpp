// Windows and controls of Win32 inside an interface, on Windows.
//
// This header completes `native_host::content` and `remove_content` for an `HWND`,
// and `nativane::win32::control` makes a control of Windows for them. It needs the
// library that has the backend for Windows, and nothing else: it does not include
// <windows.h>, which a program may include before or after, with or without
// NOMINMAX.
//
//     #include <windows.h>
//
//     #include <nativane.hpp>
//     #include <nativane/win32.hpp>
//
//     ui.window().child(ui.native_host().content(
//         nativane::win32::control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165)));
//
// The window belongs to the application, as do its messages, its focus and its
// looks. A host that lets it go, also because its node is destroyed or the
// application ends, leaves it as a child of `HWND_MESSAGE`, which `DestroyWindow`
// destroys. A program that ends then need not do that.
//
// It also completes `window::widget`, for a program that takes a page from Nativane, see
// `app::start`: an `HWND` for `SetParent`, to which the program gives its place in
// `WM_SIZE`. `nativane::win32::sizes` says what size it needs. The page closes with the
// window around it, and Tab goes in and out if the loop calls `IsDialogMessage` for that.
#ifndef NATIVANE_WIN32_HPP
#define NATIVANE_WIN32_HPP

#include <cstdint>
#include <source_location>
#include <string_view>
#include <type_traits>

#include <nativane_win32.h>

#include "../nativane.hpp"

namespace nativane::detail {

struct include_the_header_of_the_platform {
    using widget = std::remove_pointer_t<HWND>;

    static nva_status set_content(nva_node host, HWND window)
    {
        return nva_win32_native_host_set_content(host, window);
    }
    /// The widget of an extension, whose library gives its address.
    static HWND of(void* address) { return static_cast<HWND>(address); }
    static nva_status remove_content(nva_node host)
    {
        return nva_win32_native_host_remove_content(host);
    }
    /// Null, and an error, if the window has none.
    static HWND widget_of(nva_node window) { return nva_win32_window_widget(window); }
};

} // namespace nativane::detail

namespace nativane::win32 {

/// Makes a control of Windows for `native_host::content`: a window of a class that is
/// registered, such as "SysMonthCal32" or "Edit", with the styles of the class that
/// are given here. With `WS_TABSTOP`, Tab stops at it. Its natural size is this one,
/// in logical pixels, or later one of `SetWindowPos`.
///
/// The class is one of Windows or of comctl32, or one that the program has
/// registered with its own module, `GetModuleHandle(NULL)`; a class that another DLL
/// registers has to be `CS_GLOBALCLASS`.
///
/// It has the current look without a manifest of the application. What it tells its
/// parent, such as `WM_NOTIFY` and `WM_COMMAND`, comes back to it with `OCM__BASE`
/// added to the number of the message, for a procedure of `SetWindowSubclass`.
///
/// A window of any other origin can be content too, if it is a child window
/// (`WS_CHILD`) of the thread of the application whose parent is `HWND_MESSAGE`.
///
/// Returns null if Windows does not make it, which is an error like any other.
[[nodiscard]] inline HWND control(const ui& ui, std::string_view class_name,
    std::string_view text, std::uint32_t style, double width, double height,
    std::source_location where = std::source_location::current())
{
    const HWND made = nva_win32_control(ui.handle(), class_name.data(), class_name.size(),
        text.data(), text.size(), style, width, height);
    if (made == nullptr)
        detail::report(nva_last_error(), {"win32", "control", where});
    return made;
}

/// What size the content of an embedded window needs, in physical pixels.
struct widget_sizes {
    /// In less than this the content is cut off.
    int least_width = 0;
    int least_height = 0;
    /// What the content takes if there is room, or the `width` and `height` of the window.
    int natural_width = 0;
    int natural_height = 0;
};

/// The sizes for the `HWND` of `window::widget`. The heights are for a widget that is so
/// many physical pixels wide, or for the natural width if none is given. All are 0 once
/// the window has closed, while it is not `visible`, and for any other `HWND`.
///
/// After a change of the content the window around gets a `WM_NOTIFY` with the code
/// `NVA_WIN32_SIZE_CHANGED`, from which it may ask again and give the widget another size.
[[nodiscard]] inline widget_sizes sizes(HWND widget, int width = -1) noexcept
{
    std::int32_t least_width = 0, least_height = 0, natural_width = 0, natural_height = 0;
    nva_win32_sizes(
        widget, width, &least_width, &least_height, &natural_width, &natural_height);
    return {least_width, least_height, natural_width, natural_height};
}

} // namespace nativane::win32

#endif
