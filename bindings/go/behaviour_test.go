package nativane_test

import (
	"errors"
	"fmt"
	"io/fs"
	"math"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"reflect"
	"runtime"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// What the Go binding does besides calling the library: errors and panics,
// goroutines, and who owns what.

// line is that of the caller.
func line() int {
	_, _, line, _ := runtime.Caller(1)
	return line
}

func TestRunReturnsAllErrors(t *testing.T) {
	own := errors.New("no such file")
	var first int
	var err error
	onMain(func() {
		err = nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			first = line() + 1
			ui.Row().Gap(-8)
			ui.Window().
				Title("a").
				Child(ui.Label().
					Width(-4))
			nativane.NewState(ui, "").Set("\xff")
			ui.Label().BindText(nativane.NewState(ui, "\xff"))
			ui.Button().Destroy()
			return own
		})
	})
	var all *nativane.BuildError
	if !errors.As(err, &all) || !errors.Is(err, own) {
		t.Fatalf("this is no BuildError with the own error: %v", err)
	}
	equal(t, len(all.Errors), 3)
	for i, of := range []struct {
		method string
		line   int
	}{{"Row.Gap", first}, {"Label.Width", first + 4}, {"Label.BindText", first + 6}} {
		err := all.Errors[i]
		equal(t, err.Type+"."+err.Method, of.method)
		equal(t, err.Line, of.line)
		equal(t, filepath.Base(err.File), "behaviour_test.go")
	}
	contains(t, err.Error(), "nativane: the interface cannot be built:\n  ",
		fmt.Sprintf("behaviour_test.go:%d: Row.Gap: property \"gap\" takes", first), "\n  no such file")
}

func TestRunRefusesToStart(t *testing.T) {
	nothing := func(nativane.UI) error { return nil }
	for expected, start := range map[string]func() error{
		"cannot start":  func() error { return nativane.NewApp("no id").Run(nothing) },
		"has no window": func() error { return nativane.NewApp("org.example.Test").Run(nothing) },
		"function that builds the interface is nil": func() error {
			return nativane.NewApp("org.example.Test").Run(nil)
		},
	} {
		var err error
		onMain(func() { err = start() })
		if err == nil || !strings.Contains(err.Error(), expected) {
			t.Errorf("%q is not in: %v", expected, err)
		}
	}
}

func TestNilIsAnError(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		count := nativane.NewState(ui, 1)
		var none *nativane.State[int]
		label, column := ui.Label(), ui.Column()
		window(ui, label, column)
		return []func(){func() {
			ui.Button().OnClick(nil)
			ui.TextInput().OnChange(nil)
			ui.Checkbox().OnChange(nil)
			column.Child(nil)
			column.Children(nil, nativane.Label{}, ui.Label())
			column.Child((*nativane.Label)(nil))
			column.Insert(0, struct{ *nativane.Label }{})
			column.Insert(-1, ui.Label())
			label.Names(nil)
			label.BindText(nil)
			label.BindWidth((*nativane.State[nativane.Length])(nil))
			nativane.Map(none, func(n int) int { return n })
			equal(t, nativane.Map[int, int](count, nil).Get(), 0)
			nativane.Combine(count, none, func(a, b int) int { return a })
			nativane.Combine[int, int, int](count, count, nil)
			count.Update(nil)
			equal(t, ui.Post(nil), false)
			equal(t, count.Get(), 1)
		}}
	})
	equal(t, messages(told), `Button.OnClick: the handler is nil
TextInput.OnChange: the handler is nil
Checkbox.OnChange: the handler is nil
Column.Child: the child is nil
Column.Children: the child is nil
Column.Children: the child is nil
Column.Child: the child is nil
Column.Insert: the child is nil
Column.Insert: there is no position -1
Label.Names: the node is nil
Label.BindText: the signal is nil
Label.BindWidth: the signal is nil
nativane.Map: the signal is nil
nativane.Map: the function is nil
nativane.Combine: the signal is nil
nativane.Combine: the function is nil
State.Update: the function is nil
UI.Post: the function is nil
`)
}

// What was never made belongs to no application, so its errors are printed.
func TestZeroValuesAreErrors(t *testing.T) {
	text := printed(t, func() {
		var ui nativane.UI
		var count *nativane.State[int]
		var button nativane.Button
		button.Text("a").OnClick(func() {})
		ui.Window().Title("a").Child(ui.Label())
		ui.Quit()
		count.Set(1)
		equal(t, count.Get(), 0)
		equal(t, count.Handle(), 0)
		new(nativane.State[int]).Set(1)
		equal(t, ui.Post(func() {}), false)
		equal(t, nativane.Map(nativane.NewState(ui, 1), func(n int) int { return n + 1 }).Get(), 2)
		equal(t, nativane.Map(count, func(n int) int { return n + 1 }).Get(), 0)
	})
	var found []string
	for _, line := range strings.Split(strings.TrimSpace(text), "\n") {
		contains(t, line, "nativane: ", "behaviour_test.go:")
		found = append(found, strings.Split(line, ": ")[2])
	}
	equal(t, strings.Join(found, " "), "Button.Text Button.OnClick UI.Window UI.Label UI.Quit "+
		"State.Set State.Get State.Set UI.Post nativane.NewState nativane.Map")
}

