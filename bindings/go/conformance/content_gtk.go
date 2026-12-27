//go:build gtk

package main

/*
#cgo LDFLAGS: -lgtk-4

// Without the headers of GTK, which take longer to compile than all the rest.
extern void *gtk_drawing_area_new(void);
extern void *gtk_entry_new(void);
*/
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/gtk"
)

// content has a widget of GTK in a native host, replaced, given the focus and
// taken out.
func content(ui nativane.UI) error {
	log := newEventLog(ui)
	host := gtk.Content(ui.NativeHost().ID("host"), C.gtk_drawing_area_new())
	ui.Window().ID("main").Child(ui.Column().Children(
		host,
		button(ui, log, "replace", func() { gtk.Content(host, C.gtk_entry_new()) }),
		button(ui, log, "focus", func() { host.Focus() }),
		button(ui, log, "remove", func() { gtk.RemoveContent(host) }),
		log.label(),
	))
	return nil
}
