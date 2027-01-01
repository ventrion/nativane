package nativane_test

import (
	"errors"
	"fmt"
	"math"
	"runtime"
	"slices"
	"strings"
	"testing"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/extensiontest"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// The handle of an extension: a type of its own, which is used like those of Nativane. The
// tests of the bindings for Rust and C++ are the model. Without a screen the library is a
// stand-in, and with GTK it shows a widget.

func TestAnExtensionHasWhatEveryNodeHas(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		menu := ui.Menu().Child(ui.MenuItem().Text("Reset"))
		number := extensiontest.NewStepper(ui).ID("number").Width(120).Grow(1).
			BindEnabled(nativane.NewState(ui, false))
		same := number.AccessibleLabel("Amount").ContextMenu(menu)
		equal(t, same.Focus().ScrollIntoView(), number)
		ui.Window().Child(ui.Column().Children(number))
		return []func(){func() {
			expect(t, number, "id", `String("number")`)
			expect(t, number, "kind_name", `String("Stepper")`)
			expect(t, number, "enabled", "Bool(false)")
			contains(t, testsupport.Parts(number.Handle()), "more")
		}}
	})
	equal(t, messages(told), "")
	equal(t, extensiontest.Count(), 0)
}

func TestSharedAndOwnMethodsOfAnExtensionChainInAnyOrder(t *testing.T) {
	var followed []float64
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui)
		copied := number
		// A shared one, an own one, a shared one, an own one.
		chained := number.Width(200).Amount(5).Grow(1).Unit("m").Focus().Wrap(true)
		equal(t, chained, number)
		equal(t, number.ID("number").Amount(6), copied)
		ui.Window().Child(chained)
		signal := nativane.NewState(ui, 2.0)
		equal(t, nativane.Follow(number.Width(100), signal, func(value float64) {
			followed = append(followed, value)
		}).Amount(7), number)
		return []func(){func() {
			equal(t, extensiontest.Amount(), 7)
			signal.Set(3)
			copied.Visible(true).Amount(8)
			equal(t, extensiontest.Amount(), 8)
		}, func() {
			// The handle after the end of the node: each of the two is refused.
			number.Destroy()
			number.Width(1).Amount(9).Grow(1).Reset().Amount(10)
			equal(t, extensiontest.Count(), 0)
		}}
	})
	equal(t, slices.Equal(followed, []float64{2, 3}), true)
	equal(t, len(told), 5)
}

func TestAPropertyOfAnExtensionTakesAValueOrFollowsASignal(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui).Amount(2)
		ui.Window().Child(number)
		equal(t, extensiontest.Amount(), 2)
		first, second := nativane.NewState(ui, 3.0), nativane.NewState(ui, 4.0)
		number.BindAmount(first)
		equal(t, extensiontest.Amount(), 2)
		return []func(){
			func() {
				equal(t, extensiontest.Amount(), 3)
				expect(t, number, "value", `String("3")`)
				number.BindAmount(nativane.Map(second, func(n float64) float64 { return n }))
				first.Set(30)
			},
			func() {
				equal(t, extensiontest.Amount(), 4)
				number.Amount(5.5)
				equal(t, extensiontest.Amount(), 5.5)
				second.Set(40)
			},
			func() {
				equal(t, extensiontest.Amount(), 5.5)
				equal(t, extensiontest.Given(), 4)
				expect(t, number, "value", `String("5.5")`)
				// One that is refused changes nothing.
				number.BindAmount(second).Amount(-1)
			},
			func() {
				equal(t, extensiontest.Amount(), 40)
				// A number for an agent is written as C writes it, in every language.
				number.Amount(0.0000001)
				expect(t, number, "value", `String("1e-07")`)
				number.Amount(math.Inf(1))
				expect(t, number, "value", `String("inf")`)
			},
		}
	})
	equal(t, messages(told), "Stepper.Amount: the amount cannot be -1\n")
}

