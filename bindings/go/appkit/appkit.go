//go:build darwin

// Package appkit shows views of AppKit inside an interface of Nativane, on macOS.
//
//	ui.Window().Child(appkit.Content(ui.NativeHost().Grow(1), view))
//
// It takes a pointer to an NSView, so it works with every binding of AppKit for Go
// and with cgo, which compiles Objective-C with `#cgo CFLAGS: -x objective-c`. It needs
// the library of Nativane that is built for macOS, but no headers.
//
// The host retains the view until it lets it go, as any view does with those in it. Its
// events, its focus and its looks are those of the application.
package appkit

/*
#cgo LDFLAGS: -lnativane_ffi
#include <stdint.h>

// From nativane_appkit.h, with an address for an NSView.
extern int32_t nva_appkit_native_host_set_content(uint64_t node, void *view);
extern int32_t nva_appkit_native_host_remove_content(uint64_t node);
extern void *nva_appkit_window_widget(uint64_t window);
*/
import "C"

import (
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/platform"
)

// Content shows a view in a host, in place of the one that the host has, and returns
// the host. view is the address of an NSView, as cgo and the bindings of Objective-C
// have it.
//
// The host keeps the view until it gets another one, until [RemoveContent], or until
// the node is destroyed. It is an error to give it a view that is in another one, or
// an object that is no view. Its natural size is that of its constraints or its
// intrinsicContentSize, or else the size that it has now.
//
// Who has made the view with alloc still owns it, and releases it when it needs it no
// longer, which may be right after this. An address does not keep a Go object alive
// that stands for the view and releases it: if nothing else uses that afterwards, call
// [runtime.KeepAlive] with it after Content.
func Content[P unsafe.Pointer | ~uintptr](host nativane.NativeHost, view P) nativane.NativeHost {
	platform.CallWith(host, "appkit", "Content", C.nva_appkit_native_host_set_content, uintptr(view))
	return host
}

// RemoveContent takes the view out of a host, so that it can be used elsewhere.
// Without effect if there is none. Who wants to keep the view needs a reference of its
// own.
func RemoveContent(host nativane.NativeHost) {
	platform.Call(host, "appkit", "RemoveContent", C.nva_appkit_native_host_remove_content)
}

// Widget returns the view that shows the content of a Window, in place of a window
// that Nativane makes, for a program of AppKit that has started the application with
// [nativane.App.Start]. It is the address of an NSView, and every call returns the
// same one. The program puts it into a view of its own, with a frame or with
// constraints.
//
// Call it while the interface is built, or in the handler that makes the Window:
// before the turn that would show it. It is an error later, and for a Window that has
// closed, and the result is nil then.
//
// The caller owns no reference: Nativane keeps the view until it is in another one for
// the first time, and from then on its superview does. So it ends with the window
// around it, and the Window closes. A view that is only in a tab of an NSTabView that
// was never selected has no superview yet. Put it into its place in an autorelease
// pool, if the program has none that is emptied before its end.
func Widget(window nativane.Window) unsafe.Pointer {
	return platform.Widget(window, "appkit", "Widget", C.nva_appkit_window_widget)
}