func TestListsOfTexts(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		selection := ui.Select()
		window(ui, selection)
		few := func(texts string) string { return "Strings(Strings([" + texts + "]))" }
		return []func(){func() {
			selection.Options("A4", "a\x00ä\"")
			expect(t, selection, "options", few(`"A4", "a\0ä\""`))
			selection.Options()
			expect(t, selection, "options", few(""))
			many := make([]string, 5000)
			for index := range many {
				many[index] = fmt.Sprint("Option ", index)
			}
			selection.Options(many...)
			many[0] = "changed"
			selection.Options(many[:2]...)
			expect(t, selection, "options", few(`"changed", "Option 1"`))
			selection.Options("A4", "A4")
			selection.Options("A4", "")
			selection.Options("A4", "\xc3")
			expect(t, selection, "options", few(`"changed", "Option 1"`))
			selection.BindOptions(nativane.NewState(ui, []string{"a", "b"}))
			expect(t, selection, "options", few(`"a", "b"`))
			selection.BindOptions(nativane.NewState(ui, []string(nil)))
			expect(t, selection, "options", few(""))
		}}
	})
	equal(t, len(told), 3)
	contains(t, messages(told), "Select.Options: ", "number 1 is the same", "empty text", "UTF-8")
}

func TestValuesArriveAsTheyAre(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		label, column, input := ui.Label(), ui.Column(), ui.TextInput()
		window(ui, label, column, input)
		return []func(){func() {
			label.Width(200.5).Height(200).Height(nativane.Auto).Text("a\x00ä\"")
			expect(t, label, "width", "Length(Length(Some(200.5)))")
			expect(t, label, "height", "Length(Length(None))")
			expect(t, label, "text", `String("a\0ä\"")`)
			label.Text("")
			expect(t, label, "text", `String("")`)
			column.PaddingInsets(nativane.Insets{Top: 1, Left: 4.5})
			expect(t, column, "padding", "Insets(Insets { top: 1.0, right: 0.0, bottom: 0.0, left: 4.5 })")
			column.Gap(math.NaN())
			column.Align(nativane.Align(nativane.JustifyEnd))
			label.Text("\xc3")
			expect(t, label, "text", `String("")`)
			input.OnChange(func(text string) { equal(t, text, "ä\"€") })
		}, func() {
			perform(t, input, "type ä\"€")
			label.BindText(nativane.NewState(ui, "a\x00b"))
			expect(t, label, "text", `String("a\0b")`)
		}}
	})
	equal(t, len(told), 3)
	contains(t, messages(told), "Column.Gap: ", "Column.Align: ", "Label.Text: ")
}

func TestPanicsReachTheErrorHandler(t *testing.T) {
	var place int
	var reached []string
	told := run(t, func(ui nativane.UI) []func() {
		wrong := nativane.NewState(ui, false)
		var nothing *struct{ value int }
		panicking := func(work func()) nativane.Button { return ui.Button().OnClick(work) }
		buttons := []nativane.Button{
			panicking(func() {
				place = line() + 1
				panic("a text")
			}),
			panicking(func() { panic(fs.ErrNotExist) }),
			panicking(func() { nothing.value = 1 }),
			panicking(func() { wrong.Set(true) }),
			panicking(func() {
				derived := nativane.Map(wrong, func(bool) int { panic("at first") })
				equal(t, derived.Get(), 0)
				ui.Label().BindWidth(nativane.Map(derived, func(int) nativane.Length { panic("never") }))
			}),
			panicking(func() { ui.Post(func() { panic("later") }) }),
			panicking(func() { panic(nil) }),
		}
		input := ui.TextInput().OnChange(func(string) { panic("text") })
		box := ui.Checkbox().OnChange(func(bool) { panic("bool") })
		label := ui.Label().BindText(nativane.Map(wrong, func(wrong bool) string {
			if wrong {
				panic("computed")
			}
			return "right"
		}))
		all := ui.Column().Children(label, input, box)
		ui.Window().Child(all)
		steps := []func(){
			func() { perform(t, input, "type a") },
			func() { perform(t, box, "toggle") },
		}
		for _, button := range buttons {
			all.Child(button)
			steps = append(steps, func() { click(t, button) }, func() { reached = append(reached, "") })
		}
		return append(steps, func() { expect(t, label, "text", `String("right")`) })
	})
	equal(t, len(reached), 7)
	equal(t, messages(told), `TextInput.OnChange: panic: text
Checkbox.OnChange: panic: bool
Button.OnClick: panic: a text
Button.OnClick: panic: file does not exist
Button.OnClick: panic: runtime error: invalid memory address or nil pointer dereference
nativane.Map: panic: computed
nativane.Map: panic: at first
UI.Post: panic: later
Button.OnClick: panic: panic called with nil argument
`)
	contains(t, told[2].Message, fmt.Sprintf("behaviour_test.go:%d)", place))
	contains(t, told[4].Message, "behaviour_test.go:")
	contains(t, string(told[2].Stack), "behaviour_test.go")
	if !errors.Is(told[3], fs.ErrNotExist) {
		t.Error("the error of the panic is lost")
	}
}