func TestAHandlerOfAnExtensionRunsInTheNextTurnAndReplacesTheOneBefore(t *testing.T) {
	var log []string
	expectLog := func(expected ...string) {
		t.Helper()
		if !slices.Equal(log, expected) {
			t.Errorf("found %v, not %v", log, expected)
		}
	}
	isFreed := make(chan struct{})
	told := run(t, func(ui nativane.UI) []func() {
		extensiontest.Begin(7, false)
		number := extensiontest.NewStepper(ui)
		number.OnChange(func(float64) { t.Error("it was replaced") })
		number.OnChange(func(now float64) { log = append(log, fmt.Sprint("first ", now)) })
		ui.Window().Child(number)
		return []func(){
			func() {
				extensiontest.Idle()
				extensiontest.Step(1)
			},
			func() {
				expectLog("first 7", "first 8")
				expect(t, number, "value", `String("8")`)
				held := new([1 << 10]byte)
				runtime.AddCleanup(held, func(done chan struct{}) { close(done) }, isFreed)
				number.OnChange(func(float64) {
					number.OnChange(func(now float64) { log = append(log, fmt.Sprint("next ", now)) })
					log = append(log, fmt.Sprint("held ", len(held)))
				})
				extensiontest.Step(1)
				extensiontest.Step(1)
				equal(t, len(log), 2)
			},
			func() {
				expectLog("first 7", "first 8", "held 1024", "next 10")
				runtime.GC()
				if !shownByNow(isClosed(isFreed)) {
					return
				}
				if !isClosed(isFreed) {
					t.Error("the handler that was replaced is still held")
				}
				number.OnChange(func(float64) { panic("no") })
				extensiontest.Step(1)
			},
			func() {},
		}
	})
	equal(t, messages(told), "Stepper.OnChange: panic: no\n")
}

func isClosed(channel chan struct{}) bool {
	select {
	case <-channel:
		return true
	default:
		return false
	}
}

func TestWhatTheUserDoesWithAnExtensionIsNotOverwritten(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		state := nativane.NewState(ui, 1.0)
		number := extensiontest.NewStepper(ui).BindAmount(state)
		ui.Window().Child(number)
		given := 0
		steps := func(by float64) {
			given = extensiontest.Given()
			extensiontest.Step(by)
			extensiontest.Step(by)
		}
		return []func(){
			// The handler sets the state: the widget has it all already.
			func() {
				number.OnChange(state.Set)
				steps(1)
			},
			func() {
				equal(t, state.Get(), 3)
				equal(t, extensiontest.Amount(), 3)
				equal(t, extensiontest.Given(), given)
				// It changes the value, here to what the state has already.
				number.OnChange(func(now float64) { state.Set(min(now, 3)) })
				steps(1)
			},
			func() {
				equal(t, state.Get(), 3)
				equal(t, extensiontest.Amount(), 3)
				equal(t, extensiontest.Given(), given+1)
				expect(t, number, "value", `String("3")`)
				// It does nothing: an edit that nobody takes over is undone.
				number.OnChange(func(float64) {})
				steps(1)
			},
			func() {
				equal(t, extensiontest.Amount(), 3)
				equal(t, extensiontest.Given(), given+1)
				state.Set(4)
			},
			// But not without a signal, and the last of two values counts.
			func() {
				equal(t, extensiontest.Amount(), 4)
				number.Amount(1).OnChange(func(now float64) { number.Amount(now * 10) })
				steps(1)
			},
			func() {
				equal(t, extensiontest.Amount(), 30)
				equal(t, extensiontest.Given(), given+1)
				number.OnChange(func(float64) {}).Reset()
				equal(t, extensiontest.Amount(), 0)
			},
			func() {
				expect(t, number, "value", `String("0")`)
				// One that is given after a call waits for the event of that.
				number.Reset().Amount(4)
				extensiontest.Step(1)
				number.Amount(6)
			},
			func() {
				equal(t, extensiontest.Amount(), 6)
				expect(t, number, "value", `String("6")`)
				extensiontest.Step(1)
			},
			func() { equal(t, extensiontest.Amount(), 7) },
		}
	})
	equal(t, messages(told), "")
}

