package nativane_test

import (
	"errors"
	"fmt"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// A signal is computed from its inputs alone: what its function reads besides is an error,
// as the signal would not follow it (ADR 0036). The tests of the binding for Rust are the
// model: crates/nativane/tests/inputs.rs.

const (
	readState   = "this state is read but is no input: name it with nativane.Combine\n"
	readSignal  = "this signal is read but is no input: name it with nativane.Combine\n"
	readRecords = "these records are read but are no input: name what Selected or MapRecords " +
		"makes of them with nativane.Combine\n"
)

// toldBy has the errors of an interface, each with its line below that of the call.
func toldBy(t *testing.T, build func(ui nativane.UI)) string {
	t.Helper()
	_, own, here, _ := runtime.Caller(1)
	var told strings.Builder
	onMain(func() {
		err := nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			build(ui)
			ui.Window()
			runSteps(ui, nil)
			return nil
		})
		var wrong *nativane.BuildError
		if !errors.As(err, &wrong) {
			return
		}
		for _, one := range wrong.Errors {
			equal(t, filepath.Base(one.File), filepath.Base(own))
			fmt.Fprintf(&told, "%d %s.%s: %s\n", one.Line-here, one.Type, one.Method, one.Message)
		}
	})
	return told.String()
}

func namesOf(ui nativane.UI) *nativane.Records[string] {
	return nativane.NewRecords(ui, []string{"Ada", "Bob"}, func(name string) string { return name })
}

func TestWhatIsNoInputIsToldWithTheLineOfTheSignal(t *testing.T) {
	told := toldBy(t, func(ui nativane.UI) {
		amount, tip := nativane.NewState(ui, 100), nativane.NewState(ui, 10)
		share := nativane.Map(amount, func(n int) int { return n + tip.Get() })
		// The value is the one computed.
		equal(t, share.Get(), 110)
		twice := nativane.Map(tip, func(n int) int { return 2 * n })
		sum := nativane.Combine(amount, tip, func(a, b int) int { return a + b + twice.Get() })
		equal(t, sum.Get(), 130)
		some := nativane.MapRecords(namesOf(ui), func(names []string) bool {
			return len(names) > tip.Get()
		})
		equal(t, some.Get(), false)
	})
	equal(t, told, "2 nativane.Map: "+readState+"6 nativane.Combine: "+readSignal+
		"8 nativane.MapRecords: "+readState)

	told = toldBy(t, func(ui nativane.UI) {
		names, chosen := namesOf(ui), nativane.NewState(ui, "Ada")
		name := nativane.Map(chosen, func(key string) string {
			name, _ := names.Get(key)
			return name
		})
		equal(t, name.Get(), "Ada")
		count := nativane.Map(chosen, func(string) int { return len(names.All()) })
		equal(t, count.Get(), 2)
		// Its own.
		own := nativane.MapRecords(names, func(all []string) bool { return len(all) == len(names.All()) })
		equal(t, own.Get(), true)
	})
	equal(t, told, "2 nativane.Map: "+readRecords+"7 nativane.Map: "+readRecords)
}

func TestALineIsToldOfOnce(t *testing.T) {
	told := toldBy(t, func(ui nativane.UI) {
		amount, tip := nativane.NewState(ui, 100), nativane.NewState(ui, 10)
		for range 3 {
			nativane.Map(amount, func(n int) int { return n + tip.Get() + tip.Get() })
		}
		nativane.Map(amount, func(n int) int { return n - tip.Get() })
	})
	equal(t, told, "3 nativane.Map: "+readState+"5 nativane.Map: "+readState)
}

func TestInputsAndNestedFunctionsAreRead(t *testing.T) {
	told := toldBy(t, func(ui nativane.UI) {
		a, b := nativane.NewState(ui, 1), nativane.NewState(ui, 2)
		twice := nativane.Map(b, func(n int) int { return n + b.Get() })
		sum := nativane.Combine(a, twice, func(int, int) int { return a.Get() + twice.Get() })
		equal(t, sum.Get(), 5)
		b.Set(3)
		equal(t, sum.Get(), 7)
		// A signal that is made within a function has inputs of its own.
		nested := nativane.Map(a, func(int) bool {
			return nativane.Map(b, func(n int) int { return n + b.Get() }) != nil
		})
		equal(t, nested.Get(), true)
		// One that is also read there hides an input.
		hidden := nativane.Map(a, func(n int) int {
			return n + nativane.Map(b, func(n int) int { return -n }).Get()
		})
		equal(t, hidden.Get(), -2)
	})
	equal(t, told, "13 nativane.Map: "+readSignal)
}