func TestClipboard(t *testing.T) {
	var found []string
	take := func(text string) { found = append(found, text) }
	never := func(string) { t.Error("this must not run") }
	place := 0
	told := run(t, func(ui nativane.UI) []func() {
		window(ui)
		ui.CopyText("a\r\nb\u00fc")
		ui.PasteText(take)
		equal(t, len(found), 0)
		answered := func(count int, last string) func() {
			return func() {
				if shownByNow(len(found) >= count) {
					equal(t, len(found), count)
					equal(t, found[len(found)-1], last)
				}
			}
		}
		return []func(){
			answered(1, "a\nb\u00fc"),
			func() { ui.CopyText("") },
			func() { ui.PasteText(take) },
			answered(2, ""),
			func() { ui.CopyText("not \xff UTF-8") },
			func() { place = line(); ui.PasteText(nil) },
			func() { ui.PasteText(func(string) { panic("bad text") }) },
			func() { ui.PasteText(take) },
			answered(3, ""),
			func() {
				// Nothing that computes may use it, whether the library knows or not.
				nativane.Map(nativane.NewState(ui, 1), func(n int) int {
					ui.CopyText("computed")
					return n
				})
				nativane.NewRecords(ui, []int{1}, func(n int) string {
					ui.PasteText(never)
					return fmt.Sprint(n)
				})
			},
			// Comes too late.
			func() { ui.Quit(); ui.PasteText(never) },
		}
	})
	const refused = "nothing can be changed while a signal, a text of a row or an order is computed"
	equal(t, messages(told), `UI.CopyText: the string is not UTF-8: invalid utf-8 sequence of 1 bytes from index 4
UI.PasteText: the function is nil
UI.PasteText: panic: bad text
UI.CopyText: `+refused+`
UI.PasteText: `+refused+`
`)
	equal(t, told[1].Line, place)
}

// Such a call has no line of its own, so the error has that of the handler.
func TestAMethodAsAHandler(t *testing.T) {
	var place, posted int
	told := run(t, func(ui nativane.UI) []func() {
		gone, count := ui.Label(), nativane.NewState(ui, "")
		gone.Destroy()
		place = line() + 1
		button := ui.Button().OnClick(gone.Detach)
		input := ui.TextInput().OnChange(count.Set)
		window(ui, button, input)
		return []func(){
			func() { click(t, button) },
			func() { perform(t, input, "type a") },
			func() { equal(t, count.Get(), "a") },
			func() {
				posted = line() + 1
				ui.Post(gone.Destroy)
			},
			func() {},
		}
	})
	equal(t, messages(told), "Label.Detach: the node was destroyed\n"+
		"Label.Destroy: the node was destroyed\n")
	equal(t, told[0].Line, place)
	equal(t, told[1].Line, posted)
	equal(t, filepath.Base(told[0].File), "behaviour_test.go")
}

func TestTheErrorHandlerMayPanic(t *testing.T) {
	text := printed(t, func() {
		onMain(func() {
			app := nativane.NewApp("org.example.Test").OnError(func(err *nativane.Error) {
				panic("while handling " + err.Method)
			})
			err := app.Run(func(ui nativane.UI) error {
				row := ui.Row()
				button := ui.Button().OnClick(func() { panic("a panic") })
				window(ui, row, button)
				runSteps(ui, []func(){
					func() {}, func() { row.Gap(-1) }, func() { click(t, button) }, func() {},
				})
				return nil
			})
			if err != nil {
				t.Error(err)
			}
		})
	})
	contains(t, text, "App.OnError: panic: while handling Gap", "App.OnError: panic: while handling OnClick")
}

func TestAPanicWhileBuildingGoesOn(t *testing.T) {
	var value any
	var later nativane.UI
	text := printed(t, func() {
		onMain(func() {
			defer func() { value = recover() }()
			nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
				later = ui
				ui.Row().Gap(-1)
				panic("no way")
			})
		})
	})
	equal(t, value, any("no way"))
	// Perhaps the reason, and nobody else would tell.
	contains(t, text, "Row.Gap: ")
	equal(t, later.Post(func() {}), false)
	run(t, func(ui nativane.UI) []func() { ui.Window(); return nil })
}

