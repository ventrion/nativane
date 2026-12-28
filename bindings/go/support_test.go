package nativane_test

import (
	"fmt"
	"os"
	"strings"
	"testing"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// GTK takes one thread for all applications of a process, and that of main is
// free: the tests run on goroutines of their own.
var toMain = make(chan func())

// isMainOnly says whether an application runs on the goroutine of main alone, as with
// AppKit.
var isMainOnly bool

func TestMain(m *testing.M) {
	if name := os.Getenv("NATIVANE_TEST_PROGRAM"); name != "" {
		programs[name]()
		return
	}
	go func() {
		code := m.Run()
		toMain <- func() { os.Exit(code) }
	}()
	for function := range toMain {
		function()
	}
}

// onMain runs a function on the goroutine of main, and takes a panic from there to
// the test.
func onMain(function func()) {
	done := make(chan any)
	toMain <- func() {
		defer func() { done <- recover() }()
		function()
	}
	if value := <-done; value != nil {
		panic(value)
	}
}

// interfaceOf builds an interface and returns what the user does then, each step
// in a turn of its own, so that the effect of one is there for the next.
type interfaceOf func(ui nativane.UI) (steps []func())

// run runs an application until all steps are done, and returns what OnError was
// told.
func run(t *testing.T, build interfaceOf) (told []*nativane.Error) {
	t.Helper()
	onMain(func() {
		app := nativane.NewApp("org.example.Test")
		app.OnError(func(err *nativane.Error) { told = append(told, err) })
		if err := app.Run(func(ui nativane.UI) error {
			// The user can act only on what the first turn has shown.
			runSteps(ui, append([]func(){func() {}}, build(ui)...))
			return nil
		}); err != nil {
			t.Error(err)
		}
	})
	return told
}

// stepRunsAgain is set by a step that has to look again in the next turn, and
// stepRunsSince says since when it does.
var (
	stepRunsAgain bool
	stepRunsSince time.Time
)

// shownByNow is for a step that looks at what the platform shows, which may be
// later than the turn does it: with GTK the rows in view may be known only with
// the next picture. If it is not there, the step runs again, and has to return at
// once. After 10 s it is said to be there, so that the check which follows says
// what is wrong.
func shownByNow(isThere bool) bool {
	if isThere {
		return true
	}
	if stepRunsSince.IsZero() {
		stepRunsSince = time.Now()
	}
	if time.Since(stepRunsSince) > 10*time.Second {
		return true
	}
	stepRunsAgain = true
	return false
}

func runSteps(ui nativane.UI, steps []func()) {
	ui.Post(func() {
		if len(steps) == 0 {
			ui.Quit()
			return
		}
		// Also after a panic.
		defer func() {
			if stepRunsAgain {
				stepRunsAgain = false
				runSteps(ui, steps)
				return
			}
			stepRunsSince = time.Time{}
			runSteps(ui, steps[1:])
		}()
		steps[0]()
	})
}

// window makes the only window of an interface, with these nodes in it.
func window(ui nativane.UI, children ...nativane.Child) {
	ui.Window().Child(ui.Column().Children(children...))
}

func perform(t *testing.T, node nativane.Child, action string) {
	t.Helper()
	if err := testsupport.Perform(node.Handle(), action); err != nil {
		t.Error(err)
	}
}

func click(t *testing.T, button nativane.Button) {
	t.Helper()
	perform(t, button, "click")
}

// expect compares a property as Rust shows it.
func expect(t *testing.T, node nativane.Child, property, value string) {
	t.Helper()
	if found := testsupport.Property(node.Handle(), property); found != value {
		t.Errorf("%s is %s, not %s", property, found, value)
	}
}

func equal[T comparable](t *testing.T, found, expected T) {
	t.Helper()
	if found != expected {
		t.Errorf("\nfound:    %v\nexpected: %v", found, expected)
	}
}

// messages has the errors without their places, and without what the versions of
// Go say differently.
func messages(errs []*nativane.Error) string {
	var all strings.Builder
	for _, err := range errs {
		message, _, _ := strings.Cut(err.Message, " (at ")
		message, _, _ = strings.Cut(message, " (obsolete")
		message = strings.Replace(message, "runtime error: panic called", "panic called", 1)
		fmt.Fprintf(&all, "%s.%s: %s\n", err.Type, err.Method, message)
	}
	return all.String()
}

// printed returns what the binding prints meanwhile.
func printed(t *testing.T, work func()) string {
	t.Helper()
	file, err := os.CreateTemp(t.TempDir(), "stderr")
	if err != nil {
		t.Fatal(err)
	}
	defer file.Close()
	before := os.Stderr
	os.Stderr = file
	defer func() { os.Stderr = before }()
	work()
	all, err := os.ReadFile(file.Name())
	if err != nil {
		t.Fatal(err)
	}
	return string(all)
}

func contains(t *testing.T, text string, parts ...string) {
	t.Helper()
	for _, part := range parts {
		if !strings.Contains(text, part) {
			t.Errorf("there is no %q in:\n%s", part, text)
		}
	}
}
