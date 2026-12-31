package nativane

/*
#include "bridge.h"
*/
import "C"

import (
	"slices"
	"sort"
)

// A columnClick is what a click on a TableColumn does: first records are sorted, then
// the application hears of it. The library has one callback for both.
type columnClick struct {
	// What the application has set.
	heard *callback
	// Of the records that named the column last, which are told by their signal.
	sort  *callback
	sorts C.nva_signal
}

func (c *columnClick) run() {
	// Each by itself, so that a panic of one is told with its call.
	for _, one := range [2]*callback{c.sort, c.heard} {
		if one != nil {
			one.guard(one.run.(func()))
		}
	}
}

// columnClick is that of this TableColumn, or nil if the library has refused it.
func (app *application) columnClick(column C.nva_node, from call) *columnClick {
	if click := app.columns[column]; click != nil {
		return click
	}
	click := &columnClick{}
	handler := &callback{call: from, app: app, run: click.run}
	handler.forget = func() { delete(app.columns, column) }
	result := C.nativane_go_on_event(C.nativane_go_event_fn(C.nva_table_column_on_click), column,
		newHandle(handler))
	if !app.check(result, from.of, from.method) {
		return nil
	}
	if app.columns == nil {
		app.columns = map[C.nva_node]*columnClick{}
	}
	app.columns[column] = click
	return click
}

// setArrow sets the Sort of a column. The result says whether it could, which it cannot
// for one that is gone.
func setArrow(column C.nva_node, value SortOrder) C.nativane_go_result {
	return C.nativane_go_set_enum(C.nativane_go_enum_fn(C.nva_table_column_set_sort), column,
		C.int32_t(value))
}

// sortedBy is the order in which records are kept.
type sortedBy[T any] struct {
	// That which was named or clicked for it. The order stays without it.
	column     C.nva_node
	compare    func(a, b T) int
	isReversed bool
}

// less says whether a has to come before b.
func (s *sortedBy[T]) less(a, b T) bool {
	if s.isReversed {
		// Turned round, so that equal ones stay equal.
		a, b = b, a
	}
	return s.compare(a, b) < 0
}

// placesOf are the places of the records in this order, equal ones as they are.
func (s *sortedBy[T]) placesOf(all []T) []int {
	places := make([]int, len(all))
	for place := range places {
		places[place] = place
	}
	slices.SortStableFunc(places, func(a, b int) int {
		first, second := all[a], all[b]
		if s.isReversed {
			first, second = second, first
		}
		return s.compare(first, second)
	})
	return places
}

// placeOfNew is after the records that are equal to it.
func (s *sortedBy[T]) placeOfNew(all []T, record T) int {
	return sort.Search(len(all), func(i int) bool { return s.less(record, all[i]) })
}

// placeOfChanged is where the record at place belongs when it is record: no further than
// it has to go.
func (s *sortedBy[T]) placeOfChanged(all []T, place int, record T) int {
	switch {
	case place > 0 && s.less(record, all[place-1]):
		return s.placeOfNew(all[:place], record)
	case place+1 < len(all) && s.less(all[place+1], record):
		after := all[place+1:]
		return place + sort.Search(len(after), func(i int) bool { return !s.less(after[i], record) })
	}
	return place
}