// FailNow of a test does this. No frame of C is in between, so nothing is left.
func TestGoexitWhileBuilding(t *testing.T) {
	if isMainOnly {
		t.Skip("it needs an application on another goroutine than that of main")
	}
	output, status := runProgram(t, "goexit while building")
	equal(t, status, 0)
	equal(t, strings.Count(output, "\n"), 1)
	contains(t, output, "Row.Gap: ")
}

// An application of another goroutine may be replacing the value.
func TestSignalsOfAnotherGoroutine(t *testing.T) {
	signals, done := make(chan *nativane.State[int]), make(chan bool)
	onMain(func() {
		err := nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			go func() {
				defer close(signals)
				_ = nativane.NewApp("org.example.Other").Run(func(ui nativane.UI) error {
					other := nativane.NewState(ui, 1)
					signals <- other
					for n := range 100 {
						other.Set(n)
					}
					<-done
					return errors.New("not to be shown")
				})
			}()
			other, isThere := <-signals
			if !isThere {
				return errors.New("the platform allows one goroutine only")
			}
			defer func() { close(done); <-signals }()
			never := func(a, b int) int { t.Error("this must not run"); return a }
			own := nativane.NewState(ui, 1)
			text := printed(t, func() { equal(t, other.Get(), 0) })
			contains(t, text, "State.Get: this belongs to the goroutine")
			equal(t, nativane.Combine(own, other, never).Get(), 0)
			equal(t, nativane.Combine(other, own, never).Get(), 0)
			ui.TextInput().BindEnabled(nativane.Map(other, func(int) bool { t.Error("nor this"); return true }))
			return nil
		})
		if err == nil {
			t.Error("the wrong calls are lost")
		}
	})
}

// Each call is refused on another goroutine: it changes nothing, reads nothing and
// runs no function. The race detector sees whether it touches a value.
func TestOtherGoroutines(t *testing.T) {
	var lines []string
	told := run(t, func(ui nativane.UI) []func() {
		count := nativane.NewState(ui, 1)
		double := nativane.Map(count, func(n int) int { return 2 * n })
		label, column := ui.Label().Text("a"), ui.Column()
		window(ui, label, column)
		never := func(n int) int { t.Error("this must not run"); return n }
		calls := map[string]func(){
			"State.Get":    func() { equal(t, count.Get(), 0) },
			"State.Set":    func() { count.Set(5) },
			"State.Update": func() { count.Update(never) },
			"Signal.Get":   func() { equal(t, double.Get(), 0) },
			"nativane.Map": func() { equal(t, nativane.Map(count, never).Get(), 0) },
			"nativane.Combine": func() {
				nativane.Combine(count, double, func(a, b int) int { return never(a) })
			},
			"nativane.NewState": func() { nativane.NewState(ui, 1).Set(2) },
			"Label.Text":        func() { label.Text("b") },
			"Label.BindWidth": func() {
				label.BindWidth(nativane.NewState[nativane.Length](nativane.UI(ui), 3))
			},
			"Column.Child":   func() { column.Child(label) },
			"UI.Button":      func() { ui.Button().Text("b").OnClick(func() {}) },
			"Label.Destroy":  label.Destroy,
			"Label.BindText": func() { label.BindText(nil) },
		}
		return []func(){func() {
			text := printed(t, func() {
				for method, call := range calls {
					done := make(chan bool)
					go func() {
						defer close(done)
						// As soon as another goroutine runs on this thread, if one can.
						runtime.Gosched()
						call()
					}()
					// The goroutine of the application keeps its value changing.
					count.Set(count.Get() + 1)
					<-done
					_ = method
				}
			})
			lines = strings.Split(strings.TrimSpace(text), "\n")
			for method := range calls {
				contains(t, text, method+": this belongs to the goroutine")
			}
			equal(t, count.Get(), 1+len(calls))
			equal(t, double.Get(), 2+2*len(calls))
			expect(t, label, "text", `String("a")`)
		}}
	})
	equal(t, len(told), 0)
	for _, line := range lines {
		contains(t, line, "UI.Post", "behaviour_test.go:")
	}
}

