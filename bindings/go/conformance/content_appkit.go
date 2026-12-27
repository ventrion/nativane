//go:build appkit

package main

/*
#cgo CFLAGS: -x objective-c
#cgo LDFLAGS: -framework AppKit
#import <AppKit/AppKit.h>

static void *new_drawing(void) { return [[NSView alloc] init]; }
static void *new_field(void) { return [[NSTextField alloc] init]; }
*/
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
)

// content has a view of AppKit in a native host, replaced, given the focus and taken
// out. The program ends soon, so it keeps its references.
func content(ui nativane.UI) error {
	log := newEventLog(ui)
	host := appkit.Content(ui.NativeHost().ID("host"), C.new_drawing())
	ui.Window().ID("main").Child(ui.Column().Children(
		host,
		button(ui, log, "replace", func() { appkit.Content(host, C.new_field()) }),
		button(ui, log, "focus", func() { host.Focus() }),
		button(ui, log, "remove", func() { appkit.RemoveContent(host) }),
		log.label(),
	))
	return nil
}