func TestPropertiesEventsAndCallsOfAnExtensionHaveEveryTypeOfValue(t *testing.T) {
	var log []string
	told := run(t, func(ui nativane.UI) []func() {
		wraps, unit := nativane.NewState(ui, true), nativane.NewState(ui, "m")
		look := nativane.NewState(ui, extensiontest.ToneStrong)
		number := extensiontest.NewStepper(ui).BindWraps(wraps).BindUnit(unit).BindTone(look)
		number.OnWrapsChange(func(now bool) {
			log = append(log, fmt.Sprint(now))
			wraps.Set(now)
		}).OnUnitChange(func(now string) {
			log = append(log, now)
			unit.Set(now)
		}).OnToneChange(func(now extensiontest.Tone) {
			log = append(log, now.String())
			look.Set(now)
		})
		ui.Window().Child(number)
		libraryHas := func(wraps bool, unit string, tone extensiontest.Tone) {
			t.Helper()
			isWrapping, found, foundTone := extensiontest.Has()
			equal(t, isWrapping, wraps)
			equal(t, found, unit)
			equal(t, foundTone, tone)
		}
		return []func(){
			func() {
				libraryHas(true, "m", extensiontest.ToneStrong)
				number.Wrap(false).Rename("km").Paint(extensiontest.TonePlain)
				libraryHas(false, "km", extensiontest.TonePlain)
				equal(t, len(log), 0)
			},
			func() {
				if !slices.Equal(log, []string{"false", "km", "plain"}) {
					t.Errorf("heard %v", log)
				}
				equal(t, wraps.Get(), false)
				equal(t, unit.Get(), "km")
				equal(t, look.Get(), extensiontest.TonePlain)
				equal(t, extensiontest.Given(), 3)
				number.Wraps(true).Unit("s").Tone(extensiontest.ToneStrong)
				libraryHas(true, "s", extensiontest.ToneStrong)
			},
			func() {
				number.Unit("a unit that is too long").Tone(extensiontest.Tone(7))
				libraryHas(true, "s", extensiontest.ToneStrong)
			},
		}
	})
	equal(t, messages(told), "Stepper.Unit: the unit \"a unit that is too long\" is too long\n"+
		"Stepper.Tone: there is no such tone\n")
}

func TestAValueOfAnExtensionThatWaitedAndIsRefusedChangesNothing(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		state := nativane.NewState(ui, 1.0)
		number := extensiontest.NewStepper(ui).BindAmount(state).OnChange(state.Set)
		ui.Window().Child(number)
		return []func(){
			func() {
				extensiontest.Step(1)
				number.Amount(-1)
			},
			func() {
				equal(t, extensiontest.Amount(), 2)
				// The signal is still followed.
				state.Set(8)
			},
			func() { equal(t, extensiontest.Amount(), 8) },
		}
	})
	equal(t, messages(told), "Stepper.Amount: the amount cannot be -1\n")
}

func TestAnAgentReadsWhatAnExtensionKeepsAndNotWhatItWasGiven(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		state := nativane.NewState(ui, 1.0)
		number := extensiontest.NewStepper(ui).BindAmount(state)
		ui.Window().Child(number)
		shows := func(amount int) {
			t.Helper()
			equal(t, extensiontest.Amount(), float64(amount))
			expect(t, number, "value", fmt.Sprintf("String(\"%d\")", amount))
		}
		return []func(){
			// The signal says 1, and the widget has gone from there to 8.
			func() { extensiontest.Lead(8) },
			func() {
				equal(t, extensiontest.Calls(), 2)
				shows(8)
				state.Set(2)
			},
			func() {
				shows(2)
				// What it was led to is no longer what it has.
				state.Set(8)
			},
			func() {
				shows(8)
				extensiontest.Lead(9)
			},
			func() {
				// A value takes the place of the signal also then.
				number.Amount(8)
				shows(9)
				state.Set(3)
			},
			func() {
				shows(9)
				extensiontest.Lead(10)
				number.Amount(9)
			},
			func() {
				shows(10)
				number.Amount(4)
				shows(4)
				extensiontest.Lead(5)
			},
			func() {
				shows(5)
				// A status that there is not is as 0.
				defer extensiontest.KeepWith(2)()
				number.Amount(4)
				expect(t, number, "value", `String("4")`)
			},
		}
	})
	equal(t, messages(told), "")
}