// A column keeps its handler where the binding can reach it, which only the goroutine
// of the application may do.
func TestAColumnTakesNoClickHandlerOfAnotherGoroutine(t *testing.T) {
	var ran []string
	told := runSorted(t, func(s *sortedScene) []func() {
		hears := func(name string) func() {
			return func() { ran = append(ran, name) }
		}
		// One has a handler, the other is kept sorted as well.
		s.name.OnClick(hears("name"))
		s.size.OnClick(hears("size"))
		s.files.KeepSorted(s.size, bySize)
		return []func(){func() {
			text := printed(t, func() {
				done := make(chan bool)
				go func() {
					defer close(done)
					for range 100 {
						s.name.OnClick(hears("elsewhere"))
						s.size.OnClick(hears("elsewhere"))
					}
				}()
				// Meanwhile the application makes columns.
				for range 100 {
					s.ui.TableColumn().OnClick(func() {})
				}
				<-done
			})
			contains(t, text, "TableColumn.OnClick: this belongs to the goroutine")
		}, func() { s.click(0); s.click(1) }, func() {}}
	})
	equal(t, told, "")
	equal(t, strings.Join(ran, " "), "name size")
}

func TestPostRunsInOrder(t *testing.T) {
	var got []int
	told := run(t, func(ui nativane.UI) []func() {
		window(ui)
		return []func(){func() {
			done := make(chan bool)
			go func() {
				for i := range 100 {
					equal(t, ui.Post(func() { got = append(got, i) }), true)
				}
				close(done)
			}()
			<-done
			equal(t, len(got), 0)
		}, func() {}}
	})
	equal(t, len(told), 0)
	equal(t, len(got), 100)
	for i, n := range got {
		equal(t, n, i)
	}
}

// The library would refuse to run an application there, and then to release it.
func TestRunInACallback(t *testing.T) {
	refused := 0
	inner := func(t *testing.T) {
		err := nativane.NewApp("org.example.Inner").Run(func(nativane.UI) error {
			t.Error("this must not run")
			return nil
		})
		if err == nil || !strings.Contains(err.Error(), "in a callback") {
			t.Errorf("not refused: %v", err)
		}
		refused++
	}
	told := run(t, func(ui nativane.UI) []func() {
		nativane.Map(nativane.NewState(ui, 1), func(int) int { inner(t); return 0 })
		button := ui.Button().OnClick(func() { inner(t) })
		window(ui, button)
		return []func(){func() { inner(t) }, func() { click(t, button) }, func() {}}
	})
	equal(t, len(told), 0)
	equal(t, refused, 3)
}

func TestAfterTheEnd(t *testing.T) {
	var last nativane.UI
	var count *nativane.State[int]
	var double nativane.Signal[int]
	var label nativane.Label
	run(t, func(ui nativane.UI) []func() {
		last, count, label = ui, nativane.NewState(ui, 1), ui.Label()
		double = nativane.Map(count, func(n int) int { return 2 * n })
		window(ui, label)
		return []func(){func() { count.Set(4); double.Get() }}
	})
	text := printed(t, func() {
		equal(t, count.Get(), 4)
		equal(t, double.Get(), 8)
		count.Set(5)
		equal(t, count.Get(), 4)
		label.Text("a")
		equal(t, last.Post(func() { t.Error("this must not run") }), false)
		last.Quit()
		last.Button().Text("a")
		equal(t, nativane.Map(double, func(n int) int { return n + 1 }).Get(), 9)
	})
	equal(t, strings.Count(text, "\n"), 4)
	contains(t, text, "State.Set: ", "Label.Text: ", "UI.Button: ", "nativane.Map: ")
}

func TestSignalsOfTwoApplications(t *testing.T) {
	var err error
	var sum nativane.Signal[string]
	onMain(func() {
		err = nativane.NewApp("org.example.Outer").Run(func(outer nativane.UI) error {
			one := nativane.NewState(outer, 1)
			return nativane.NewApp("org.example.Inner").Run(func(inner nativane.UI) error {
				two := nativane.Map(nativane.NewState(inner, 1), func(n int) int { return n + 1 })
				sum = nativane.Combine(one, two, func(a, b int) string { return fmt.Sprint(a + b) })
				// Without further errors.
				inner.Label().BindText(sum)
				return nil
			})
		})
	})
	contains(t, fmt.Sprint(err), "nativane.Combine: ")
	equal(t, strings.Count(err.Error(), "_test.go"), 1)
	equal(t, sum.Get(), "3")
	text := printed(t, func() {
		equal(t, nativane.Map(sum, func(s string) int { return len(s) }).Get(), 1)
	})
	contains(t, text, "nativane.Map: the application has ended")
}

func TestWhatCountsAsAChange(t *testing.T) {
	type pair struct{ any any }
	run(t, func(ui nativane.UI) []func() {
		window(ui)
		return []func(){func() {
			equal(t, changes(ui, 1, 1, 2), 1)
			equal(t, changes(ui, []int{1}, []int{1}), 1)
			equal(t, changes(ui, map[int]int(nil), nil), 1)
			// The type can be compared, but not each value.
			equal(t, changes(ui, pair{1}, pair{1}, pair{[]int{1}}, pair{[]int{1}}), 2)
			equal(t, changes[any](ui, nil, nil, "a", "a", func() {}), 2)
			equal(t, changes[error](ui, nil, fs.ErrExist, fs.ErrExist), 1)
			equal(t, changes[*int](ui, nil, nil, new(int)), 1)
		}}
	})
}

