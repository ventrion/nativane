package nativane_test

import (
	"errors"
	"fmt"
	"runtime"
	"strings"
	"testing"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/embedtest"
	"github.com/ventrion/nativane/bindings/go/internal/extensiontest"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// Embedded Windows: a page of Nativane in a program with windows and a loop of its own.

func embedded(t *testing.T, test func()) {
	t.Helper()
	if !embedtest.Available {
		t.Skip("the library without a screen embeds nothing")
	}
	onMain(func() {
		embedtest.Begin()
		test()
		turns()
	})
}

func turns() {
	for range 20 {
		embedtest.Pass()
	}
}

func loopUntil(t *testing.T, holds func() bool) {
	t.Helper()
	since := time.Now()
	for !holds() {
		if time.Since(since) > 20*time.Second {
			panic("the loop of the program waits in vain")
		}
		embedtest.Pass()
	}
}

func check(t *testing.T, isTrue bool, what ...any) {
	t.Helper()
	if !isTrue {
		t.Error("not true: ", fmt.Sprint(what...))
	}
}

func here() int {
	_, _, line, _ := runtime.Caller(1)
	return line
}

type page struct {
	app            *nativane.App
	ui             nativane.UI
	window         nativane.Window
	button         nativane.Button
	clicks, closed int
	errors         []string
	widget         uintptr
	act            func()
}

func newPage() *page {
	p := &page{app: nativane.NewApp("org.example.Page")}
	p.app.OnError(func(err *nativane.Error) { p.errors = append(p.errors, err.Error()) })
	return p
}

func (p *page) start(t *testing.T, around embedtest.Around) *nativane.Running {
	t.Helper()
	running, err := p.app.Start(func(ui nativane.UI) error {
		p.ui = ui
		p.button = ui.Button().Text("Save").OnClick(func() {
			p.clicks++
			if p.act != nil {
				p.act()
			}
		})
		p.window = ui.Window().Child(p.button).OnClosed(func() { p.closed++ })
		widget := embedtest.Widget(p.window)
		check(t, widget != 0 && embedtest.Widget(p.window) == widget, "the same widget")
		p.widget = widget
		around.Put(widget)
		return nil
	})
	if err != nil {
		panic(err)
	}
	return running
}

// perform clicks, and leaves the errors of the handler.
func (p *page) perform(t *testing.T) {
	t.Helper()
	loopUntil(t, func() bool { return testsupport.Perform(p.button.Handle(), "click") == nil })
}

// The click comes once the page is on the screen.
func (p *page) click(t *testing.T) {
	t.Helper()
	before := p.clicks
	loopUntil(t, func() bool { return testsupport.Perform(p.button.Handle(), "click") == nil })
	loopUntil(t, func() bool { return p.clicks > before })
	p.errors = nil // Those of clicks that came before the page was shown.
}

func TestEmbeddedWithoutAScreen(t *testing.T) {
	if embedtest.Available {
		t.Skip("has widgets")
	}
	onMain(func() {
		running, err := nativane.NewApp("org.example.Page").Start(func(ui nativane.UI) error {
			ui.Window()
			return nil
		})
		check(t, running == nil && err != nil &&
			strings.Contains(err.Error(), "cannot start"), err)
		running.Quit()
		check(t, !running.IsRunning())
	})
}

func TestEmbeddedEndsFromEitherSide(t *testing.T) {
	embedded(t, func() {
		around := embedtest.New()
		p := newPage()
		running := p.start(t, around)
		check(t, running.IsRunning())
		p.click(t)
		running.Quit()
		check(t, p.closed == 1 && !running.IsRunning(), "at once")
		running.Quit()
		check(t, p.closed == 1 && p.ui.Label().Handle() == 0)

		// The window around first. Without the handle, too.
		other := newPage()
		other.start(t, around)
		runtime.GC()
		other.click(t)
		check(t, other.closed == 0)
		around.End()
		loopUntil(t, func() bool { return other.closed == 1 })
	})
}

func TestEmbeddedQuitInAHandlerAndOnAnotherGoroutine(t *testing.T) {
	embedded(t, func() {
		around := embedtest.New()
		defer around.End()
		p := newPage()
		running := p.start(t, around)
		isLater := false
		p.act = func() {
			running.Quit()
			isLater = running.IsRunning() && p.closed == 0
		}
		p.click(t)
		loopUntil(t, func() bool { return !running.IsRunning() })
		check(t, isLater && p.closed == 1)

		other := newPage()
		running = other.start(t, around)
		done := make(chan uintptr)
		go func() {
			// Refused, and the Window stays as it is.
			done <- embedtest.Widget(other.window)
		}()
		check(t, <-done == 0, "no widget on another goroutine")
		go func() {
			running.Quit()
			done <- 0
		}()
		<-done
		// The end comes after the handlers of its windows.
		loopUntil(t, func() bool { return !running.IsRunning() })
		check(t, other.closed == 1)
	})
}

func TestEmbeddedPanicOfAHandler(t *testing.T) {
	embedded(t, func() {
		around := embedtest.New()
		defer around.End()
		p := newPage()
		running := p.start(t, around)
		defer running.Quit()
		p.click(t)
		p.act = func() { panic("no such profile") }
		p.perform(t)
		loopUntil(t, func() bool { return len(p.errors) > 0 })
		check(t, strings.Contains(p.errors[len(p.errors)-1], "no such profile"), p.errors)
		// The page goes on.
		p.act = nil
		p.click(t)
		check(t, running.IsRunning() && p.closed == 0)
	})
}

// Such as a program of which a drawing quits: the event comes outside every turn, so the
// application ends within it, and no turn is left that could free the instance.
func TestEmbeddedAnInstanceWhoseInternalEventEndsTheApplicationIsFreed(t *testing.T) {
	embedded(t, func() {
		around := embedtest.New()
		defer around.End()
		// Starts an application with one instance.
		start := func(ends bool) *nativane.Running {
			var running *nativane.Running
			running, err := nativane.NewApp("org.example.Page").Start(func(ui nativane.UI) error {
				number := extensiontest.NewStepper(ui)
				ui.Window().Child(number)
				if ends {
					number.OnAsk(func() { running.Quit() })
				}
				return nil
			})
			if err != nil {
				panic(err)
			}
			return running
		}
		first := start(true)
		extensiontest.Ask()
		check(t, !first.IsRunning())
		// The next extension that is made frees it.
		second := start(false)
		check(t, extensiontest.Count() == 1, extensiontest.Count())
		second.Quit()
		check(t, extensiontest.Count() == 0 && extensiontest.FreedWithin() == 0,
			extensiontest.Count(), extensiontest.FreedWithin())
	})
}

func TestEmbeddedErrorsSayWhere(t *testing.T) {
	embedded(t, func() {
		app := nativane.NewApp("org.example.Page")
		line := 0
		running, err := app.Start(func(ui nativane.UI) error {
			window := ui.Window().Child(ui.Label())
			window.Child(ui.Label())
			line = here() - 1
			return nil
		})
		var build *nativane.BuildError
		check(t, running == nil && errors.As(err, &build) && len(build.Errors) == 1, err)
		check(t, strings.Contains(fmt.Sprint(err), fmt.Sprintf("embedded_test.go:%d", line)), err)

		wrong := errors.New("no settings")
		_, err = app.Start(func(ui nativane.UI) error { ui.Window(); return wrong })
		check(t, errors.Is(err, wrong), err)
		_, err = app.Start(func(nativane.UI) error { return nil })
		check(t, err != nil && strings.Contains(err.Error(), "make one with ui.Window()"), err)
		_, err = nativane.NewApp("Page").Start(func(nativane.UI) error { return nil })
		check(t, err != nil && strings.Contains(err.Error(), "cannot start"), err)
		_, err = app.Start(nil)
		check(t, err != nil)
		func() {
			defer func() { check(t, recover() == "no more") }()
			app.Start(func(ui nativane.UI) error { panic("no more") })
		}()
	})
}

func TestEmbeddedWidgetThatCannotBeHad(t *testing.T) {
	embedded(t, func() {
		around := embedtest.New()
		defer around.End()
		p := newPage()
		running := p.start(t, around)
		defer running.Quit()
		isDone := false
		var closed nativane.Window
		var around2 *embedtest.Around
		p.act = func() {
			check(t, embedtest.Widget(p.window) != 0, "that of the first turn")
			window := p.ui.Window().Child(p.ui.Label())
			second := embedtest.New()
			second.Put(embedtest.Widget(window))
			window.OnClosed(func() { closed, around2 = window, &second })
			window.Close()
			check(t, embedtest.Widget(nativane.Window{}) == 0, "of none")
			p.errors, isDone = nil, true
		}
		p.click(t)
		check(t, isDone)
		loopUntil(t, func() bool { return around2 != nil })
		check(t, embedtest.Widget(closed) == 0, "of a Window that is gone")
		around2.End()
		p.errors = nil

		// One that was not asked for is shown by the library itself.
		other := newPage()
		var shown nativane.Window
		second, err := other.app.Start(func(ui nativane.UI) error {
			shown = ui.Window().Child(ui.Label())
			return nil
		})
		if err != nil {
			panic(err)
		}
		defer second.Quit()
		check(t, embedtest.Widget(shown) == 0)
		// The line is that of the call, which here is in the helper.
		check(t, len(other.errors) == 1 &&
			strings.Contains(other.errors[0], "internal/embedtest/") &&
			strings.Contains(other.errors[0], "Widget"), other.errors)
	})
}

func TestEmbeddedTwoApplications(t *testing.T) {
	embedded(t, func() {
		around, other := embedtest.New(), embedtest.New()
		defer around.End()
		defer other.End()
		first, second := newPage(), newPage()
		var running *nativane.Running
		first.act = func() { running = second.start(t, other) }
		one := first.start(t, around)
		first.click(t)
		first.act = nil
		second.click(t)

		var refused error
		second.act = func() {
			refused = nativane.NewApp("org.example.Test").Run(func(nativane.UI) error { return nil })
		}
		second.click(t)
		check(t, refused != nil && strings.Contains(refused.Error(), "callback"), refused)

		second.act = one.Quit
		second.click(t)
		loopUntil(t, func() bool { return first.closed == 1 })
		check(t, second.closed == 0 && running.IsRunning())
		running.Quit()
		check(t, second.closed == 1)
	})
}