func TestAHandlerThatTakesOverWhatAnExtensionKeepsGivesNothingBack(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		state := nativane.NewState(ui, 1.0)
		number := extensiontest.NewStepper(ui).BindAmount(state).OnChange(state.Set)
		ui.Window().Child(number)
		return []func(){
			func() { extensiontest.Lead(8) },
			func() {
				equal(t, state.Get(), 8)
				equal(t, extensiontest.Calls(), 1)
				expect(t, number, "value", `String("8")`)
				state.Set(1)
			},
			func() {
				// It is known to have it still, also after a value that is refused.
				equal(t, extensiontest.Calls(), 2)
				expect(t, number, "value", `String("8")`)
				number.Amount(-1)
				expect(t, number, "value", `String("8")`)
				state.Set(8)
			},
			func() {
				equal(t, extensiontest.Calls(), 3)
				equal(t, extensiontest.Amount(), 8)
				expect(t, number, "value", `String("8")`)
			},
		}
	})
	equal(t, messages(told), "Stepper.Amount: the amount cannot be -1\n")
}

func TestTheLibraryOfAnExtensionLearnsThatAnEventWasHandled(t *testing.T) {
	var log []string
	told := run(t, func(ui nativane.UI) []func() {
		// The handler rounds the number, which comes to the widget by three states.
		first, second := nativane.NewState(ui, 0.0), nativane.NewState(ui, 0.0)
		third := nativane.NewState(ui, 0.0)
		number := extensiontest.NewStepper(ui).BindAmount(third).OnChange(func(now float64) {
			log = append(log, "handler "+extensiontest.Heard())
			first.Set(math.Round(now))
		})
		nativane.Follow(number, first, second.Set)
		nativane.Follow(number, second, third.Set)
		ui.Window().Child(number)
		return []func(){
			func() { extensiontest.Step(3.4) },
			func() {},
			func() {
				equal(t, strings.Join(log, ","), "handler ")
				equal(t, extensiontest.Heard(), "change 3;")
				expect(t, number, "value", `String("3")`)
				// What the handler itself has posted comes before it too.
				number.OnChange(func(float64) {
					ui.Post(func() { log = append(log, "posted "+extensiontest.Heard()) })
				})
				extensiontest.Step(1)
			},
			func() {},
			func() {
				equal(t, log[1], "posted change 3;")
				equal(t, extensiontest.Heard(), "change 3;change 3;")
			},
		}
	})
	equal(t, messages(told), "")
}

func TestTheLibraryOfAnExtensionLearnsOfEachEventOnce(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui)
		ui.Window().Child(number)
		before := "change 99;change 99;limit 99;change 99;"
		return []func(){
			func() {
				extensiontest.Step(60)
				extensiontest.Step(40)
				extensiontest.Step(-1)
			},
			func() {},
			func() {
				// Also without a handler.
				equal(t, extensiontest.Heard(), before)
				// One that replaces itself takes none away, nor does one that fails.
				number.OnChange(func(float64) {
					number.OnChange(func(float64) { panic("no") })
				})
				extensiontest.Step(1)
				extensiontest.Step(-2)
				number.Amount(5).Rename("kg").Wrap(true)
			},
			func() {},
			func() { equal(t, extensiontest.Heard(), before+"change 5;limit 5;change 5;") },
		}
	})
	equal(t, len(told), 1)
}

func TestMuchThatIsPostedDoesNotBringItBeforeTheHandler(t *testing.T) {
	var log []string
	told := run(t, func(ui nativane.UI) []func() {
		note := func(name string) { log = append(log, name+extensiontest.Heard()) }
		work := func(name string) func() {
			return func() {
				// Each takes more than all of a turn has.
				for begun := time.Now(); time.Since(begun) < 9*time.Millisecond; {
				}
				note(name)
			}
		}
		ui.Window().Child(extensiontest.NewStepper(ui).OnChange(func(float64) { note("handler") }))
		return []func(){
			func() {
				ui.Post(work("before"))
				ui.Post(work("before"))
				extensiontest.Step(1)
				ui.Post(work("after"))
				ui.Post(work("after"))
			},
			func() {},
			func() { note("") },
		}
	})
	equal(t, strings.Join(log, ","), "before,before,handler,after,after,change 1;")
	equal(t, messages(told), "")
}