func TestItIsToldOnceAndNotAtEachChange(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		amount, tip := nativane.NewState(ui, 100), nativane.NewState(ui, 10)
		share := nativane.Map(amount, func(n int) string {
			if n > 100 {
				n += tip.Get()
			}
			return fmt.Sprint(n)
		})
		label := ui.Label().BindText(share)
		window(ui, label)
		more := func() { amount.Update(func(n int) int { return n + 1 }) }
		return []func(){more, more, more, func() { expect(t, label, "text", `String("113")`) }}
	})
	equal(t, messages(told), "nativane.Map: "+readState)
}

func TestASignalInARowIsToldOfOnceForAllRows(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		names, unit := namesOf(ui), nativane.NewState(ui, "kB")
		list := nativane.ListRecords(ui.List().Height(200), names,
			func(name nativane.Signal[string]) nativane.Child {
				return ui.Label().BindText(nativane.Map(name, func(name string) string {
					return name + unit.Get()
				}))
			})
		window(ui, list)
		return []func(){func() { names.Put("Cleo") }, func() {}}
	})
	equal(t, messages(told), "nativane.Map: "+readState)
}

func TestWhatComputesNoSignalReadsWhatItLikes(t *testing.T) {
	seen := map[string]bool{}
	told := run(t, func(ui nativane.UI) []func() {
		names, unit := namesOf(ui), nativane.NewState(ui, "kB")
		lengthOf := func(text string) int { return len(text) }
		size := nativane.Map(unit, lengthOf)
		see := func(what string) {
			_, isThere := names.Get("Ada")
			equal(t, isThere && len(unit.Get()) == size.Get() && len(names.All()) == 2, true)
			seen[what] = true
		}
		see("build")
		list := nativane.ListRecords(ui.List().Height(200), names,
			func(name nativane.Signal[string]) nativane.Child {
				see("row")
				return ui.Label().Text(name.Get())
			})
		nativane.TableRecords(columns(ui, 1), names, func(name string) []string {
			see("cells")
			return []string{name}
		})
		host := nativane.Follow(ui.NativeHost(), size, func(int) { see("follow") })
		button := ui.Button().OnClick(func() {
			see("handler")
			ui.Post(func() { see("posted") })
			names.SortFunc(func(a, b string) int {
				see("order")
				return strings.Compare(b, a)
			})
			// A function that computes, called from here.
			equal(t, nativane.Map(unit, lengthOf).Get(), 2)
		})
		window(ui, list, host, button)
		return []func(){func() { click(t, button) }, func() {}, func() {}}
	})
	equal(t, messages(told), "")
	for _, what := range []string{"build", "row", "cells", "follow", "handler", "posted", "order"} {
		if !seen[what] {
			t.Error("not seen:", what)
		}
	}
}

func TestAWrongChangeAndAPanicLeaveNoOtherError(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		window(ui)
		a, b := nativane.NewState(ui, 1), nativane.NewState(ui, 2)
		return []func(){func() {
			nativane.Map(a, func(n int) int {
				b.Update(func(n int) int { return n + 1 })
				return n
			})
			nativane.Map(a, func(int) int { panic("on purpose") })
			equal(t, b.Get(), 2)
		}}
	})
	equal(t, messages(told), "State.Update: nothing can be changed while a signal, a text of a "+
		"row or an order is computed\nnativane.Map: panic: on purpose\n")
}

// The text of the error is built only for who is told, which a read in a handler and
// that of an input are not.
func TestAReadThatIsNotToldOfAllocatesNothing(t *testing.T) {
	var outside, asInput float64 = -1, -1
	run(t, func(ui nativane.UI) []func() {
		ui.Window()
		state := nativane.NewState(ui, 1)
		return []func(){func() {
			outside = testing.AllocsPerRun(100, func() { state.Get() })
			nativane.Map(state, func(int) int {
				asInput = testing.AllocsPerRun(100, func() { state.Get() })
				return 0
			})
		}}
	})
	if outside != 0 || asInput != 0 {
		t.Errorf("a Get allocates %v times in a handler and %v times as an input", outside, asInput)
	}
}
