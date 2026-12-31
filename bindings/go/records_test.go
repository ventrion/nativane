package nativane_test

import (
	"cmp"
	"errors"
	"fmt"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// Records and the Table that shows them. The tests of the binding for Rust are the model:
// crates/nativane/tests/records.rs.

type file struct {
	name string
	size int
}

func nameOf(f file) string { return f.name }

func bySize(a, b file) int { return cmp.Compare(a.size, b.size) }

// scene is an application with a Table of files, a to d.
type scene struct {
	*testing.T
	ui    nativane.UI
	files *nativane.Records[file]
	table nativane.Table
	// The names for which texts were made.
	asked string
}

func (s *scene) texts(f file) []string {
	s.asked += f.name
	return []string{f.name, strconv.Itoa(f.size)}
}

// shows compares what a Table shows, such as "a4 b3", with a * for what is selected.
// If it is not there yet, the step runs again, and has to return at once.
func (s *scene) shows(table nativane.Table, expected string) bool {
	s.Helper()
	_, rows, _ := strings.Cut(testsupport.Rows(table.Handle()), " in view")
	var all []string
	for _, row := range strings.Split(rows, ", ")[1:] {
		key, cells, _ := strings.Cut(row, "=")
		mark := key[:len(key)-len(strings.TrimPrefix(key, "*"))]
		all = append(all, mark+strings.ReplaceAll(cells, "|", ""))
	}
	if !shownByNow(strings.Join(all, " ") == expected) {
		return false
	}
	equal(s.T, strings.Join(all, " "), expected)
	return true
}

func columns(ui nativane.UI, count int) nativane.Table {
	table := ui.Table()
	for range count {
		table.Children(ui.TableColumn())
	}
	ui.Window().Child(table)
	return table
}

// textsOf are the names and sizes of some files.
func textsOf(files []file) string {
	var all []string
	for _, f := range files {
		all = append(all, fmt.Sprint(f.name, f.size))
	}
	return strings.Join(all, " ")
}

func TestTheSelectedRecordsAreASignalThatFollowsBoth(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		return []func(){func() {
			files := s.files
			chosen := nativane.NewState(s.ui, []string{"c", "a", "x", "c"})
			runs := 0
			text := nativane.Map(files.Selected(chosen), func(found []file) string {
				runs++
				return textsOf(found)
			})
			// In the order of the records, each once, and none for a key that there is not.
			equal(t, text.Get(), "a4 c2")
			files.Update("c", func(f *file) { f.size = 9 })
			equal(t, text.Get(), "a4 c9")
			files.SortFunc(func(a, b file) int { return cmp.Compare(b.name, a.name) })
			equal(t, text.Get(), "c9 a4")
			files.Remove("a")
			equal(t, text.Get(), "c9")
			files.Put(file{"x", 1})
			equal(t, text.Get(), "c9 x1")
			chosen.Set([]string{"b"})
			equal(t, text.Get(), "b3")
			chosen.Set(nil)
			equal(t, text.Get(), "")
			// Without a selection no change of a record is a change.
			before := runs
			files.Update("b", func(f *file) { f.size = 7 })
			equal(t, text.Get(), "")
			equal(t, runs, before)
		}}
	})
	equal(t, told, "")
}

func TestSelectedWithoutRecordsOrKeysHasNoValue(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		return []func(){func() {
			var none *nativane.Records[file]
			chosen := nativane.NewState(s.ui, []string{"a"})
			equal(t, len(none.Selected(chosen).Get())+len(s.files.Selected(nil).Get()), 0)
		}}
	})
	equal(t, told, "Records.Selected: there are no records: make them with nativane.NewRecords\n"+
		"Records.Selected: the signal is nil\n")
}

// runScene runs the steps with such an application, and returns the errors.
func runScene(t *testing.T, build func(s *scene) (steps []func())) string {
	t.Helper()
	return messages(run(t, func(ui nativane.UI) []func() {
		all := []file{{"a", 4}, {"b", 3}, {"c", 2}, {"d", 1}}
		s := &scene{T: t, ui: ui, files: nativane.NewRecords(ui, all, nameOf)}
		all[0].name = "changed"
		s.table = nativane.TableRecords(columns(ui, 2).Multiple(true), s.files, s.texts)
		// What is in view is known with the first layout.
		return append([]func(){func() { s.asked = "" }}, build(s)...)
	}))
}

