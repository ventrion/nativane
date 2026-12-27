//go:build !windows && !darwin

// Package gtk shows widgets of GTK4 inside an interface of Nativane, on Linux.
//
//	ui.Window().Child(gtk.Content(ui.NativeHost().Grow(1), area.Native()))
//
// It takes a pointer to a GtkWidget, so it works with every binding of GTK4 for Go
// and with cgo. It needs the library of Nativane that is built with GTK, but no
// headers.
//
// The widget belongs to the application, as do its events, its focus and its
// looks. As with any container of GTK, a new widget needs no other owner: the host
// takes the floating reference.
package gtk

/*
#cgo LDFLAGS: -lnativane_ffi
#include <stdint.h>

// From nativane_gtk.h, which needs the headers of GTK.
extern int32_t nva_gtk_native_host_set_content(uint64_t node, void *widget);
extern int32_t nva_gtk_native_host_remove_content(uint64_t node);
*/
import "C"

import (
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/platform"
)

// Content shows a widget in a host, in place of the one that the host has, and
// returns the host. widget is the address of a GtkWidget: what the method Native
// of gotk4 returns, or the unsafe.Pointer of a *C.GtkWidget.
//
// The host keeps the widget until it gets another one, until [RemoveContent], or
// until the node is destroyed. It is an error to give it a widget that has a
// parent, a window, a popover, or a widget that the host is in.
//
// An address does not keep a Go object alive that stands for the widget, and that
// may own the only reference. So if nothing else uses the object afterwards, call
// [runtime.KeepAlive] with it after Content.
func Content[P unsafe.Pointer | uintptr](host nativane.NativeHost, widget P) nativane.NativeHost {
	platform.CallWith(host, "gtk", "Content", C.nva_gtk_native_host_set_content, uintptr(widget))
	return host
}

// RemoveContent takes the widget out of a host, so that it can be used elsewhere.
// Without effect if there is none. Who wants to keep the widget needs a reference
// of its own. It loses its parent with the next iteration of the main loop.
func RemoveContent(host nativane.NativeHost) {
	platform.Call(host, "gtk", "RemoveContent", C.nva_gtk_native_host_remove_content)
}
