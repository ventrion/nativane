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
extern void *nva_win32_window_widget(uint64_t window);
extern int32_t nva_win32_sizes(void *widget, int32_t width, int32_t *least_width,
        int32_t *least_height, int32_t *natural_width, int32_t *natural_height);

static void nativane_go_sizes(uintptr_t widget, int32_t width, int32_t *least_width,
        int32_t *least_height, int32_t *natural_width, int32_t *natural_height)
{
    nva_win32_sizes((void *)widget, width, least_width, least_height, natural_width,
            natural_height);
}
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

// SizeChanged is the code of the WM_NOTIFY that the window around the [Widget] of a
// Window gets when that needs another size.
const SizeChanged = 0x4e41

// Widget returns the HWND of the window that shows the content of a Window, in place
// of one that Nativane makes, for a program of Windows that has started the
// application with [nativane.App.Start]. Every call returns the same one. It is a
// child window whose parent is HWND_MESSAGE: the program puts it into one of its own
// with SetParent, and gives it its place in WM_SIZE. It ends with that window, or
// with DestroyWindow, and then the Window closes. When the Window goes first, or the
// application, this window stays, empty, and the program destroys it.
//
// It has the awareness of the scale that the thread has when the application starts,
// and the window around has to have the same.
//
// Call it while the interface is built, or in the handler that makes the Window:
// before the turn that would show it. It is an error later, and for a Window that has
// closed, and the result is 0 then.
func Widget(window nativane.Window) uintptr {
	return uintptr(platform.Widget(window, "win32", "Widget", C.nva_win32_window_widget))
}

// Sizes is what size the content of an embedded Window needs, in physical pixels.
type Sizes struct {
	// In less than this the content is cut off.
	LeastWidth, LeastHeight int
	// What the content takes if there is room, or the Width and Height of the
	// Window.
	NaturalWidth, NaturalHeight int
}

// SizesOf returns the sizes for the HWND of [Widget]. The heights are for one that is
// width physical pixels wide, or for the natural width if that is negative. All are 0
// once the Window has closed, while it is not visible, and for any other window.
// After a change of the content the window around gets a WM_NOTIFY with the code
// [SizeChanged], from which it may ask again. For the thread of the window.
func SizesOf(widget uintptr, width int) Sizes {
	var leastWidth, leastHeight, naturalWidth, naturalHeight C.int32_t
	// An HWND is a number and no address, so it is not for the garbage collector.
	C.nativane_go_sizes(C.uintptr_t(widget), C.int32_t(width), &leastWidth, &leastHeight,
		&naturalWidth, &naturalHeight)
	return Sizes{int(leastWidth), int(leastHeight), int(naturalWidth), int(naturalHeight)}
}