func TestEveryChangeReachesTheTable(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		files := s.files
		return []func(){
			func() {
				if !s.shows(s.table, "a4 b3 c2 d1") {
					return
				}
				files.Put(file{"e", 9})
				files.Put(file{"b", 7})
			},
			func() {
				if !s.shows(s.table, "a4 b7 c2 d1 e9") {
					return
				}
				equal(t, s.asked, "abcde")
				files.Insert(0, file{"z", 5})
				files.Insert(6, file{"y", 5})
			},
			func() {
				if !s.shows(s.table, "z5 a4 b7 c2 d1 e9 y5") {
					return
				}
				equal(t, files.Remove("b"), true)
				equal(t, files.Remove("b"), false)
			},
			func() {
				if !s.shows(s.table, "z5 a4 c2 d1 e9 y5") {
					return
				}
				files.SortFunc(bySize)
			},
			func() {
				// Equal ones keep their order.
				if !s.shows(s.table, "d1 c2 a4 z5 y5 e9") {
					return
				}
				// Each is still found by its key.
				for _, name := range []string{"d", "c", "a", "z", "y", "e"} {
					equal(t, files.Update(name, func(f *file) { f.size += 10 }), true)
					found, isThere := files.Get(name)
					equal(t, found.name, name)
					equal(t, isThere, true)
				}
			},
			func() {
				if !s.shows(s.table, "d11 c12 a14 z15 y15 e19") {
					return
				}
				files.Set([]file{{"x", 1}, {"a", 2}})
			},
			func() {
				if !s.shows(s.table, "x1 a2") {
					return
				}
				_, isThere := files.Get("b")
				equal(t, isThere, false)
				s.asked = ""
				files.Update("a", func(f *file) { f.size = 3 })
				equal(t, files.Update("missing", func(*file) { t.Error("called") }), false)
			},
			func() {
				if !s.shows(s.table, "x1 a3") {
					return
				}
				equal(t, s.asked, "a")
				// They are in this order.
				files.SortFunc(bySize)
			},
			func() { equal(t, s.asked, "a") },
		}
	})
	equal(t, told, "")
}

func TestAllRecordsAreReadAtOnceAsACopy(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		return []func(){func() {
			s.files.SortFunc(bySize)
			want := []file{{"d", 1}, {"c", 2}, {"b", 3}, {"a", 4}}
			all := s.files.All()
			equal(t, slices.Equal(all, want), true)
			all[0] = file{"z", 0}
			equal(t, slices.Equal(s.files.All(), want), true)
			s.files.Set(nil)
			equal(t, len(s.files.All()), 0)
		}}
	})
	equal(t, told, "")
}

func TestASignalFollowsTheRecords(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		return []func(){func() {
			runs := 0
			sizes := nativane.MapRecords(s.files, func(files []file) string {
				runs++
				all := ""
				for _, f := range files {
					all += strconv.Itoa(f.size)
				}
				return all
			})
			equal(t, sizes.Get(), "4321")
			s.files.SortFunc(bySize)
			s.files.Update("a", func(f *file) { f.size = 0 })
			equal(t, sizes.Get(), "1230")
			equal(t, runs, 2)
		}}
	})
	equal(t, told, "")
}

func TestSeveralTablesUntilTheyGetOthersOrGo(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		files := s.files
		second := nativane.TableRecords(columns(s.ui, 1), files, func(f file) []string {
			return []string{f.name + "!"}
		})
		others := nativane.NewRecords(s.ui, []int{1, 2}, strconv.Itoa)
		return []func(){
			func() {
				if !s.shows(second, "a! b! c! d!") {
					return
				}
				files.Remove("a")
			},
			func() {
				if !s.shows(second, "b! c! d!") {
					return
				}
				if !s.shows(s.table, "b3 c2 d1") {
					return
				}
				nativane.TableRecords(s.table, others, func(n int) []string {
					return []string{strconv.Itoa(n), "?"}
				})
			},
			func() {
				if !s.shows(s.table, "1? 2?") {
					return
				}
				// Neither changes what the other one has.
				files.Set(nil)
			},
			func() {
				if !s.shows(s.table, "1? 2?") {
					return
				}
				if !s.shows(second, "") {
					return
				}
				others.Put(3)
			},
			func() {
				if !s.shows(s.table, "1? 2? 3?") {
					return
				}
				second.Destroy()
				files.Put(file{"e", 1})
			},
			func() {},
		}
	})
	equal(t, told, "")
}