func TestTheLibraryOfAnExtensionDoesNotLearnOfItOnceTheNodeHasEnded(t *testing.T) {
	// The handler ends the node, or what it has posted does, or it ends the application.
	for way := range 3 {
		told := run(t, func(ui nativane.UI) []func() {
			number := extensiontest.NewStepper(ui)
			number.OnChange(func(float64) {
				switch way {
				case 0:
					number.Destroy()
				case 1:
					ui.Post(number.Destroy)
				default:
					ui.Quit()
				}
			})
			ui.Window().Child(ui.Column().Child(number))
			return []func(){
				func() { extensiontest.Step(1) },
				func() {},
				func() { equal(t, extensiontest.Count(), 0) },
			}
		})
		equal(t, extensiontest.Heard(), "")
		equal(t, messages(told), "")
	}
}

func TestTheLibraryOfAnExtensionMayBeCalledWhenItLearnsOfAnEvent(t *testing.T) {
	line := 0
	told := run(t, func(ui nativane.UI) []func() {
		_, _, line, _ = runtime.Caller(0)
		number := extensiontest.NewStepper(ui)
		ui.Window().Child(number)
		return []func(){
			func() {
				// It tells of another event within it.
				extensiontest.WhenHeard(2, false)
				extensiontest.Step(1)
			},
			func() {},
			func() {},
			func() {},
			func() {
				equal(t, extensiontest.Heard(), "change 1;change 3;")
				extensiontest.WhenHeard(0, true)
				extensiontest.Step(1)
			},
			func() {},
			func() {},
		}
	})
	equal(t, messages(told), "Stepper.ChangeHeard: it has ended\n")
	equal(t, told[0].Line, line+1)
}

func TestAValueOfAnEnumThatTheBindingDoesNotKnowRunsNoHandler(t *testing.T) {
	var log []string
	handled, made := 0, 0
	told := run(t, func(ui nativane.UI) []func() {
		line := func() int {
			_, _, line, _ := runtime.Caller(1)
			return line
		}
		look := nativane.NewState(ui, extensiontest.TonePlain)
		number := extensiontest.NewStepper(ui).BindTone(look)
		handled = line() + 1
		number.OnToneChange(func(now extensiontest.Tone) { log = append(log, now.String()) })
		ui.Window().Child(number)
		return []func(){
			func() {
				extensiontest.TellTone(7)
				extensiontest.TellTone(2)
			},
			func() {
				equal(t, fmt.Sprint(log), "[strong]")
				// The signal is compared as after every event.
				extensiontest.TellTone(7)
			},
			func() {
				_, _, tone := extensiontest.Has()
				equal(t, tone, extensiontest.TonePlain)
				number.Destroy()
				// Without a handler, the line that has made the node.
				made = line() + 1
				other := extensiontest.NewStepper(ui)
				ui.Window().Child(other)
				extensiontest.TellTone(8)
			},
			func() {},
		}
	})
	equal(t, len(told), 3)
	for i, expected := range []string{"7", "7", "8"} {
		if i < len(told) {
			equal(t, fmt.Sprint(told[i].Type, ".", told[i].Method), "Stepper.OnToneChange")
			equal(t, told[i].Message,
				"the library tells the value "+expected+", which this binding does not know")
		}
	}
	if len(told) == 3 {
		equal(t, told[0].Line, handled)
		equal(t, told[2].Line, made)
	}
}

func TestADrawingGoesToTheLibraryWithAllThatIsInIt(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui)
		ui.Window().Child(number)
		var drawing extensiontest.StepperDrawing
		drawing.Dot([2]float64{1.5, -2}, 3, [2]float64{0xff0000ff, -2}).
			Panel([4]float64{1, 2, 3, 4}, true, extensiontest.ToneStrong).
			Sign("n\u00e9", [][2]float64{{5, 6}}, "\u20ac b", [][2]float64{{7, 8}, {9, 10}}, 0.5).
			Clear()
		has := func() {
			t.Helper()
			numbers, text := extensiontest.Shown()
			equal(t, fmt.Sprint(numbers), fmt.Sprint([]float64{
				2, 1.5, -2, 3, 0xff0000ff, -2, 3, 1, 2, 3, 4, 1, 2,
				40, 3, 1, 5, 6, 5, 2, 7, 8, 9, 10, 0.5, 1,
			}))
			equal(t, text, "n\u00e9\u20ac b")
		}
		return []func(){func() {
			equal(t, number.Draw(&drawing), number)
			has()
			equal(t, number.Count(), 4)
			at, isLast := number.Find("\u20ac")
			equal(t, at, 3)
			equal(t, isLast, false)
			at, isLast = number.Find(" b")
			equal(t, at, 6)
			equal(t, isLast, true)
			// What is refused leaves the drawing as it was, and a result that is none is zero.
			for range 100 {
				drawing.Clear()
			}
			number.Draw(&drawing)
			at, isLast = number.Find("")
			equal(t, at, 0)
			equal(t, isLast, false)
			has()
			number.Draw(nil)
			equal(t, number.Count(), 0)
		}}
	})
	equal(t, messages(told), "Stepper.Draw: the drawing is too large\nStepper.Find: nothing is everywhere\n")
}

