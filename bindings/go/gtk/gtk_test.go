//go:build !windows && !darwin

package gtk_test

import (
	"strings"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/gtk"
	"github.com/ventrion/nativane/bindings/go/internal/gtktest"
)

// Who owns a widget, and the errors.
func TestContent(t *testing.T) {
	check := func(isTrue bool, what string) {
		t.Helper()
		if !isTrue {
			t.Error("not true: ", what)
		}
	}
	var second, kept gtktest.Widget
	var told []string
	app := nativane.NewApp("org.example.Test")
	app.OnError(func(err *nativane.Error) { told = append(told, err.Error()) })
	err := app.Run(func(ui nativane.UI) error {
		first := gtktest.New()
		second, kept = gtktest.New(), gtktest.New()
		host := gtk.Content(ui.NativeHost().Grow(1), first.Pointer)
		gtk.Content(host, uintptr(second.Pointer))
		check(!first.IsAlive() && second.IsAlive(), "nobody else owns the first one")
		ui.Window().Child(host)

		unused := ui.NativeHost()
		kept.Own()
		gtk.RemoveContent(gtk.Content(unused, kept.Pointer))
		check(kept.IsAlive(), "the test owns it")
		unused.Destroy()
		ui.Post(func() {
			refused := gtktest.New()
			gtk.Content(unused, refused.Pointer)
			check(refused.IsFloating(), "a refused widget stays as it is")
			refused.Own()
			refused.Disown()
			check(!refused.IsAlive(), "nobody else owns the refused one")
			gtk.Content(host, uintptr(0))
			gtk.RemoveContent(nativane.NativeHost{})
			ui.Quit()
		})
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	check(!second.IsAlive() && kept.IsAlive(), "the end gives the references back")
	kept.Disown()
	check(!kept.IsAlive(), "the test was the last owner")
	if len(told) != 3 {
		t.Fatalf("not three errors: %q", told)
	}
	for i, start := range []string{"gtk.Content: the node was destroyed", "gtk.Content: ",
		"NativeHost.RemoveContent: there is no node"} {
		check(strings.Contains(told[i], "gtk_test.go:") && strings.Contains(told[i], ": "+start), told[i])
	}
}
