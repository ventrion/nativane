//go:build windows

// Package win32 shows windows and controls of Win32 inside an interface of
// Nativane, on Windows.
//
//	const tabStop = 0x00010000 // WS_TABSTOP
//	calendar := win32.Control(ui, "SysMonthCal32", "", tabStop, 230, 165)
//	ui.Window().Child(win32.Content(ui.NativeHost(), calendar))
//
// A window is its HWND, a number that golang.org/x/sys/windows, syscall and cgo can
// do the rest with. It needs the library of Nativane that is built for Windows, but
// no headers.
//
// The window belongs to the application, as do its messages, its focus and its
// looks. A host that lets it go, also because its node is destroyed or the
// application ends, leaves it as a child of HWND_MESSAGE, which DestroyWindow
// destroys.
package win32

/*
#cgo LDFLAGS: -lnativane_ffi
#include <stddef.h>
#include <stdint.h>

// From nativane_win32.h, with an address for an HWND.
extern void *nva_win32_control(uint64_t app, const char *class_name, size_t class_name_len,
        const char *text, size_t text_len, uint32_t style, double width, double height);
extern int32_t nva_win32_native_host_set_content(uint64_t node, void *window);
extern int32_t nva_win32_native_host_remove_content(uint64_t node);
*/
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/platform"
)

// Control makes a control of Windows for [Content], and returns its HWND: a window
// of a class that is registered, such as "SysMonthCal32" or "Edit", with the styles
// of the class that are given here. With WS_TABSTOP, Tab stops at it. Its natural
// size is this one, in logical pixels, or later one of SetWindowPos.
//
// The class is one of Windows or of comctl32, or one that the program has
// registered with its own module, GetModuleHandle(NULL); a class that another DLL
// registers has to be CS_GLOBALCLASS.
//
// It has the current look without a manifest of the application. What it tells its
// parent, such as WM_NOTIFY and WM_COMMAND, comes back to it with OCM__BASE added to
// the number of the message, for a procedure of SetWindowSubclass.
//
// If Windows does not make it, that is an error like any other, and the result is 0.
func Control(ui nativane.UI, class, text string, style uint32, width, height float64) uintptr {
	return platform.Control(ui, "win32", "Control", C.nva_win32_control, class, text, style, width, height)
}

// Content shows a window in a host, in place of the one that the host has, and
// returns the host. window is an HWND: what [Control] returns, or that of any other
// child window (WS_CHILD) whose parent is HWND_MESSAGE and that the thread of the
// application has made, which the goroutine of [nativane.App.Run] stays on.
//
// The host keeps the window until it gets another one, until [RemoveContent], or
// until the node is destroyed. It is an error to give it a window that has another
// parent, belongs to another thread, or is no child window.
func Content[W ~uintptr](host nativane.NativeHost, window W) nativane.NativeHost {
	platform.CallWith(host, "win32", "Content", C.nva_win32_native_host_set_content, uintptr(window))
	return host
}

// RemoveContent takes the window out of a host, so that it can be used elsewhere.
// Without effect if there is none.
func RemoveContent(host nativane.NativeHost) {
	platform.Call(host, "win32", "RemoveContent", C.nva_win32_native_host_remove_content)
}