// changes counts how often a signal is computed after its first time.
func changes[T any](ui nativane.UI, first T, others ...T) int {
	count := -1
	state := nativane.NewState(ui, first)
	derived := nativane.Map(state, func(T) int { count++; return count })
	for _, value := range others {
		state.Set(value)
		derived.Get()
	}
	return count
}

// eventually asks in turn after turn, as the garbage collector tells when it likes.
func eventually(t *testing.T, ui nativane.UI, what string, isTrue func() bool, then func()) {
	deadline := time.Now().Add(10 * time.Second)
	var ask func()
	ask = func() {
		runtime.GC()
		if isTrue() {
			then()
		} else if time.Now().After(deadline) {
			t.Errorf("not in time: %s", what)
			then()
		} else {
			ui.Post(ask)
		}
	}
	ui.Post(ask)
}

func TestUnusedSignalsAreReleased(t *testing.T) {
	onMain(func() {
		computed := 0
		err := nativane.NewApp("org.example.Test").OnError(func(*nativane.Error) {}).Run(func(ui nativane.UI) error {
			count := nativane.NewState(ui, 0)
			var unused uint64
			func() {
				state := nativane.NewState(ui, 0)
				unused = state.Handle()
				// Nobody has the result, which the library would compute each time.
				nativane.Map(count, func(int) uint64 { computed++; return state.Handle() })
			}()
			// The library keeps what a property needs.
			label := ui.Label().BindWidth(nativane.Map(count, func(n int) nativane.Length {
				return nativane.Length(n)
			}))
			window(ui, label)
			before := 0
			isQuiet := func() bool {
				count.Update(func(n int) int { return n + 1 })
				before, computed = computed, before
				return testsupport.IsReleased(unused)
			}
			eventually(t, ui, "the release of a signal", isQuiet, func() {
				computed = 0
				count.Set(-1)
				count.Set(77)
				ui.Post(func() {
					equal(t, computed, 0)
					expect(t, label, "width", "Length(Length(Some(77.0)))")
					ui.Quit()
				})
			})
			return nil
		})
		if err != nil {
			t.Error(err)
		}
	})
}

// A handler that has a signal, its own node and what it needs is no cycle through
// the library, which would never end.
func TestHandlersAreReleased(t *testing.T) {
	var released atomic.Int32
	watched := func() *[64]byte {
		object := new([64]byte)
		runtime.AddCleanup(object, func(int) { released.Add(1) }, 0)
		return object
	}
	// What the functions capture that the library has refused, and those that
	// still wait at the end.
	var mutex sync.Mutex
	var names []string
	isReleased := map[string]bool{}
	refused := func(name string) *[64]byte {
		object := new([64]byte)
		names = append(names, name)
		runtime.AddCleanup(object, func(name string) {
			mutex.Lock()
			defer mutex.Unlock()
			isReleased[name] = true
		}, name)
		return object
	}
	kept := func() (kept []string) {
		mutex.Lock()
		defer mutex.Unlock()
		for _, name := range names {
			if !isReleased[name] {
				kept = append(kept, name)
			}
		}
		return kept
	}
	onMain(func() {
		err := nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			kept, destroyed, replaced := watched(), watched(), watched()
			count := nativane.NewState(ui, 0)
			var double nativane.Signal[int]
			double = nativane.Map(count, func(n int) int { runtime.KeepAlive(kept); return 2 * n })
			button := ui.Button()
			button.OnClick(func() { runtime.KeepAlive(replaced) })
			button.OnClick(func() { runtime.KeepAlive(kept); count.Set(double.Get()); button.Text("a") })
			gone := ui.Button()
			gone.OnClick(func() { runtime.KeepAlive(destroyed); gone.Text("") })
			gone.Destroy()
			window(ui, button)
			// After the build, where a wrong call does not stop the application.
			ui.Post(func() {
				printed(t, func() {
					onDestroyed := refused("a handler on a destroyed node")
					gone.OnClick(func() { runtime.KeepAlive(onDestroyed) })
					onElsewhere := refused("a handler on another goroutine")
					mapElsewhere := refused("Map on another goroutine")
					done := make(chan bool)
					go func() {
						defer close(done)
						button.OnClick(func() { runtime.KeepAlive(onElsewhere) })
						nativane.Map(count, func(n int) int { runtime.KeepAlive(mapElsewhere); return n })
					}()
					<-done
					panics := refused("a Map that panics the first time")
					nativane.Map(count, func(int) int { runtime.KeepAlive(panics); panic("no value") })
				})
			})
			waiting := refused("a function that waits at the end")
			eventually(t, ui, "the release of two handlers", func() bool { return released.Load() == 2 }, func() {
				ui.Quit()
				ui.Post(func() { runtime.KeepAlive(waiting) })
			})
			return nil
		})
		if err != nil {
			t.Error(err)
		}
	})
	for deadline := time.Now().Add(10 * time.Second); released.Load() != 3 || len(kept()) > 0; runtime.GC() {
		if time.Now().After(deadline) {
			t.Fatalf("after the end %d of 3 handlers are released, and not what these captured: %q",
				released.Load(), kept())
		}
	}
}