// KeepSorted has a click on the header of column sort the records as compare says, and
// keeps them sorted. Call it once for each column:
//
//	files.KeepSorted(byName, func(a, b File) int { return cmp.Compare(a.Name, b.Name) })
//	files.KeepSorted(bySize, func(a, b File) int { return cmp.Compare(a.Size, b.Size) })
//
// The first column named sorts at the start. A click on another one sorts by that, a
// second click on the same one reverses the order, and the arrow of the column shows it.
// The OnClick of the column runs after that. Records that are equal keep their order, also
// when it is reversed.
//
// A record that Put, Update or Set gives goes to its place; the selection stays with it.
// So SortFunc and Insert are errors from now on. A record that may stay where it is
// stays, at the cost of two comparisons; one that has to move costs a search and moves
// those between. A record that was changed in place, as through a pointer, is to be put
// before the next one is changed. compare only computes, and may be called at any change.
//
// The column may be that of any Table, or of none yet; a click on it sorts these records.
// They have one order, and only the column that gave it has an arrow. Named again, a
// column has the new order. A column sorts one set of records, that which named it last.
// Without its column an order stays.
func (r *Records[T]) KeepSorted(column TableColumn, compare func(a, b T) int) {
	if !r.isChangeable("KeepSorted") {
		return
	}
	var wrong string
	switch {
	case column.app == nil:
		wrong = "there is no column: make one with UI.TableColumn"
	case column.app != r.app && column.id != 0:
		wrong = differentApplications
	case compare == nil:
		wrong = nilFunction
	}
	if wrong != "" {
		r.complain("KeepSorted", wrong)
		return
	}
	if column.id == 0 {
		return
	}
	from := call{"Records", "KeepSorted", here()}
	id, kept := column.id, r.items.kept
	if kept == nil || kept.column == id {
		if !r.sortFrom(id, compare, kept != nil && kept.isReversed) {
			return
		}
	} else if !r.app.check(setArrow(id, SortOrderNone), "Records", "KeepSorted") {
		return
	}
	if click := r.app.columnClick(id, from); click != nil {
		clicked := func() {
			if !r.isChangeable("KeepSorted") {
				return
			}
			kept := r.items.kept
			r.sortFrom(id, compare, kept != nil && kept.column == id && !kept.isReversed)
		}
		click.sort, click.sorts = &callback{call: from, app: r.app, run: clicked}, r.id
	}
}

// sortFrom sorts by compare from now on, and has the arrow on the column. It returns
// whether it could.
func (r *Records[T]) sortFrom(column C.nva_node, compare func(a, b T) int, isReversed bool) bool {
	kept := &sortedBy[T]{column, compare, isReversed}
	var places []int
	r.app.compute(func() { places = kept.placesOf(r.items.all) })
	arrow := SortOrderAscending
	if isReversed {
		arrow = SortOrderDescending
	}
	// Before anything changes, as the column may be gone.
	if !r.app.check(setArrow(column, arrow), "Records", "KeepSorted") || !r.announce("KeepSorted") {
		return false
	}
	old := r.items.kept
	r.items.kept = kept
	if !slices.IsSorted(places) {
		r.items.reorder(places)
	}
	r.tell("KeepSorted", everywhere)
	if old != nil && old.column != column {
		if click := r.app.columns[old.column]; click != nil && click.sorts == r.id {
			// Fails if that column is gone, which is no matter.
			setArrow(old.column, SortOrderNone)
		}
	}
	return true
}

const keptSorted = "these records are kept sorted: Put gives a record its place, and a " +
	"click on a column sorts them"

// targetOf is where a record that replaces the one at place belongs.
func (r *Records[T]) targetOf(place int, record T) int {
	if kept := r.items.kept; kept != nil {
		r.app.compute(func() { place = kept.placeOfChanged(r.items.all, place, record) })
	}
	return place
}

// replace puts a record where the one at place is, or at to.
func (r *Records[T]) replace(method string, place, to int, record T) {
	i := r.items
	key := i.keys[place]
	if to < place {
		copy(i.all[to+1:], i.all[to:place])
		copy(i.keys[to+1:], i.keys[to:place])
	} else {
		copy(i.all[place:], i.all[place+1:to+1])
		copy(i.keys[place:], i.keys[place+1:to+1])
	}
	i.all[to], i.keys[to] = record, key
	i.hasReplaced(key)
	if to == place {
		r.tell(method, place)
		return
	}
	i.settled = min(i.settled, place, to)
	r.tell(method, everywhere)
}