func TestWrongCallsOfRecordsChangeNothing(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		files := s.files
		return []func(){
			func() {
				files.Insert(0, file{"b", 1})
				files.Insert(5, file{"e", 1})
				files.Insert(-1, file{"e", 1})
				files.Set([]file{{"x", 1}, {"y", 1}, {"x", 2}})
				equal(t, files.Update("a", func(f *file) { f.name = "b" }), true)
				files.Put(file{"", 1})
				files.Put(file{"\xff", 1})
				files.Update("a", nil)
				files.SortFunc(nil)
				var none *nativane.Records[file]
				none.Put(file{"a", 1})
				nativane.TableRecords(s.table, none, s.texts)
				nativane.TableRecords(s.table, files, nil)
				nativane.MapRecords(none, func(files []file) int { return 0 })
				nativane.MapRecords[file, int](files, nil)
				nativane.NewRecords[int](s.ui, nil, nil).Put(1)
				twice := nativane.NewRecords(s.ui, []int{1, 1}, strconv.Itoa)
				count := nativane.MapRecords(twice, func(all []int) int { return len(all) })
				equal(t, count.Get(), 0)
			},
			func() {
				if !s.shows(s.table, "a4 b3 c2 d1") {
					return
				}
				equal(t, s.asked, "")
			},
		}
	})
	equal(t, told, `Records.Insert: two records have the key "b"
Records.Insert: there is no record 5, counted from 0, among 4
Records.Insert: there is no record -1, counted from 0, among 4
Records.Set: two records have the key "x"
Records.Update: the key of a record cannot change from "a" to "b", put another record in
Records.Put: the key of a record cannot be empty
Records.Put: the key of a record has to be UTF-8, not "\xff"
Records.Update: the function is nil
Records.SortFunc: the function is nil
Records.Put: there are no records: make them with nativane.NewRecords
nativane.TableRecords: there are no records: make them with nativane.NewRecords
nativane.TableRecords: the function is nil
nativane.MapRecords: there are no records: make them with nativane.NewRecords
nativane.MapRecords: the function is nil
nativane.NewRecords: the function is nil
nativane.NewRecords: two records have the key "1"
`)
}

func TestWhatOnlyComputesChangesNoRecords(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		files, count := s.files, nativane.NewState(s.ui, 0)
		isDone := false
		return []func(){
			func() {
				files.SortFunc(func(a, b file) int {
					// Reading is allowed.
					if found, _ := files.Get("b"); found.size == 3 && !isDone {
						isDone = true
						equal(t, files.Remove("a"), false)
						count.Set(1)
					}
					return bySize(a, b)
				})
				equal(t, count.Get(), 0)
			},
			func() {
				if !s.shows(s.table, "d1 c2 b3 a4") {
					return
				}
				nativane.TableRecords(s.table, files, func(f file) []string {
					if f.name == "c" {
						files.Set(nil)
					}
					return []string{f.name, "!"}
				})
			},
			func() {
				if !s.shows(s.table, "d! c! b! a!") {
					return
				}
				length := nativane.MapRecords(files, func(all []file) int {
					files.Set(nil)
					return len(all)
				})
				equal(t, length.Get(), 4)
			},
		}
	})
	const refused = ": nothing can be changed while a signal, a text of a row or an order is computed\n"
	equal(t, told, "Records.Remove"+refused+"State.Set"+refused+"Records.Set"+refused+"Records.Set"+refused)
}

