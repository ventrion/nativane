// The platform widget of the skill for coding agents (skills/nativane) on Windows,
// as `cargo xtask gen` copies it into its reference.

//go:build win32

package nativane_test

import (
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/win32"
)

func showCalendar(ui nativane.UI) nativane.NativeHost {
	// snippet: win32
	// The class of the control, its text, its styles, and its natural size.
	const tabStop = 0x00010000 // WS_TABSTOP
	calendar := win32.Control(ui, "SysMonthCal32", "", tabStop, 230, 165)
	host := win32.Content(ui.NativeHost().AccessibleLabel("Calendar"), calendar)
	// end: win32
	return host
}

func TestReferenceCalendar(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		window(ui, showCalendar(ui))
		return nil
	})
	for _, err := range told {
		t.Error(err)
	}
}