// What OnError captures is not kept with the application, however it ends: the
// cleanup of each state holds the application.
func TestTheErrorHandlerIsReleased(t *testing.T) {
	var released atomic.Int32
	failed := errors.New("failed")
	ends := []func(nativane.UI) error{
		func(ui nativane.UI) error { ui.Window(); ui.Post(ui.Quit); return nil },
		func(nativane.UI) error { return failed },
		func(nativane.UI) error { panic("no way") },
	}
	const rounds = 5
	for range rounds {
		for _, build := range ends {
			onMain(func() {
				defer func() { _ = recover() }()
				var state *nativane.State[*[1 << 20]byte]
				app := nativane.NewApp("org.example.Test").OnError(func(*nativane.Error) { state.Get() })
				_ = app.Run(func(ui nativane.UI) error {
					value := new([1 << 20]byte)
					runtime.AddCleanup(value, func(int) { released.Add(1) }, 0)
					state = nativane.NewState(ui, value)
					return build(ui)
				})
			})
		}
	}
	expected := int32(rounds * len(ends))
	for deadline := time.Now().Add(10 * time.Second); released.Load() != expected; runtime.GC() {
		if time.Now().After(deadline) {
			t.Fatalf("%d of %d states are released", released.Load(), expected)
		}
	}
}

func TestTypesAreCheckedByTheCompiler(t *testing.T) {
	const source = "testdata/wrong/wrong.go"
	text, err := os.ReadFile(source)
	if err != nil {
		t.Fatal(err)
	}
	var expected []string
	for i, line := range strings.Split(string(text), "\n") {
		if strings.Contains(line, "// wrong") {
			expected = append(expected, fmt.Sprint(i+1))
		}
	}
	// -e has the compiler tell all errors, and not only the first ten.
	output, err := exec.Command("go", "build", "-gcflags=-e", "./testdata/wrong").CombinedOutput()
	if err == nil {
		t.Fatal("it compiles")
	}
	var found []string
	for _, line := range strings.Split(string(output), "\n") {
		if _, after, isError := strings.Cut(line, "wrong.go:"); isError {
			number, _, _ := strings.Cut(after, ":")
			if len(found) == 0 || found[len(found)-1] != number {
				found = append(found, number)
			}
		}
	}
	if !reflect.DeepEqual(found, expected) {
		t.Errorf("errors in the lines %v, not %v:\n%s", found, expected, output)
	}
}

// The library prints what the handler does wrong while the library tells it, so
// the binding does not print it a second time.
func TestAMistakeOfTheErrorHandlerIsPrintedOnce(t *testing.T) {
	output, status := runProgram(t, "mistake in OnError")
	equal(t, status, 0)
	equal(t, strings.Count(output, "takes numbers"), 1)
	contains(t, output, "nva_row_set_gap: ", "Row.Child: the child is nil")
	equal(t, strings.Count(output, "\n"), 2)
}

// Run leaves the goroutine as it was, on its thread or not. The stack of a
// goroutine says whether it is locked. Each case has a process of its own, as GTK
// takes one thread for all applications.
func TestRunGivesTheThreadBack(t *testing.T) {
	for _, end := range []string{"succeeds", "is refused", "cannot build", "panics"} {
		for _, before := range []string{"free", "locked"} {
			if isMainOnly && before == "free" {
				continue
			}
			output, status := runProgram(t, "run "+end+", "+before)
			if status != 0 || output != "" {
				t.Errorf("Run that %s on a %s goroutine: status %d\n%s", end, before, status, output)
			}
		}
	}
}

func isLocked() bool {
	stack := make([]byte, 100)
	header, _, _ := strings.Cut(string(stack[:runtime.Stack(stack, false)]), "\n")
	return strings.Contains(header, "locked to thread")
}

