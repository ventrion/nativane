//go:build !gtk && !win32 && !appkit

package main

import nativane "github.com/ventrion/nativane/bindings/go"

// content is not run by the suite without the capability for it.
func content(ui nativane.UI) error {
	ui.Window()
	return nil
}
