package nativane_test

import (
	"fmt"
	"runtime"
	"slices"
	"strings"
	"sync/atomic"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// The contract of Follow is in section 10 of the architecture document.

func TestFollow(t *testing.T) {
	var seen []string
	told := run(t, func(ui nativane.UI) []func() {
		show := func(name string) func(int) {
			return func(value int) { seen = append(seen, fmt.Sprint(name, value)) }
		}
		expect := func(expected ...string) {
			t.Helper()
			if !slices.Equal(seen, expected) {
				t.Errorf("\nfound:    %v\nexpected: %v", seen, expected)
			}
			seen = nil
		}
		level, limit := nativane.NewState(ui, 1), nativane.NewState(ui, 10)
		host, column := ui.NativeHost(), ui.Column()
		ui.Window().Child(column.Child(host))
		equal(t, nativane.Follow(host, level, show("a")), host)
		// The library keeps the signal that nobody else has. Reading is not following.
		hundreds := nativane.Map(level, func(value int) int { return value / 100 })
		nativane.Follow(host, hundreds, func(value int) { show("b")(value + limit.Get()) })
		level.Set(2)
		expect()
		return []func(){
			func() {
				expect("a2", "b10")
				level.Set(3)
				level.Set(4)
				expect()
			},
			func() {
				expect("a4")
				limit.Set(20)
			},
			func() {
				expect()
				host.Visible(false).Detach()
				level.Set(100)
			},
			func() {
				expect("a100", "b21")
				column.Child(host)
				// It may change what it follows, and what it makes runs as well.
				hasRun := false
				nativane.Follow(host, limit, func(value int) {
					limit.Set(min(value+1, 22))
					if !hasRun {
						hasRun = true
						nativane.Follow(host, level, show("c"))
					}
				})
			},
			func() {
				equal(t, limit.Get(), 22)
				expect("c100")
				level.Set(5)
				host.Destroy()
			},
			func() {
				expect()
				last := ui.NativeHost()
				nativane.Follow(last, level, func(value int) {
					show("d")(value)
					last.Destroy()
					level.Set(6)
				})
			},
			func() { level.Set(7) },
			func() { expect("d5") },
		}
	})
	equal(t, messages(told), "")
}

func TestFollowRefuses(t *testing.T) {
	never := func(int) { t.Error("it runs") }
	seen := 0
	var inner []*nativane.Error
	onMain(func() {
		// It has no window, and is there for its state only.
		_ = nativane.NewApp("org.example.Outer").Run(func(outer nativane.UI) error {
			other := nativane.NewState(outer, 1)
			app := nativane.NewApp("org.example.Inner")
			app.OnError(func(err *nativane.Error) { inner = append(inner, err) })
			return app.Run(func(ui nativane.UI) error {
				host, gone := ui.NativeHost(), ui.NativeHost()
				window(ui, host)
				gone.Destroy()
				level := nativane.NewState(ui, 2)
				runSteps(ui, []func(){
					func() {
						nativane.Follow(host, other, never)
						nativane.Follow(gone, level, never)
						nativane.Follow[int](host, nil, never)
						nativane.Follow(host, level, nil)
						done := make(chan bool)
						go func() {
							defer close(done)
							nativane.Follow(host, level, never)
						}()
						<-done
						// Never changes, but has a value. That error is one of the other application.
						sum := nativane.Combine(other, level, func(a, b int) int { return a + b })
						nativane.Follow(host, sum, func(value int) { seen += value })
						// Has none.
						none := nativane.Map(level, func(int) int { panic("no value") })
						nativane.Follow(host, none, never)
					},
					func() { level.Set(3) },
					func() {},
				})
				return nil
			})
		})
	})
	equal(t, seen, 3)
	text := messages(inner)
	contains(t, text, "nativane.Follow: the node was destroyed", "nativane.Follow: the signal is nil",
		"nativane.Follow: the function is nil", "nativane.Map: panic: no value")
	// That on another goroutine is printed.
	equal(t, len(inner), 5)
	equal(t, inner[0].Method, "Follow")
	printed := printed(t, func() { nativane.Follow(nativane.NativeHost{}, nil, never) })
	contains(t, printed, "NativeHost.Follow: there is no node: make one with UI.NativeHost")
}

// Also what goes wrong in the first turn is no error of the start.
func TestWhatPanicsInFollowIsTold(t *testing.T) {
	var place int
	var seen []int
	told := run(t, func(ui nativane.UI) []func() {
		level, row := nativane.NewState(ui, 0), ui.Row()
		place = line() + 1
		host := nativane.Follow(ui.NativeHost(), level, func(value int) {
			seen = append(seen, value)
			row.Gap(-1)
			if value < 2 {
				panic(value)
			}
		})
		window(ui, row.Child(host))
		return []func(){func() { level.Set(1) }, func() { level.Set(2) }, func() {}}
	})
	equal(t, fmt.Sprint(seen), "[0 1 2]")
	const wrong = "Row.Gap: property \"gap\" takes numbers >= 0, not -1\n"
	equal(t, messages(told), wrong+"nativane.Follow: panic: 0\n"+wrong+"nativane.Follow: panic: 1\n"+wrong)
	if len(told) == 5 {
		equal(t, told[1].Line, place)
	}
}

// The function holds the host, the signal and itself through them, which is no cycle
// once the node is gone.
func TestWhatFollowsIsReleased(t *testing.T) {
	var released atomic.Int32
	onMain(func() {
		err := nativane.NewApp("org.example.Test").Run(func(ui nativane.UI) error {
			column := ui.Column()
			for range 2 {
				func() {
					object := new([64]byte)
					runtime.AddCleanup(object, func(int) { released.Add(1) }, 0)
					level, host := nativane.NewState(ui, 0), ui.NativeHost()
					double := nativane.Map(level, func(n int) int { return 2 * n })
					nativane.Follow(host, double, func(int) {
						runtime.KeepAlive(object)
						runtime.KeepAlive(double)
						runtime.KeepAlive(host)
					})
					column.Child(host)
				}()
			}
			window(ui, column)
			ui.Post(func() {
				column.Clear()
				eventually(t, ui, "the release of what follows", func() bool { return released.Load() == 2 }, ui.Quit)
			})
			return nil
		})
		if err != nil {
			t.Error(err)
		}
	})
}

// The contract of Parts is in section 6 of the architecture document.
func TestParts(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		wide, clicked := nativane.NewState(ui, 20), nativane.NewState(ui, "")
		host := ui.NativeHost().OnClickPart(clicked.Set)
		equal(t, host.Parts(func() []nativane.Part {
			wide.Set(1)
			return []nativane.Part{
				{Name: "a", Text: "text", Frame: nativane.Rect{Width: float64(wide.Get()), Height: 10}},
				{Name: "\xff"},
				{Name: "b", Frame: nativane.Rect{X: 20.5, Width: 20, Height: 10}},
			}
		}), host)
		window(ui, host)
		return []func(){
			func() {
				equal(t, testsupport.Parts(host.Handle()), "a=text 0,0,20,10; b= 20.5,0,20,10")
				wide.Set(30)
				equal(t, testsupport.Parts(host.Handle()), "a=text 0,0,30,10; b= 20.5,0,20,10")
				perform(t, host, "part b")
			},
			func() {
				equal(t, clicked.Get(), "b")
				host.Parts(func() []nativane.Part { panic("no parts today") })
				equal(t, testsupport.Parts(host.Handle()), "")
				host.Parts(nil)
			},
		}
	})
	all := messages(told)
	contains(t, all, "NativeHost.Parts: the string is not UTF-8",
		"NativeHost.Parts: panic: no parts today", "NativeHost.Parts: the handler is nil")
	equal(t, strings.Count(all, "State.Set: "), 3)
	// Each names the line in this file.
	for _, err := range told {
		contains(t, err.File, "host_test.go")
	}
}
