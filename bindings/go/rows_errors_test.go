package nativane_test

import (
	"cmp"
	"runtime"
	"strings"
	"sync/atomic"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// When the handler for errors runs: never while a signal or a row is made, so that it can
// set states and open a Message whatever the error is.

// failingScene is an application with a List of tasks, without rows, and more room.
type failingScene struct {
	listScene
	window nativane.Window
	column nativane.Column
}

// runFailing runs an application with such a scene. It runs fail, and then the steps.
func runFailing(t *testing.T, count int, onError func(s *failingScene, err *nativane.Error),
	fail func(s *failingScene), steps ...func(),
) {
	t.Helper()
	onMain(func() {
		var s *failingScene
		app := nativane.NewApp("org.example.Test")
		app.OnError(func(err *nativane.Error) { onError(s, err) })
		if err := app.Run(func(ui nativane.UI) error {
			s = &failingScene{listScene: listScene{T: t, ui: ui}}
			s.tasks = nativane.NewRecords(ui, tasksUpTo(count), keyOf)
			s.list = ui.List().RowHeight(20).Height(100)
			s.column = ui.Column().Children(s.list)
			s.window = ui.Window().Child(s.column)
			runSteps(ui, append([]func(){func() {}, func() { fail(s) }}, steps...))
			return nil
		}); err != nil {
			t.Error(err)
		}
	})
}

func of(err *nativane.Error) string { return err.Type + "." + err.Method }

// handled runs fail in an application whose handler sets a state and opens a Message, which
// is then answered. It returns what the handler was told and what was printed.
func handled(t *testing.T, count int, fail func(s *failingScene)) (told, all string) {
	t.Helper()
	var log *nativane.State[string]
	var message nativane.Message
	var errs []string
	isAsked, isAnswered := false, false
	all = printed(t, func() {
		runFailing(t, count, func(s *failingScene, err *nativane.Error) {
			errs = append(errs, of(err))
			log.Set(log.Get() + of(err) + " ")
			if isAsked {
				return
			}
			isAsked = true
			message = s.ui.Message().Title(err.Message).Confirm("OK").
				OnConfirm(func() { isAnswered = true })
			message.Open(s.window)
		}, func(s *failingScene) {
			log = nativane.NewState(s.ui, "")
			s.column.Children(s.ui.Label().BindText(log))
			fail(s)
		},
			func() { shownByNow(len(errs) > 0) },
			func() {},
			func() {},
			func() {
				equal(t, log.Get(), strings.Join(errs, " ")+" ")
				if isAsked {
					if err := testsupport.Perform(message.Handle(), "answer confirm"); err != nil {
						t.Error(err)
					}
				}
			},
			func() { equal(t, isAnswered, true) },
		)
	})
	return strings.Join(errs, " "), all
}

func TestTheHandlerMaySetStatesAfterARowPanics(t *testing.T) {
	told, all := handled(t, 1, func(s *failingScene) {
		nativane.ListRecords(s.list, s.tasks, func(nativane.Signal[task]) nativane.Child {
			panic("no row")
		})
	})
	equal(t, told, "nativane.ListRecords")
	equal(t, all, "")
}

func TestWrongCallsAndAPanicInARowKeepTheirOrder(t *testing.T) {
	told, all := handled(t, 1, func(s *failingScene) {
		count := nativane.NewState(s.ui, 0)
		nativane.ListRecords(s.list, s.tasks, func(nativane.Signal[task]) nativane.Child {
			count.Set(1)
			s.ui.Row().Gap(-1)
			panic("no row")
		})
	})
	equal(t, told, "State.Set Row.Gap nativane.ListRecords")
	equal(t, all, "")
}

func TestTheHandlerMaySetStatesAfterTheTextsOfATableFail(t *testing.T) {
	told, all := handled(t, 1, func(s *failingScene) {
		table := s.ui.Table().Height(100).Children(s.ui.TableColumn().Text("Title"))
		s.column.Children(table)
		nativane.TableRecords(table, s.tasks, func(task) []string { panic("no texts") })
	})
	equal(t, told, "nativane.TableRecords")
	equal(t, all, "")
}

func TestTheHandlerMaySetStatesAfterAValueIsRefused(t *testing.T) {
	told, all := handled(t, 1, func(s *failingScene) {
		gap := nativane.NewState(s.ui, 1.0)
		s.column.Children(s.ui.Row().BindGap(gap))
		gap.Set(-1)
	})
	equal(t, told, "Row.BindGap")
	equal(t, all, "")
}

func TestTheHandlerMaySetStatesAfterAComputedSignalPanics(t *testing.T) {
	told, all := handled(t, 1, func(s *failingScene) {
		count := nativane.NewState(s.ui, 1)
		inverse := nativane.Map(count, func(n int) int { return 1 / n })
		s.column.Children(s.ui.Label().BindText(nativane.Map(inverse, func(int) string { return "" })))
		count.Set(0)
	})
	equal(t, told, "nativane.Map")
	equal(t, all, "")
}

func TestTheHandlerMaySetStatesAfterRowsAreTooMany(t *testing.T) {
	told, all := handled(t, 1, func(s *failingScene) {
		s.tasks.Set(tasksUpTo(100_000))
		nativane.ListRecords(s.list, s.tasks, s.titles)
		s.ui.Post(func() { s.list.RowHeight(1000) })
	})
	equal(t, strings.Count(told, " "), 0)
	equal(t, told != "", true)
	equal(t, all, "")
}

func TestErrorsKeepTheirOrder(t *testing.T) {
	told, all := handled(t, 1, func(s *failingScene) {
		count := nativane.NewState(s.ui, 0)
		button := s.ui.Button().OnClick(func() {
			nativane.Map(count, func(int) string { count.Set(1); return "" })
			s.ui.Row().Gap(-1)
		})
		s.column.Children(button)
		s.ui.Post(func() { click(t, button) })
	})
	equal(t, told, "State.Set Row.Gap")
	equal(t, all, "")
}

func TestWhatTheHandlerComputesDoesNotCallItAgain(t *testing.T) {
	var told []string
	var count *nativane.State[int]
	all := printed(t, func() {
		runFailing(t, 2, func(s *failingScene, err *nativane.Error) {
			told = append(told, of(err))
			s.tasks.SortFunc(func(a, b task) int {
				count.Set(1)
				return cmp.Compare(a.key, b.key)
			})
			nativane.Map(count, func(int) string {
				s.ui.Row().Gap(-1)
				return ""
			})
		}, func(s *failingScene) {
			count = nativane.NewState(s.ui, 0)
			s.ui.Row().Gap(-2)
		}, func() {}, func() {}, func() {}, func() {})
	})
	equal(t, strings.Join(told, " "), "Row.Gap")
	contains(t, all, "State.Set", `property "gap" takes numbers >= 0, not -1`)
}

func TestAnErrorOfTheLastTurnIsPrinted(t *testing.T) {
	var told []string
	all := printed(t, func() {
		runFailing(t, 1, func(_ *failingScene, err *nativane.Error) {
			told = append(told, of(err))
		}, func(s *failingScene) {
			nativane.ListRecords(s.list, s.tasks, func(nativane.Signal[task]) nativane.Child {
				s.ui.Quit()
				panic("too late")
			})
		}, func() { shownByNow(false) })
	})
	equal(t, strings.Join(told, " "), "")
	contains(t, all, "panic: too late")
}

func TestARowFunctionMayDestroyItsList(t *testing.T) {
	var built int
	told := runList(t, 3, func(s *listScene) []func() {
		nativane.ListRecords(s.list, s.tasks, func(one nativane.Signal[task]) nativane.Child {
			built++
			label := s.titles(one)
			s.list.Destroy()
			return label
		})
		return []func(){func() {}, func() {}}
	})
	equal(t, built, 1)
	equal(t, told, "nativane.ListRecords: the node was destroyed\n")
}

func TestRecordsAreNotGivenFromARowOfTheList(t *testing.T) {
	var released atomic.Bool
	told := runList(t, 1, func(s *listScene) []func() {
		nativane.ListRecords(s.list, s.tasks, func(one nativane.Signal[task]) nativane.Child {
			token := new([64]byte)
			runtime.AddCleanup(token, func(struct{}) { released.Store(true) }, struct{}{})
			nativane.ListRecords(s.list, s.tasks, func(nativane.Signal[task]) nativane.Child {
				return s.ui.Label().Text(string(token[:1]))
			})
			return s.titles(one)
		})
		return []func(){
			func() { s.shows("t0") },
			func() {},
			func() {
				runtime.GC()
				shownByNow(released.Load())
			},
			func() { equal(s.T, released.Load(), true) },
		}
	})
	equal(t, strings.HasPrefix(told, "nativane.ListRecords: "), true)
	equal(t, strings.Count(told, "\n"), 1)
}
