package nativane_test

import (
	"cmp"
	"math"
	"slices"
	"strings"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

// A click on a header sorts records, and they stay sorted. The tests of the binding for
// Rust are the model: crates/nativane/tests/keep_sorted.rs.

func byNameOf(a, b file) int { return cmp.Compare(a.name, b.name) }

// sortedScene has a Table with a column for the name and one for the size, of
// c2 a1 d1 b2.
type sortedScene struct {
	*scene
	name, size nativane.TableColumn
}

func (s *sortedScene) keep() {
	s.files.KeepSorted(s.name, byNameOf)
	s.files.KeepSorted(s.size, bySize)
}

// click is a click on the header of a column, by its place.
func (s *sortedScene) click(column int) {
	s.Helper()
	if err := testsupport.Perform(testsupport.Child(s.table.Handle(), column), "click"); err != nil {
		s.Error(err)
	}
}

// arrows are those of the two columns, ^ for ascending, v for descending.
func (s *sortedScene) arrows() string {
	arrows := ""
	for _, column := range []nativane.TableColumn{s.name, s.size} {
		switch sort := testsupport.Property(column.Handle(), "sort"); {
		case strings.Contains(sort, "Ascending"):
			arrows += "^"
		case strings.Contains(sort, "Descending"):
			arrows += "v"
		default:
			arrows += "-"
		}
	}
	return arrows
}

func (s *sortedScene) names() string {
	var names strings.Builder
	for _, one := range s.files.All() {
		names.WriteString(one.name)
	}
	return names.String()
}

func runSorted(t *testing.T, build func(s *sortedScene) (steps []func())) string {
	t.Helper()
	return messages(run(t, func(ui nativane.UI) []func() {
		all := []file{{"c", 2}, {"a", 1}, {"d", 1}, {"b", 2}}
		s := &sortedScene{scene: &scene{T: t, ui: ui, files: nativane.NewRecords(ui, all, nameOf)}}
		s.name, s.size = ui.TableColumn().Text("Name"), ui.TableColumn().Text("Size")
		// As high as all rows: what a Table shows is what is in view.
		s.table = ui.Table().Multiple(true).Height(400).Children(s.name, s.size)
		nativane.TableRecords(s.table, s.files, s.texts)
		ui.Window().Child(s.table)
		return build(s)
	}))
}

// rowsThen are steps that do something and then look at the Table.
func (s *sortedScene) rowsThen(do func(), rows, arrows string) []func() {
	return []func(){do, func() {
		if s.shows(s.table, rows) {
			equal(s.T, s.arrows(), arrows)
		}
	}}
}

func TestTheFirstColumnSortsAndAClickChangesIt(t *testing.T) {
	told := runSorted(t, func(s *sortedScene) []func() {
		return slices.Concat(
			s.rowsThen(s.keep, "a1 b2 c2 d1", "^-"),
			s.rowsThen(func() { s.click(0) }, "d1 c2 b2 a1", "v-"),
			s.rowsThen(func() { s.click(0) }, "a1 b2 c2 d1", "^-"),
			// Those of one size keep their order, also when it is reversed.
			s.rowsThen(func() { s.click(1) }, "a1 d1 b2 c2", "-^"),
			s.rowsThen(func() { s.click(1) }, "b2 c2 a1 d1", "-v"),
			s.rowsThen(func() { s.click(0) }, "a1 b2 c2 d1", "^-"),
		)
	})
	equal(t, told, "")
}

func TestTheApplicationsOwnClickStillRuns(t *testing.T) {
	for _, isSetBefore := range []bool{true, false} {
		var seen []string
		told := runSorted(t, func(s *sortedScene) []func() {
			hear := func() { seen = append(seen, s.names()) }
			return []func(){func() {
				if isSetBefore {
					s.size.OnClick(hear)
					s.keep()
				} else {
					s.keep()
					s.size.OnClick(hear)
				}
			}, func() { s.click(1) }, func() { s.click(1) }, func() {}}
		})
		// It sees the new order.
		equal(t, strings.Join(seen, " "), "adbc bcad")
		equal(t, told, "")
	}
}

func TestANewOrChangedRecordGoesToItsPlace(t *testing.T) {
	told := runSorted(t, func(s *sortedScene) []func() {
		files := s.files
		return slices.Concat(
			[]func(){s.keep, func() {
				s.click(1)
				s.table.Selection("a")
			}},
			s.rowsThen(func() {}, "*a1 d1 b2 c2", "-^"),
			// After those that are equal to it.
			s.rowsThen(func() { files.Put(file{"e", 1}) }, "*a1 d1 e1 b2 c2", "-^"),
			// Before those equal to it, when it moves down.
			s.rowsThen(func() { files.Update("a", func(f *file) { f.size = 2 }) },
				"d1 e1 *a2 b2 c2", "-^"),
			// And after them, when it moves up.
			s.rowsThen(func() { files.Put(file{"c", 1}) }, "d1 e1 c1 *a2 b2", "-^"),
			// One that may stay does.
			s.rowsThen(func() {
				files.Put(file{"e", 2})
				files.Update("e", func(f *file) { f.size = 1 })
			}, "d1 c1 e1 *a2 b2", "-^"),
			s.rowsThen(func() { files.Remove("d") }, "c1 e1 *a2 b2", "-^"),
			s.rowsThen(func() { files.Set([]file{{"y", 3}, {"x", 1}, {"z", 1}}) }, "x1 z1 y3", "-^"),
			// The order is theirs: nothing else gives them another.
			s.rowsThen(func() {
				files.SortFunc(byNameOf)
				files.Insert(0, file{"w", 9})
			}, "x1 z1 y3", "-^"),
		)
	})
	const kept = "these records are kept sorted: Put gives a record its place, and a click " +
		"on a column sorts them\n"
	equal(t, told, "Records.SortFunc: "+kept+"Records.Insert: "+kept)
}

func TestColumnsOfOtherTablesAndRecords(t *testing.T) {
	told := runSorted(t, func(s *sortedScene) []func() {
		files := s.files
		other := s.ui.TableColumn()
		others := nativane.NewRecords(s.ui, []file{{"y", 1}, {"x", 2}}, nameOf)
		return []func(){func() {
			s.keep()
			// Of no Table.
			files.KeepSorted(other, bySize)
			equal(t, s.names(), "abcd")
			equal(t, testsupport.Property(other.Handle(), "sort"), "Enum(SortOrder(None))")
			// Named again, it has the new order, and only learns it.
			files.KeepSorted(s.size, byNameOf)
			equal(t, s.names(), "abcd")
			// A column sorts the records that named it last.
			others.KeepSorted(s.name, byNameOf)
			equal(t, s.arrows(), "^-")
		}, func() { s.click(0) }, func() {
			equal(t, s.names(), "abcd")
			equal(t, others.All()[0].name, "y")
			// Without its column the order stays.
			s.table.Destroy()
			files.Put(file{"aa", 7})
			equal(t, s.names(), "aaabcd")
			files.KeepSorted(s.size, bySize)
			equal(t, s.names(), "aaabcd")
		}}
	})
	equal(t, strings.HasPrefix(told, "Records.KeepSorted: "), true)
	equal(t, strings.Count(told, "\n"), 1)
}

func TestAnOrderThatContradictsItselfLosesNothing(t *testing.T) {
	told := runSorted(t, func(s *sortedScene) []func() {
		turn := 0
		return []func(){func() {
			numbers := []float64{3, math.NaN(), 1, 2}
			s.files.KeepSorted(s.name, func(a, b file) int {
				turn = (turn*31 + 7) % 1009
				return turn%3 - 1
			})
			for n := range 100 {
				s.files.Put(file{strings.Repeat("e", n%20+1), int(numbers[n%3])})
			}
		}, func() { s.click(0) }, func() {
			equal(t, len(s.files.All()), 24)
		}}
	})
	equal(t, told, "")
}

func TestAnOrderThatPanicsChangesNothing(t *testing.T) {
	heard := 0
	told := runSorted(t, func(s *sortedScene) []func() {
		fails := false
		return []func(){func() {
			s.files.KeepSorted(s.name, byNameOf)
			s.files.KeepSorted(s.size, func(a, b file) int {
				if fails {
					panic("no size")
				}
				return bySize(a, b)
			})
			s.size.OnClick(func() { heard++ })
		}, func() {
			fails = true
			s.click(1)
		}, func() {
			equal(t, s.names(), "abcd")
			equal(t, s.arrows(), "^-")
		}}
	})
	equal(t, heard, 1)
	equal(t, strings.HasPrefix(told, "Records.KeepSorted: "), true)
}

func TestAWrongKeepSortedIsAnError(t *testing.T) {
	told := runSorted(t, func(s *sortedScene) []func() {
		return []func(){func() {
			s.files.KeepSorted(nativane.TableColumn{}, byNameOf)
			s.files.KeepSorted(s.name, nil)
			s.files.KeepSorted(s.name, func(a, b file) int {
				s.files.KeepSorted(s.size, bySize)
				return 0
			})
		}}
	})
	equal(t, strings.Count(told, "Records.KeepSorted: "), strings.Count(told, "\n"))
	equal(t, strings.Count(told, "\n") > 2, true)
}