func TestAnEventMayHaveNoValueAndACallSeveral(t *testing.T) {
	var log []string
	told := run(t, func(ui nativane.UI) []func() {
		state := nativane.NewState(ui, 96.0)
		number := extensiontest.NewStepper(ui).BindAmount(state)
		number.OnChange(func(now float64) {
			log = append(log, fmt.Sprint(now))
			state.Set(now)
		}).OnLimit(func() { log = append(log, "limit") })
		ui.Window().Child(number)
		return []func(){
			func() {
				number.Step(2, 3)
				equal(t, extensiontest.Amount(), 102)
			},
			func() { equal(t, fmt.Sprint(log), "[98 100 limit 102]") },
		}
	})
	equal(t, len(told), 0)
}

func TestALibraryThatDoesNotServeIsAnErrorOfNew(t *testing.T) {
	restore := extensiontest.Need(2)
	defer restore()
	told := run(t, func(ui nativane.UI) []func() {
		ui.Window().Child(ui.Label())
		return []func(){func() {
			extensiontest.NewStepper(ui).Width(1).Amount(2).Destroy()
			equal(t, extensiontest.Count(), 0)
		}}
	})
	equal(t, messages(told), "Stepper.New: the library has the version 0.1, and this needs 0.2\n")
}

func TestWithoutAScreenTheInstanceIsMadeAndItsWidgetIsNotShown(t *testing.T) {
	defer nativane.ShowWith(extensiontest.NoScreen)()
	extensiontest.ShowSomething(true)
	defer extensiontest.ShowSomething(false)
	told := run(t, func(ui nativane.UI) []func() {
		ui.Window().Child(extensiontest.NewStepper(ui).Amount(2))
		return []func(){func() {
			equal(t, extensiontest.Count(), 1)
			equal(t, extensiontest.Amount(), 2)
		}}
	})
	equal(t, messages(told), "")
}

func TestAWidgetThatCannotBeShownIsAnError(t *testing.T) {
	defer nativane.ShowWith(nil)()
	extensiontest.ShowSomething(true)
	defer extensiontest.ShowSomething(false)
	told := run(t, func(ui nativane.UI) []func() {
		ui.Window().Child(ui.Label())
		return []func(){func() {
			extensiontest.NewStepper(ui)
			equal(t, extensiontest.Count(), 0)
		}}
	})
	if !strings.Contains(messages(told), "has no function that shows the widget") {
		t.Errorf("told %q", messages(told))
	}
}

func TestAnInstanceOfAnExtensionIsFreedWhenItsNodeEnds(t *testing.T) {
	calls := 0
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui).BindAmount(nativane.NewState(ui, 1.0))
		window := ui.Window().Child(ui.Label())
		ui.Window().Child(number)
		number.OnChange(func(float64) {
			calls++
			number.Destroy()
		})
		return []func(){
			func() {
				extensiontest.Step(1)
				extensiontest.Step(1)
				equal(t, extensiontest.Count(), 1)
			},
			func() {
				equal(t, calls, 1)
				equal(t, extensiontest.Count(), 0)
				number.Amount(2).OnChange(func(float64) {}).Reset().Width(1)
				window.Child(ui.Column())
				ui.Window().Child(extensiontest.NewStepper(ui)).Close()
				equal(t, extensiontest.Count(), 1)
			},
			func() {
				equal(t, extensiontest.Count(), 0)
				// The end of the application ends this one.
				extensiontest.NewStepper(ui).BindAmount(nativane.NewState(ui, 1.0))
			},
		}
	})
	equal(t, extensiontest.Count(), 0)
	equal(t, len(told), 5)
	for _, err := range told[:min(len(told), 4)] {
		equal(t, err.Type, "Stepper")
	}
}

