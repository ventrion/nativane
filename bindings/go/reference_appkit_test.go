//go:build appkit

package nativane_test

import (
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/appkittest"
)

func init() { isMainOnly = true }

func TestReferenceView(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		window(ui, appkittest.Calendar(ui))
		return nil
	})
	for _, err := range told {
		t.Error(err)
	}
}

// AppKit works on the first thread of the process, where only main runs.
func TestAnotherGoroutineThanMainIsRefused(t *testing.T) {
	err := nativane.NewApp("org.example.Test").Run(func(nativane.UI) error {
		t.Error("the interface is built")
		return nil
	})
	if err == nil {
		t.Fatal("it has started")
	}
	contains(t, err.Error(), "the application cannot start: ", "main thread")
	// Nor does it harm the one that is right.
	run(t, func(ui nativane.UI) []func() {
		ui.Window()
		return nil
	})
}