func TestAChangeMayChangeTheRecordsItself(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		files := s.files
		return []func(){
			func() {
				equal(t, files.Update("b", func(f *file) {
					files.Remove("a")
					files.Insert(0, file{"z", 0})
					f.size = 8
				}), true)
				// It was there.
				equal(t, files.Update("c", func(*file) { files.Remove("c") }), true)
			},
			func() {
				if !s.shows(s.table, "z0 b8 d1") {
					return
				}
				files.Update("b", func(f *file) {
					files.Update("b", func(f *file) { f.size = 99 })
					f.size++
				})
				files.Update("d", func(f *file) {
					files.Set([]file{{"b", 99}, {"d", 2}})
					f.size++
				})
				// What moves a record or changes another one replaces nothing.
				files.Update("b", func(f *file) {
					files.Put(file{"d", 1})
					files.SortFunc(bySize)
					f.size = 0
				})
			},
			func() { s.shows(s.table, "d1 b0") },
		}
	})
	const replaced = "Records.Update: the record %q was replaced while Update changed a copy of it: " +
		"make all of the change in one Update\n"
	equal(t, told, fmt.Sprintf(replaced+replaced, "b", "d"))
}

func TestTheUserSelectsRecords(t *testing.T) {
	told := runScene(t, func(s *scene) []func() {
		chosen, submitted := nativane.NewState(s.ui, []string{"b"}), ""
		s.table.BindSelection(chosen).OnChange(chosen.Set).OnSubmit(func() {
			submitted = strings.Join(chosen.Get(), " ")
		})
		s.files.SortFunc(bySize)
		return []func(){
			func() {
				if !s.shows(s.table, "d1 c2 *b3 a4") {
					return
				}
				perform(t, s.table, "select a d")
			},
			func() { perform(t, s.table, "submit") },
			func() {
				equal(t, submitted, "d a")
				many := make([]file, 200)
				for n := range many {
					many[n] = file{strconv.Itoa(n), n}
				}
				s.files.Set(many)
				s.files.Put(file{"last", 0})
				s.table.ScrollTo("last")
			},
			func() {},
			func() {
				isThere := strings.HasSuffix(testsupport.Rows(s.table.Handle()), "last=last|0")
				if !shownByNow(isThere) {
					return
				}
				if !isThere {
					t.Error(testsupport.Rows(s.table.Handle()))
				}
			},
		}
	})
	equal(t, told, "")
}

func TestARowThatFailsStaysEmpty(t *testing.T) {
	broken := errors.New("broken")
	told := runScene(t, func(s *scene) []func() {
		var answer func() []string
		nativane.TableRecords(s.table, s.files, func(f file) []string {
			if f.name == "b" && answer != nil {
				return answer()
			}
			return []string{f.name, "!"}
		})
		change := func(next func() []string) {
			answer = next
			s.files.Update("b", func(*file) {})
		}
		return []func(){
			func() { change(func() []string { panic(broken) }) },
			func() {
				if !s.shows(s.table, "a!  c! d!") {
					return
				}
				change(func() []string { return []string{"b"} })
			},
			func() {
				if !s.shows(s.table, "a!  c! d!") {
					return
				}
				change(func() []string { return []string{"b", "\xff"} })
			},
			func() {
				if !s.shows(s.table, "a!  c! d!") {
					return
				}
				change(nil)
			},
			func() {
				if !s.shows(s.table, "a! b! c! d!") {
					return
				}
				// A panic goes on through the method, and nothing is left over from it.
				for _, call := range []func(){
					func() { s.files.Update("a", func(*file) { panic(broken) }) },
					func() { s.files.SortFunc(func(a, b file) int { panic(broken) }) },
					func() { nativane.NewRecords(s.ui, []int{1}, func(int) string { panic(broken) }) },
				} {
					func() {
						defer func() { equal(t, recover(), any(broken)) }()
						call()
					}()
				}
				s.files.Remove("a")
			},
			func() { s.shows(s.table, "b! c! d!") },
		}
	})
	lines := strings.Split(strings.TrimSpace(told), "\n")
	equal(t, len(lines), 3)
	equal(t, lines[0], "nativane.TableRecords: panic: broken")
	equal(t, lines[1], "nativane.TableRecords: the function has to return a text for each column, "+
		`of which there are 2, not 1 as for the record "b"`)
	contains(t, lines[2], "nativane.TableRecords: ", "UTF-8")
}