func TestAnErrorOfAnExtensionNamesTheLineOfTheApplication(t *testing.T) {
	line := func() int {
		_, _, line, _ := runtime.Caller(1)
		return line
	}
	_, file, _, _ := runtime.Caller(0)
	found := func(errs []*nativane.Error) (all []string) {
		for _, err := range errs {
			equal(t, err.File, file)
			all = append(all, fmt.Sprint(err.Line, " ", err.Type, ".", err.Method))
		}
		return all
	}
	here := 0
	var building []*nativane.Error
	onMain(func() {
		err := nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			here = line() + 1
			extensiontest.NewStepper(ui).Amount(-1)
			extensiontest.Begin(-1, true)
			extensiontest.NewStepper(ui).Amount(-2).OnChange(func(float64) {}).Reset().Width(-3)
			extensiontest.NewStepper(ui).Width(-4)
			return nil
		})
		var refused *nativane.BuildError
		if !errors.As(err, &refused) {
			t.Fatal(err)
		}
		building = refused.Errors
	})
	expected := []string{
		fmt.Sprint(here, " Stepper.Amount"),
		fmt.Sprint(here+2, " Stepper.New"),
		fmt.Sprint(here+3, " Stepper.Width"),
	}
	if all := found(building); !slices.Equal(all, expected) {
		t.Errorf("found %v, not %v", all, expected)
	}
	equal(t, building[1].Message, "the engine is missing")

	// In a later value of a signal, that of the call which was given the signal.
	told := run(t, func(ui nativane.UI) []func() {
		amount := nativane.NewState(ui, 1.0)
		here = line() + 1
		ui.Window().Child(extensiontest.NewStepper(ui).BindAmount(amount))
		return []func(){func() { amount.Set(-7) }, func() {}}
	})
	if all, one := found(told), fmt.Sprint(here, " Stepper.BindAmount"); !slices.Equal(all, []string{one}) {
		t.Errorf("found %v, not %v", all, one)
	}
	equal(t, extensiontest.Count(), 0)
}

func TestAnAgentEntersAValueOfAnExtensionAndClicksAPart(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		amount := nativane.NewState(ui, 3.0)
		number := extensiontest.NewStepper(ui).BindAmount(amount).OnChange(amount.Set)
		ui.Window().Child(number)
		return []func(){
			func() { perform(t, number, "type 12") },
			func() {
				// The event comes after the turn in which the agent acts.
				if !shownByNow(amount.Get() == 12) {
					return
				}
				equal(t, amount.Get(), 12)
				perform(t, number, "part more")
			},
			func() {
				if !shownByNow(amount.Get() == 13) {
					return
				}
				equal(t, amount.Get(), 13)
				perform(t, number, "type many")
			},
			func() { equal(t, amount.Get(), 13) },
		}
	})
	equal(t, messages(told), "Stepper.Enter: \"many\" is no number\n")
}

func TestAnotherGoroutineIsRefusedBeforeAnExtensionIsTouched(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui).Amount(2)
		ui.Window().Child(number)
		signal := nativane.NewState(ui, 5.0)
		return []func(){func() {
			text := printed(t, func() {
				done := make(chan struct{})
				go func() {
					defer close(done)
					number.Amount(3).BindAmount(signal).Reset().OnChange(func(float64) {
						t.Error("this must not run")
					})
					nativane.Follow(number, signal, func(float64) { t.Error("nor this") })
				}()
				<-done
			})
			for _, method := range []string{"Stepper.Amount", "Stepper.BindAmount", "Stepper.Reset",
				"Stepper.OnChange", "nativane.Follow"} {
				contains(t, text, method+": this belongs to the goroutine")
			}
			equal(t, extensiontest.Amount(), 2)
			extensiontest.Step(1)
		}, func() {
			equal(t, extensiontest.Amount(), 3)
		}}
	})
	equal(t, messages(told), "")
}