func init() {
	ends := map[string]func() error{
		"succeeds": func() error {
			return nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
				ui.Window()
				ui.Post(ui.Quit)
				return nil
			})
		},
		"is refused": func() error {
			if nativane.NewApp("x").Run(func(nativane.UI) error { return nil }) == nil {
				return errors.New("not refused")
			}
			return nil
		},
		"cannot build": func() error {
			failed := errors.New("failed")
			err := nativane.NewApp("org.example.Test").Run(func(nativane.UI) error { return failed })
			if !errors.Is(err, failed) {
				return fmt.Errorf("another error: %v", err)
			}
			return nil
		},
		"panics": func() (err error) {
			defer func() {
				if recover() == nil {
					err = errors.New("no panic")
				}
			}()
			return nativane.NewApp("org.example.Test").Run(func(nativane.UI) error { panic("no way") })
		},
	}
	for name, end := range ends {
		for _, isLockedBefore := range []bool{false, true} {
			before := "free"
			if isLockedBefore {
				before = "locked"
			}
			run := func() {
				if err := end(); err != nil {
					fmt.Println(err)
				}
				if isLocked() != isLockedBefore {
					fmt.Println("locked to its thread afterwards:", isLocked())
				}
			}
			programs["run "+name+", "+before] = func() {
				if isMainOnly {
					// It is locked since the start of the program.
					run()
					return
				}
				done := make(chan bool)
				go func() {
					defer close(done)
					if isLockedBefore {
						runtime.LockOSThread()
					}
					run()
				}()
				<-done
			}
		}
	}
}

// programs are run by a test in a process of their own, on the goroutine of main.
var programs = map[string]func(){
	"mistake in OnError": func() {
		var row nativane.Row
		app := nativane.NewApp("org.example.Test").OnError(func(*nativane.Error) {
			row.Gap(-1)
			row.Child(nil)
		})
		_ = app.Run(func(ui nativane.UI) error {
			row = ui.Row()
			window(ui, row)
			ui.Post(func() {
				defer ui.Quit()
				panic("a panic")
			})
			return nil
		})
	},
	"goexit": func() {
		_ = nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			ui.Window()
			ui.Post(runtime.Goexit)
			return nil
		})
	},
	"goexit elsewhere": func() {
		done := make(chan bool)
		go func() {
			defer close(done)
			// What is deferred still runs, and there is no application then.
			defer new(nativane.State[int]).Set(1)
			_ = nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
				ui.Window()
				ui.Post(runtime.Goexit)
				return nil
			})
			fmt.Println("this must not be reached")
		}()
		<-done
		fmt.Println("the program goes on")
	},
	"goexit while building": func() {
		done := make(chan bool)
		go func() {
			defer close(done)
			_ = nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
				ui.Row().Gap(-1)
				runtime.Goexit()
				return nil
			})
		}()
		<-done
	},
	"interrupt": func() {
		err := nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			ui.Window().OnClosed(func() { fmt.Println("closed") })
			interrupts := make(chan os.Signal, 1)
			signal.Notify(interrupts, os.Interrupt)
			go func() {
				<-interrupts
				ui.Quit()
			}()
			ui.Post(func() { pressCtrlC() })
			return nil
		})
		fmt.Println("returned", err)
	},
	"handler prints": func() {
		_ = nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			row := ui.Row()
			window(ui, row)
			runSteps(ui, []func(){func() { row.Gap(-1) }, func() { panic("a panic") }})
			return nil
		})
	},
}

func runProgram(t *testing.T, name string) (output string, status int) {
	t.Helper()
	command := exec.Command(os.Args[0])
	command.Env = append(os.Environ(), "NATIVANE_TEST_PROGRAM="+name)
	command.SysProcAttr = ofItsOwn
	timer := time.AfterFunc(20*time.Second, func() { _ = command.Process.Kill() })
	defer timer.Stop()
	text, _ := command.CombinedOutput()
	return string(text), command.ProcessState.ExitCode()
}

// Nothing can stop Goexit. Without its goroutine main the program would hang.
func TestGoexitInAHandler(t *testing.T) {
	output, status := runProgram(t, "goexit")
	equal(t, status, 2)
	contains(t, output, "UI.Post: runtime.Goexit was called", "behaviour_test.go:")
	if isMainOnly {
		return
	}
	// Of a test, for example, whose handler calls FailNow.
	output, status = runProgram(t, "goexit elsewhere")
	equal(t, status, 0)
	contains(t, output, "UI.Post: runtime.Goexit was called", "State.Set: ", "\nthe program goes on\n")
	equal(t, strings.Count(output, "\n"), 3)
}

func TestCtrlC(t *testing.T) {
	output, status := runProgram(t, "interrupt")
	equal(t, output, "closed\nreturned <nil>\n")
	equal(t, status, 0)
}

func TestWithoutAHandlerErrorsArePrinted(t *testing.T) {
	output, status := runProgram(t, "handler prints")
	equal(t, status, 0)
	equal(t, strings.Count(output, "\n"), 2)
	contains(t, output, "nativane: ", "Row.Gap: ", "UI.Post: panic: a panic (at ")
}