func TestRecordsOfAnotherGoroutine(t *testing.T) {
	var all string
	told := runScene(t, func(s *scene) []func() {
		return []func(){
			func() {
				all = printed(t, func() {
					done := make(chan bool)
					go func() {
						defer close(done)
						s.files.Put(file{"e", 1})
						s.files.Set(nil)
						s.files.SortFunc(bySize)
						equal(t, s.files.Remove("a"), false)
						equal(t, s.files.Update("a", func(*file) { t.Error("called") }), false)
						_, isThere := s.files.Get("a")
						equal(t, isThere, false)
						equal(t, len(s.files.All()), 0)
						nativane.NewRecords(s.ui, []int{1}, func(int) string { t.Error("called"); return "" })
						nativane.TableRecords(s.table, s.files, s.texts)
						s.ui.Post(func() { s.files.Put(file{"f", 1}) })
					}()
					<-done
				})
			},
			func() {},
			func() { s.shows(s.table, "a4 b3 c2 d1 f1") },
		}
	})
	equal(t, told, "")
	equal(t, strings.Count(all, "belongs to the goroutine that has called App.Run"), 9)
}

func TestRecordsAfterTheEnd(t *testing.T) {
	var files *nativane.Records[file]
	runScene(t, func(s *scene) []func() {
		files = s.files
		// The places are not looked up again before the end.
		return []func(){func() { files.Insert(0, file{"z", 5}) }}
	})
	done := make(chan bool)
	for range 4 {
		go func() {
			for _, key := range []string{"a", "z", "d"} {
				found, isThere := files.Get(key)
				equal(t, isThere, true)
				equal(t, found.name, key)
			}
			equal(t, len(files.All()), 5)
			done <- true
		}()
	}
	for range 4 {
		<-done
	}
	contains(t, printed(t, func() { files.Put(file{"b", 1}) }), "Records.Put: the application has ended")
	// Another application does not take them.
	told := messages(run(t, func(ui nativane.UI) []func() {
		table := columns(ui, 1)
		return []func(){func() {
			nativane.TableRecords(table, files, func(f file) []string { return []string{f.name} })
		}}
	}))
	equal(t, told, "nativane.TableRecords: the signals or nodes belong to different applications\n")
}

// thing has a pointer, as Go puts small values without one together with others and
// frees them together.
type thing struct{ next *thing }

// TestRecordsAreReleased looks what the garbage collector can free: neither the records nor
// the function of a Table that has gone, and the signal of records that nobody has.
func TestRecordsAreReleased(t *testing.T) {
	gone := make(chan string, 10)
	watch := func(name string) *thing {
		watched := new(thing)
		runtime.AddCleanup(watched, func(name string) { gone <- name }, name)
		return watched
	}
	// What goes within this time, as cleanups run on a goroutine of their own.
	next := func(limit time.Duration) string {
		for end := time.Now().Add(limit); ; {
			runtime.GC()
			select {
			case name := <-gone:
				return name
			case <-time.After(time.Millisecond):
			}
			if time.Now().After(end) {
				return "none"
			}
		}
	}
	var signal uint64
	told := runScene(t, func(s *scene) []func() {
		table := columns(s.ui, 1)
		show := func() {
			// The function holds the records, which hold a pointer.
			records := nativane.NewRecords(s.ui, []*thing{watch("record")}, func(*thing) string { return "a" })
			signal = records.Handle()
			held := watch("function")
			nativane.TableRecords(table, records, func(*thing) []string {
				_, isThere := records.Get("a")
				return []string{fmt.Sprint(isThere, held.next == nil)}
			})
		}
		show()
		return []func(){
			func() {
				if !s.shows(table, "true true") {
					return
				}
				equal(t, next(20*time.Millisecond), "none")
				table.Destroy()
			},
			func() {
				names := []string{next(10 * time.Second), next(10 * time.Second)}
				slices.Sort(names)
				equal(t, strings.Join(names, " "), "function record")
			},
			func() {},
			func() {},
			func() { equal(t, testsupport.IsReleased(signal), true) },
		}
	})
	// That of the question whether it is released.
	equal(t, strings.Count(told, "\n"), 0)
}
