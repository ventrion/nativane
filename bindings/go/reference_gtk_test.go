// The platform widget of the skill for coding agents (skills/nativane), as
// `cargo xtask gen` copies it into its reference.

//go:build gtk

package nativane_test

import (
	"fmt"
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
// It follows a state: show gives it the value.
func showWidget(ui nativane.UI, widget unsafe.Pointer, level *nativane.State[float64],
	show func(level float64),
) nativane.NativeHost {
	// A widget asks for little space, so say what it gets.
	host := ui.NativeHost().ID("chart").AccessibleLabel("Chart").Width(200).Height(100)
	return nativane.Follow(gtk.Content(host, widget), level, show)
}

// end: NativeHost

func TestReferenceWidget(t *testing.T) {
	var seen []float64
	told := run(t, func(ui nativane.UI) []func() {
		level := nativane.NewState(ui, 0.5)
		window(ui, showWidget(ui, gtktest.New().Pointer, level, func(level float64) {
			seen = append(seen, level)
		}))
		return []func(){func() { level.Set(1) }, func() {}}
	})
	equal(t, fmt.Sprint(seen), "[0.5 1]")
	for _, err := range told {
		t.Error(err)
	}
}
