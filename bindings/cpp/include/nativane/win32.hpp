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

} // namespace nativane::win32

#endif