func TestAnInternalEventRunsAtOnceAndOnlyComputes(t *testing.T) {
	var at, calls, seen int
	var count *nativane.State[int]
	var inTurn []int
	told := run(t, func(ui nativane.UI) []func() {
		count = nativane.NewState(ui, 0)
		number := extensiontest.NewStepper(ui)
		ui.Window().Child(number)
		at = line() + 1
		number.OnAsk(func() {
			calls++
			// Never within itself.
			extensiontest.Ask()
			if calls == 1 {
				count.Set(1)
			} else {
				panic("no")
			}
		})
		return []func(){func() {
			extensiontest.Ask()
			// At once, and told in a turn that comes.
			inTurn = []int{calls, count.Get()}
		}, func() {
			extensiontest.Ask()
			seen = calls
		}, func() {}}
	})
	equal(t, slices.Equal(inTurn, []int{1, 0}), true)
	equal(t, seen, 2)
	equal(t, len(told), 2)
	equal(t, told[0].Method, "Set")
	equal(t, told[0].Message,
		"nothing can be changed while a signal, a text of a row or an order is computed")
	equal(t, told[1].Type+"."+told[1].Method, "Stepper.test_on_ask")
	contains(t, told[1].Message, "panic: no")
	equal(t, told[1].Line, at)
}

func TestAnInternalEventWithAValueGivesItAtOnce(t *testing.T) {
	var at int
	var heard, inStep []float64
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui)
		ui.Window().Child(number)
		at = line() + 1
		number.OnLevel(func(amount float64) {
			heard = append(heard, amount)
			if amount > 3 {
				panic("no")
			}
		})
		return []func(){func() {
			extensiontest.Level(3)
			inStep = slices.Clone(heard)
		}, func() { extensiontest.Level(5) }, func() {}}
	})
	equal(t, slices.Equal(inStep, []float64{3}), true)
	equal(t, slices.Equal(heard, []float64{3, 5}), true)
	equal(t, len(told), 1)
	if len(told) > 0 {
		equal(t, told[0].Type+"."+told[0].Method, "Stepper.test_on_level")
		contains(t, told[0].Message, "panic: no")
		equal(t, told[0].Line, at)
	}
}

func TestAnEventThatWaitsDoesNotRunAfterAnInternalEventHasEndedItsNode(t *testing.T) {
	var changed int
	told := run(t, func(ui nativane.UI) []func() {
		number := extensiontest.NewStepper(ui)
		ui.Window().Child(number)
		number.OnAsk(number.Destroy)
		number.OnChange(func(float64) { changed++ })
		return []func(){func() {
			// It waits for its turn when the code of the package ends the node.
			extensiontest.Step(1)
			extensiontest.Ask()
		}, func() {}}
	})
	equal(t, messages(told), "")
	equal(t, changed, 0)
}

func TestAnInstanceIsNeverFreedWithinAnInternalEvent(t *testing.T) {
	var states []int
	look := func() { states = append(states, extensiontest.Count(), extensiontest.FreedWithin()) }
	told := run(t, func(ui nativane.UI) []func() {
		column := ui.Column()
		ui.Window().Child(column)
		var steps []func()
		for _, isOfTheExtension := range []bool{false, true} {
			var number extensiontest.Stepper
			steps = append(steps, func() {
				number = extensiontest.NewStepper(ui)
				column.Child(number)
				number.OnAsk(number.Destroy)
			}, func() {
				if isOfTheExtension {
					extensiontest.AskOf(number)
				} else {
					extensiontest.Ask()
				}
				// Kept until the library is through with it.
				look()
			}, look)
		}
		return append(steps, func() {
			number := extensiontest.NewStepper(ui)
			column.Child(number)
			number.OnAsk(number.Destroy)
			// The application ends before the turn that would free it.
			extensiontest.Ask()
			ui.Quit()
		})
	})
	equal(t, messages(told), "")
	equal(t, fmt.Sprint(states), "[1 -1 0 0 1 -1 0 0]")
	equal(t, extensiontest.Count(), 0)
	equal(t, extensiontest.FreedWithin(), 0)
}
