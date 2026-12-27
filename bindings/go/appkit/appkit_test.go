//go:build darwin

package appkit_test

import (
	"os"
	"strings"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
	"github.com/ventrion/nativane/bindings/go/internal/appkittest"
)

// AppKit works on the thread of main, and tests run on goroutines of their own.
var toMain = make(chan func())

func TestMain(m *testing.M) {
	go func() {
		code := m.Run()
		toMain <- func() { os.Exit(code) }
	}()
	for function := range toMain {
		function()
	}
}

// Who owns a view, and the errors.
func TestContent(t *testing.T) {
	check := func(isTrue bool, what string) {
		t.Helper()
		if !isTrue {
			t.Error("not true: ", what)
		}
	}
	var hosted, kept appkittest.View
	var told []string
	application := func() error {
		app := nativane.NewApp("org.example.Test")
		app.OnError(func(err *nativane.Error) { told = append(told, err.Error()) })
		return app.Run(func(ui nativane.UI) error {
			hosted, kept = appkittest.New(), appkittest.New()
			host := appkit.Content(ui.NativeHost().Grow(1), hosted.Pointer)
			hosted.Release()
			check(hosted.IsAlive(), "the host has it")
			other := ui.NativeHost()
			ui.Window().Child(ui.Column().Children(host, other))
			// In a turn after the one that shows the window.
			ui.Post(func() {
				ui.Post(func() {
					check(hosted.IsShown(), "it is in the window")
					appkit.Content(other, uintptr(kept.Pointer))
					check(kept.IsShown(), "so is the other one")
					appkit.RemoveContent(other)
					check(!kept.IsShown(), "it was taken out")
					other.Destroy()
					appkit.Content(other, kept.Pointer)
					appkit.Content(host, uintptr(0))
					appkit.Content(host, appkittest.NewObject())
					appkit.RemoveContent(nativane.NativeHost{})
					ui.Quit()
				})
			})
			return nil
		})
	}
	done := make(chan error)
	toMain <- func() { done <- application() }
	if err := <-done; err != nil {
		t.Fatal(err)
	}
	check(!hosted.IsAlive() && kept.IsAlive(), "the end gives the references back")
	kept.Release()
	check(!kept.IsAlive(), "the test was the last owner")
	if len(told) != 4 {
		t.Fatalf("not four errors: %q", told)
	}
	for i, start := range []string{"appkit.Content: the node was destroyed", "appkit.Content: the view is NULL",
		"appkit.Content: the object is not an NSView", "NativeHost.RemoveContent: there is no node"} {
		check(strings.Contains(told[i], "appkit_test.go:") && strings.Contains(told[i], ": "+start), told[i])
	}
}
