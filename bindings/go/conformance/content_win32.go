//go:build win32

package main

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/win32"
)

// content has a control of Windows in a native host, replaced, given the focus and
// taken out.
func content(ui nativane.UI) error {
	const tabStop = 0x00010000 // WS_TABSTOP
	log := newEventLog(ui)
	host := win32.Content(ui.NativeHost().ID("host"), win32.Control(ui, "Static", "", 0, 100, 20))
	ui.Window().ID("main").Child(ui.Column().Children(
		host,
		button(ui, log, "replace", func() {
			win32.Content(host, win32.Control(ui, "Edit", "", tabStop, 100, 20))
		}),
		button(ui, log, "focus", func() { host.Focus() }),
		button(ui, log, "remove", func() { win32.RemoveContent(host) }),
		log.label(),
	))
	return nil
}
