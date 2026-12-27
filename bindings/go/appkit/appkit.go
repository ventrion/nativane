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
