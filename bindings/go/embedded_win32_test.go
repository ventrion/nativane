//go:build windows && win32

package nativane_test

import (
	"slices"
	"testing"

	"github.com/ventrion/nativane/bindings/go/internal/embedtest"
	"github.com/ventrion/nativane/bindings/go/win32"
)

// Only Windows asks no window for its size.
func TestEmbeddedSizes(t *testing.T) {
	embedded(t, func() {
		around := embedtest.New()
		defer around.End()
		p := newPage()
		running := p.start(t, around)
		defer running.Quit()
		before := win32.SizesOf(p.widget, -1)
		check(t, 0 < before.LeastWidth && before.LeastWidth <= before.NaturalWidth, before)
		check(t, 0 < before.LeastHeight && before.LeastHeight <= before.NaturalHeight, before)

		p.act = func() { p.button.Text("Save as a name that is much longer than before") }
		embedtest.SizeChanges = nil
		p.click(t)
		loopUntil(t, func() bool { return slices.Contains(embedtest.SizeChanges, p.widget) })
		after := win32.SizesOf(p.widget, -1)
		check(t, after.NaturalWidth > before.NaturalWidth, before, after)
		check(t, win32.SizesOf(p.widget, 1000).LeastWidth == after.LeastWidth, after)
		running.Quit()
		check(t, win32.SizesOf(p.widget, -1) == win32.Sizes{}, "after the end")
	})
}
