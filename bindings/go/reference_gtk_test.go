// The platform widget of the skill for coding agents (skills/nativane), as
// `cargo xtask gen` copies it into its reference.

//go:build gtk

package nativane_test

import (
	"testing"
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/gtk"
	"github.com/ventrion/nativane/bindings/go/internal/gtktest"
)

// snippet: NativeHost
// showWidget puts a widget of GTK into the interface, with the package
// bindings/go/gtk. The pointer is that of a GtkWidget, from any binding of GTK4
// or from cgo: what gotk4 returns from Native, for example.
func showWidget(ui nativane.UI, widget unsafe.Pointer) nativane.NativeHost {
	// A widget asks for little space, so say what it gets.
	host := ui.NativeHost().ID("chart").AccessibleLabel("Chart").Width(200).Height(100)
	return gtk.Content(host, widget)
}

// end: NativeHost

func TestReferenceWidget(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		window(ui, showWidget(ui, gtktest.New().Pointer))
		return nil
	})
	for _, err := range told {
		t.Error(err)
	}
}
