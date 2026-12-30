package nativane_test

import (
	"cmp"
	"runtime"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// The rows of a List, which a function builds from the records. The tests of the binding
// for Rust are the model: crates/nativane/tests/list.rs.

type task struct {
	key, title string
}

func keyOf(t task) string   { return t.key }
func titleOf(t task) string { return t.title }

func tasksUpTo(count int) []task {
	all := make([]task, count)
	for n := range all {
		all[n] = task{strconv.Itoa(n), "t" + strconv.Itoa(n)}
	}
	return all
}

// listScene is an application with a List of tasks, without rows.
type listScene struct {
	*testing.T
	ui    nativane.UI
	tasks *nativane.Records[task]
	list  nativane.List
	// The titles for which rows were built.
	built []string
}

func (s *listScene) titles(t nativane.Signal[task]) nativane.Child {
	s.built = append(s.built, t.Get().title)
	return s.ui.Label().BindText(nativane.Map(t, titleOf))
}

// texts are those of the rows in view, such as "a b", with "?" for an empty one.
func texts(list nativane.List) string {
	_, rows, _ := strings.Cut(testsupport.Rows(list.Handle()), " in view")
	var all []string
	for _, row := range strings.Split(rows, ", ")[1:] {
		_, text, _ := strings.Cut(row, "=")
		all = append(all, cmp.Or(text, "?"))
	}
	return strings.Join(all, " ")
}

// shows compares what the List shows. If it is not there yet, the step runs again, and
// has to return at once.
func (s *listScene) shows(expected string) bool {
	s.Helper()
	found := texts(s.list)
	if !shownByNow(found == expected) {
		return false
	}
	equal(s.T, found, expected)
	return true
}

// runList runs the steps with such an application, and returns the errors.
func runList(t *testing.T, count int, build func(s *listScene) (steps []func())) string {
	t.Helper()
	return messages(run(t, func(ui nativane.UI) []func() {
		s := &listScene{T: t, ui: ui, tasks: nativane.NewRecords(ui, tasksUpTo(count), keyOf)}
		s.list = ui.List().RowHeight(20).Height(100)
		ui.Window().Child(s.list)
		return build(s)
	}))
}

func TestRowsFollowTheirRecords(t *testing.T) {
	told := runList(t, 3, func(s *listScene) []func() {
		tasks := s.tasks
		var first nativane.Signal[task]
		nativane.ListRecords(s.list, tasks, func(one nativane.Signal[task]) nativane.Child {
			if one.Get().key == "0" {
				first = one
			}
			return s.titles(one)
		})
		return []func(){
			func() {
				if !s.shows("t0 t1 t2") {
					return
				}
				s.built = nil
				tasks.Update("1", func(t *task) { t.title = "one" })
				tasks.Put(task{"2", "two"})
			},
			func() {
				if !s.shows("t0 one two") {
					return
				}
				equal(t, len(s.built), 0)
				tasks.Insert(0, task{"n", "new"})
			},
			func() {
				if !s.shows("new t0 one two") {
					return
				}
				tasks.SortFunc(func(a, b task) int { return cmp.Compare(a.title, b.title) })
			},
			func() {
				if !s.shows("new one t0 two") {
					return
				}
				// A row stays with its record.
				equal(t, strings.Join(s.built, " "), "new")
				equal(t, tasks.Remove("0"), true)
			},
			func() {
				if !s.shows("new one two") {
					return
				}
				// What has held on to the signal of a row keeps its last value.
				equal(t, first.Get(), task{"0", "t0"})
				tasks.Set([]task{{"x", "ex"}, {"n", "old"}})
			},
			func() { s.shows("ex old") },
		}
	})
	equal(t, told, "")
}

// A record that is put again may have been changed in place, so its row looks at it again.
func TestARecordPutAgainCountsAsChanged(t *testing.T) {
	type item struct{ title string }
	told := runList(t, 0, func(s *listScene) []func() {
		one := &item{"before"}
		items := nativane.NewRecords(s.ui, []*item{one}, func(*item) string { return "a" })
		nativane.ListRecords(s.list, items, func(i nativane.Signal[*item]) nativane.Child {
			title := func(i *item) string { return i.title }
			return s.ui.Label().BindText(nativane.Map(i, title))
		})
		return []func(){
			func() {
				if !s.shows("before") {
					return
				}
				one.title = "after"
				items.Put(one)
			},
			func() { s.shows("after") },
		}
	})
	equal(t, told, "")
}

func TestARowMayBeAnyNodeAndReadsItsRecord(t *testing.T) {
	told := runList(t, 2, func(s *listScene) []func() {
		tasks := s.tasks
		var toggled string
		nativane.ListRecords(s.list, tasks, func(one nativane.Signal[task]) nativane.Child {
			if one.Get().key == "1" {
				return s.ui.Label().BindText(nativane.Map(one, titleOf))
			}
			return s.ui.Checkbox().
				BindText(nativane.Map(one, titleOf)).
				OnChange(func(bool) {
					toggled = one.Get().title
					tasks.Update(one.Get().key, func(t *task) { t.title += "!" })
				})
		})
		return []func(){
			func() {
				if !s.shows("t0 t1") {
					return
				}
				if err := testsupport.Perform(testsupport.Child(s.list.Handle(), 0), "toggle"); err != nil {
					t.Error(err)
				}
			},
			func() {
				if !s.shows("t0! t1") {
					return
				}
				equal(t, toggled, "t0")
				// Other rows in the place of these, which scroll to a record.
				nativane.ListRecords(s.list, tasks, s.titles).ScrollTo("1")
			},
			func() { s.shows("t0! t1") },
		}
	})
	equal(t, told, "")
}

func TestWhatARowMakesGoesWithIt(t *testing.T) {
	var live atomic.Int32
	// Not a small one: Go puts several of these without pointers into one block, which goes
	// only once nobody holds any of them.
	type large [4]uint64
	token := func() *large {
		made := new(large)
		live.Add(1)
		runtime.AddCleanup(made, func(int) { live.Add(-1) }, 0)
		return made
	}
	// Signals go when the garbage collector has found their handles, so a step may have
	// to run again.
	is := func(there func(count int32) bool) bool {
		runtime.GC()
		count := live.Load()
		if !shownByNow(there(count)) {
			return false
		}
		if !there(count) {
			t.Errorf("%d are live", count)
		}
		return true
	}
	none := func(count int32) bool { return count == 0 }
	built, next := 0, 0
	told := runList(t, 100_000, func(s *listScene) []func() {
		tasks, list := s.tasks, s.list
		list.RowHeight(2).Height(400)
		show := func() {
			one := token()
			nativane.ListRecords(list, tasks, func(item nativane.Signal[task]) nativane.Child {
				built++
				// Held by a signal of the row, by a handler, and by a signal that is
				// made for the row and bound to nothing.
				first, second, third := token(), token(), token()
				title := nativane.Map(item, func(t task) string { runtime.KeepAlive(first); return t.title })
				nativane.Map(item, func(t task) string { runtime.KeepAlive(second); return t.key })
				runtime.KeepAlive(one)
				return s.ui.Button().BindText(title).OnClick(func() {
					runtime.KeepAlive(third)
					item.Get()
				})
			})
		}
		show()
		return []func(){
			func() {
				if built >= 3_000 {
					return
				}
				// Another part of the list each time. A turn builds some rows only. Drawing a
				// new button takes macOS 26 some milliseconds, so there are not more.
				next = (next + 997) % 100_000
				if next == 0 {
					t.Fatal("too few rows are built")
				}
				list.ScrollTo(strconv.Itoa(next))
				stepRunsAgain = true
			},
			func() {
				// The one of the function, and two for each row that is there: about
				// 200 in view and as many on each side.
				if !is(func(count int32) bool { return count > 1 && count <= 2_001 }) {
					return
				}
				nativane.ListRecords(list, tasks, s.titles)
			},
			func() {
				if !is(none) {
					return
				}
				show()
			},
			func() {
				if !is(func(count int32) bool { return count > 1 }) {
					return
				}
				list.Destroy()
			},
			func() { is(none) },
		}
	})
	equal(t, told, "")
}

func TestARowThatChangesSomethingIsRefused(t *testing.T) {
	var count *nativane.State[int]
	var isKept bool
	told := runList(t, 1, func(s *listScene) []func() {
		tasks := s.tasks
		count = nativane.NewState(s.ui, 0)
		nativane.ListRecords(s.list, tasks, func(one nativane.Signal[task]) nativane.Child {
			nativane.NewState(s.ui, 1)
			count.Set(2)
			tasks.Remove("0")
			return s.titles(one)
		})
		return []func(){
			func() {
				if !s.shows("t0") {
					return
				}
				equal(t, count.Get(), 0)
				_, isKept = tasks.Get("0")
			},
		}
	})
	equal(t, isKept, true)
	lines := strings.Split(strings.TrimSuffix(told, "\n"), "\n")
	var from []string
	for _, line := range lines {
		method, _, _ := strings.Cut(line, ":")
		from = append(from, method)
	}
	equal(t, strings.Join(from, " "), "nativane.NewState State.Set Records.Remove")
}

func TestARowThatIsOfNoUseStaysEmpty(t *testing.T) {
	// A node of another application, which has ended.
	var foreign nativane.Label
	run(t, func(ui nativane.UI) []func() {
		foreign = ui.Label()
		ui.Window()
		return nil
	})
	told := runList(t, 2, func(s *listScene) []func() {
		tasks, ui := s.tasks, s.ui
		give := func(row func(nativane.Signal[task]) nativane.Child) func() {
			return func() {
				if !s.shows("? ?") {
					return
				}
				nativane.ListRecords(s.list, tasks, row)
			}
		}
		made := 0
		nativane.ListRecords(s.list, tasks, func(nativane.Signal[task]) nativane.Child { return nil })
		return []func(){
			give(func(nativane.Signal[task]) nativane.Child { return foreign }),
			// The rows are built in the next turn.
			func() {},
			give(func(nativane.Signal[task]) nativane.Child {
				// What it makes before goes with the panic.
				ui.Button().OnClick(func() { made++ })
				panic("no row")
			}),
			func() {},
			func() {
				if !s.shows("? ?") {
					return
				}
				// A node that has a parent leaves it, as everywhere.
				moved := ui.Label().Text("moved")
				ui.Window().Child(moved)
				nativane.ListRecords(s.list, tasks, func(nativane.Signal[task]) nativane.Child {
					return moved
				})
			},
			func() { s.shows("? moved") },
		}
	})
	equal(t, told, strings.Repeat("nativane.ListRecords: the function has returned no node\n", 2)+
		strings.Repeat("nativane.ListRecords: the signals or nodes belong to different applications\n", 2)+
		strings.Repeat("nativane.ListRecords: panic: no row\n", 2))
}

func TestWrongCallsForRowsAreErrorsAndChangeNothing(t *testing.T) {
	told := runList(t, 1, func(s *listScene) []func() {
		tasks := s.tasks
		nativane.ListRecords(s.list, tasks, s.titles)
		return []func(){
			func() {
				nativane.ListRecords(s.list, nil, s.titles)
				nativane.ListRecords(s.list, tasks, nil)
				s.shows("t0")
			},
		}
	})
	equal(t, told, "nativane.ListRecords: there are no records: make them with nativane.NewRecords\n"+
		"nativane.ListRecords: the function is nil\n")
}

func TestAnotherGoroutineCannotShowRows(t *testing.T) {
	var all string
	told := runList(t, 1, func(s *listScene) []func() {
		nativane.ListRecords(s.list, s.tasks, s.titles)
		return []func(){
			func() {
				all = printed(t, func() {
					done := make(chan bool)
					go func() {
						nativane.ListRecords(s.list, s.tasks, s.titles)
						s.list.ScrollTo("0")
						done <- true
					}()
					<-done
				})
			},
			func() { s.shows("t0") },
		}
	})
	equal(t, told, "")
	contains(t, all, "nativane.ListRecords: this belongs to the goroutine", "List.ScrollTo: ")
}
