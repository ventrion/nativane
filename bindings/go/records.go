package nativane

/*
#include "bridge.h"
*/
import "C"

import (
	"fmt"
	"slices"
	"unicode/utf8"
)

// Who holds what: recordItems has the records and finds them by their keys. The
// Records that the application gets have these, the function that makes a key, and
// the number of the signal that tells of a change, which is released when nobody has
// them any more. What the library has for a Table is tableRows, and for a List listRows:
// the items and the function that makes a row. So records live as long as somebody has
// them, a signal is derived from them or a Table or a List shows them.

// mostRecords is what a Table or a List takes: MAX_RECORDS of the library.
const mostRecords = 100_000_000

const onlyComputes = "nothing can be changed while a signal, a text of a row or an order is computed"

// Records are many items of the application, each with a key, which a [Table] or a [List]
// shows. [NewRecords] makes them, and [TableRecords] or [ListRecords] shows them:
//
//	files := nativane.NewRecords(ui, readFolder(), func(f File) string { return f.Path })
//	count := nativane.MapRecords(files, func(files []File) string {
//		return fmt.Sprint(len(files), " files")
//	})
//
//	files.Update("src/main.rs", func(f *File) { f.Size = 12 })
//	files.SortFunc(func(a, b File) int { return cmp.Compare(a.Size, b.Size) })
//
// They read like a [State] with a slice. But a change copies and compares nothing
// except the record that it is about, and finds it by its key without a search. So
// 100,000 records are no more trouble than ten.
//
// The key is a text that belongs to one record alone and stays the same, such as a
// path or the number in a database. Two records with the same key are an error, and so
// is an empty key.
//
// The functions that make a key, the texts of a row or an order only compute: they
// change nothing, like that of [Map]. A change from there is an error, as it is on
// another goroutine than that of the application, and after its end, and so it is in the
// function that builds a row of a [List]. If such a function panics, the panic goes on
// through the method that was given it, and nothing has changed; that of the function for
// the rows of a Table or a List becomes an [Error].
//
// [Records.Insert] and [Records.Remove] move every record after the one they are about.
// So take many records out with one [Records.Set] of those that stay, and put many in
// in the same way.
type Records[T any] struct {
	app *application
	// 0 if they could not be made. That was reported, so what is done with them is not.
	id    C.nva_signal
	key   func(T) string
	items *recordItems[T]
}

// recordItems has the records in their order, each with its key.
type recordItems[T any] struct {
	all    []T
	keys   []string
	places map[string]int
	// The places before this one are right. Those of the records after it are at least
	// as large as this, and are set again when one of them is looked for. So many records
	// can come in at the front with little work for each.
	settled int
	// What the library has for each Table and List that shows them.
	shown []*shownRecords[T]
	// The calls of Update that are under way, the innermost last.
	updating []*update
	// The order in which they are kept, or nil.
	kept *sortedBy[T]
}

// update is a call of [Records.Update] whose function runs.
type update struct {
	key string
	// Whether the record was replaced meanwhile.
	isReplaced bool
}

func (i *recordItems[T]) find(key string) (place int, isThere bool) {
	place, isThere = i.places[key]
	if isThere && place >= i.settled {
		i.settle()
		place = i.places[key]
	}
	return place, isThere
}

// placeOf is find without a change of the places after the end, as other goroutines may read
// then too.
func (i *recordItems[T]) placeOf(key string, hasEnded bool) (place int, isThere bool) {
	if !hasEnded {
		return i.find(key)
	}
	place = slices.Index(i.keys, key)
	return place, place >= 0
}

func (i *recordItems[T]) settle() {
	for ; i.settled < len(i.keys); i.settled++ {
		i.places[i.keys[i.settled]] = i.settled
	}
}

func (i *recordItems[T]) insert(place int, record T, key string) {
	if place == len(i.all) && place == i.settled {
		i.settled++
	} else {
		i.settled = min(i.settled, place)
	}
	i.all = slices.Insert(i.all, place, record)
	i.keys = slices.Insert(i.keys, place, key)
	i.places[key] = place
}

func (i *recordItems[T]) remove(place int) {
	i.settled = min(i.settled, place)
	delete(i.places, i.keys[place])
	i.all = slices.Delete(i.all, place, place+1)
	i.keys = slices.Delete(i.keys, place, place+1)
}

// reorder puts at each place the record that was at the one that from has for it.
func (i *recordItems[T]) reorder(from []int) {
	all, keys := make([]T, len(from)), make([]string, len(from))
	for to, place := range from {
		all[to], keys[to] = i.all[place], i.keys[place]
	}
	i.all, i.keys, i.settled = all, keys, 0
}

func (i *recordItems[T]) hasReplaced(key string) {
	for _, one := range i.updating {
		one.isReplaced = one.isReplaced || one.key == key
	}
}

// NewRecords makes records of the elements of a slice, which it copies. The function
// returns the key of one, a text that no other one has and that stays the same:
//
//	files := nativane.NewRecords(ui, readFolder(), func(f File) string { return f.Path })
//
// It is a function and not a method of [UI], as [NewState] is.
func NewRecords[T any](ui UI, records []T, key func(record T) string) *Records[T] {
	made := &Records[T]{app: ui.app, key: key, items: &recordItems[T]{places: map[string]int{}}}
	if !ui.isUsable("nativane", "NewRecords") {
		made.app = nowhere
		return made
	}
	if key == nil {
		ui.app.complain(&call{"nativane", "NewRecords", here()}, nilFunction)
		return made
	}
	result := C.nativane_go_make(C.nativane_go_make_fn(C.nva_source_new), ui.app.id)
	if !ui.app.check(result, "nativane", "NewRecords") {
		return made
	}
	id := C.nva_signal(result.handle)
	releaseWhenUnused(made, ui.app, id)
	made.id = id
	if keys, places, wrong := made.keysOf(records); wrong == "" {
		made.replaceAll(slices.Clone(records), keys, places)
	} else {
		ui.app.report((&call{"nativane", "NewRecords", here()}).error(wrong))
	}
	return made
}

// MapRecords returns a signal whose value is function of all records, in their order.
// It is computed again after every change of one of them. For the rest it is like
// [Map]:
//
//	open := nativane.MapRecords(tasks, func(tasks []Task) int {
//		return len(tasks) - countDone(tasks)
//	})
//
// The slice is that of the records themselves, so the function must neither change nor
// keep it: slices.Clone makes a copy.
func MapRecords[T, R any](records *Records[T], function func(records []T) R) Signal[R] {
	from := call{"nativane", "MapRecords", here()}
	if records == nil || records.app == nil {
		return without[R](nil, &from, noRecords)
	}
	if function == nil {
		return without[R](records.app, &from, nilFunction)
	}
	items := records.items
	return derive(records.app, from, [2]C.nva_signal{records.id}, func(out *cell[R]) {
		// No more than what is there, so that append makes a copy.
		out.value, out.isThere = function(slices.Clip(items.all)), true
	})
}

// Get returns the record with this key, and whether there is one. On another goroutine
// than that of the application this is an error, and there is none. Once [App.Run] has
// returned, every goroutine may call it.
//
// In a function that computes a signal it is an error, as that would not follow the record:
// [Records.Selected] gives a signal of it. So is [Records.All], for which there is
// [MapRecords].
func (r *Records[T]) Get(key string) (record T, isThere bool) {
	if !r.isMade("Get") || r.id == 0 {
		return record, false
	}
	if r.app.hasEnded.Load() {
		if place, isThere := r.items.placeOf(key, true); isThere {
			return r.items.all[place], true
		}
		return record, false
	}
	if !r.app.check(C.nativane_go_refresh(r.id), "Records", "Get") {
		return record, false
	}
	r.app.reads(r.id, func() string { return noInput })
	if place, isThere := r.items.find(key); isThere {
		return r.items.all[place], true
	}
	return record, false
}

// All returns a copy of the slice of all records, in their order. On another goroutine
// than that of the application this is an error, and there are none. Once [App.Run] has
// returned, every goroutine may call it.
func (r *Records[T]) All() []T {
	if !r.isMade("All") || r.id == 0 {
		return nil
	}
	if !r.app.hasEnded.Load() {
		if !r.app.check(C.nativane_go_refresh(r.id), "Records", "All") {
			return nil
		}
		r.app.reads(r.id, func() string { return noInput })
	}
	return slices.Clone(r.items.all)
}

const noInput = "these records are read but are no input: name what Selected or MapRecords " +
	"makes of them with nativane.Combine"

// Selected returns a signal of the records with these keys, such as those that are selected
// in a [Table]. They are in the order of the records, and a key that no record has, as that
// of one that was removed, is left out. The signal follows both, and copies only these
// records:
//
//	title := nativane.Map(tasks.Selected(chosen), func(found []Task) string {
//		if len(found) == 0 {
//			return "Nothing is selected"
//		}
//		return found[0].Title
//	})
//
// Records are not compared, so it counts as changed with every change of a record, unless
// none is selected.
func (r *Records[T]) Selected(keys Signal[[]string]) Signal[[]T] {
	from := call{"Records", "Selected", here()}
	if r == nil || r.app == nil {
		return without[[]T](nil, &from, noRecords)
	}
	chosen := coreOf(keys)
	if chosen == nil {
		return without[[]T](r.app, &from, nilSignal)
	}
	app, items, wanted := r.app, r.items, chosen.cell
	return deriveComparing(app, from, [2]C.nva_signal{r.id, chosen.id}, func(out *cell[[]T]) {
		if !wanted.isThere {
			return
		}
		var places []int
		for _, key := range wanted.value {
			if place, isThere := items.placeOf(key, app.hasEnded.Load()); isThere {
				places = append(places, place)
			}
		}
		slices.Sort(places)
		for _, place := range slices.Compact(places) {
			out.value = append(out.value, items.all[place])
		}
		out.isThere = true
	}, func(old, next []T) bool { return len(old) == 0 && len(next) == 0 })
}

// Put puts a record in the place of the one with the same key, or after all others if
// there is none.
func (r *Records[T]) Put(record T) {
	if !r.isChangeable("Put") {
		return
	}
	key, wrong := r.keyOf(record)
	place, isThere := r.items.find(key)
	if wrong == "" && !isThere {
		wrong = checkNumber(len(r.items.all) + 1)
	}
	if wrong != "" {
		r.complain("Put", wrong)
		return
	}
	to := len(r.items.all)
	if isThere {
		to = r.targetOf(place, record)
	} else if kept := r.items.kept; kept != nil {
		r.app.compute(func() { to = kept.placeOfNew(r.items.all, record) })
	}
	if !r.announce("Put") {
		return
	}
	if isThere {
		r.replace("Put", place, to, record)
	} else {
		r.items.insert(to, record, key)
		r.tell("Put", everywhere)
	}
}

// Insert puts another record in, so that it is at index afterwards, counted from 0.
//
// It is an error, which changes nothing, if there is one with the same key, if index
// is past the end, or if the records are kept sorted.
func (r *Records[T]) Insert(index int, record T) {
	if !r.isChangeable("Insert") {
		return
	}
	if r.items.kept != nil {
		r.complain("Insert", keptSorted)
		return
	}
	key, wrong := r.keyOf(record)
	count := len(r.items.all)
	if wrong == "" {
		if _, isThere := r.items.find(key); isThere {
			wrong = equalKeys(key)
		} else if index < 0 || index > count {
			wrong = fmt.Sprintf("there is no record %d, counted from 0, among %d", index, count)
		} else {
			wrong = checkNumber(count + 1)
		}
	}
	if wrong != "" {
		r.complain("Insert", wrong)
	} else if r.announce("Insert") {
		r.items.insert(index, record, key)
		r.tell("Insert", everywhere)
	}
}

// Update changes the record with this key: change gets a pointer to a copy, which then
// takes its place. It returns whether there was one; change does not run if not. It does
// nothing either if change itself removes the record.
//
//	files.Update("src/main.rs", func(f *File) { f.Size = 12 })
//
// The key has to stay the same. Another one is an error, which changes nothing. So is a
// record that was replaced meanwhile, as by an Update of the same one within change: the
// copy would take that change away.
func (r *Records[T]) Update(key string, change func(record *T)) bool {
	if !r.isChangeable("Update") {
		return false
	}
	place, isThere := r.items.find(key)
	if change == nil {
		r.complain("Update", nilFunction)
		return isThere
	}
	if !isThere {
		return false
	}
	record, isReplaced := r.changed(place, change)
	to, wrong := r.keyOf(record)
	if to != key {
		wrong = fmt.Sprintf("the key of a record cannot change from %q to %q, put another record in",
			key, to)
	}
	if wrong != "" {
		r.complain("Update", wrong)
		return true
	}
	place, isThere = r.items.find(key)
	if !isThere {
		return true
	}
	if isReplaced {
		r.complain("Update", fmt.Sprintf("the record %q was replaced while Update changed a copy "+
			"of it: make all of the change in one Update", key))
		return true
	}
	if to := r.targetOf(place, record); r.announce("Update") {
		r.replace("Update", place, to, record)
	}
	return true
}

// changed is a copy of a record with a change, and whether the record was replaced
// meanwhile.
func (r *Records[T]) changed(place int, change func(*T)) (record T, isReplaced bool) {
	items := r.items
	record = items.all[place]
	own := &update{key: items.keys[place]}
	depth := len(items.updating)
	items.updating = append(items.updating, own)
	// Also after a panic.
	defer func() { items.updating = items.updating[:depth] }()
	change(&record)
	return record, own.isReplaced
}

// Remove takes the record with this key out, and returns whether there was one.
func (r *Records[T]) Remove(key string) bool {
	if !r.isChangeable("Remove") {
		return false
	}
	place, isThere := r.items.find(key)
	if isThere && r.announce("Remove") {
		r.items.remove(place)
		r.items.hasReplaced(key)
		r.tell("Remove", everywhere)
	}
	return isThere
}

// SortFunc sorts the records as compare says, which returns a negative number if a comes
// before b, a positive one if it comes after b, and 0 if they are equal. These keep their
// order, as in [slices.SortStableFunc]:
//
//	files.SortFunc(func(a, b File) int { return cmp.Compare(a.Name, b.Name) })
//
// Records that come later are not sorted in: [Records.KeepSorted] does that. For records
// that it keeps sorted this is an error.
func (r *Records[T]) SortFunc(compare func(a, b T) int) {
	if !r.isChangeable("SortFunc") {
		return
	}
	if r.items.kept != nil {
		r.complain("SortFunc", keptSorted)
		return
	}
	if compare == nil {
		r.complain("SortFunc", nilFunction)
		return
	}
	all := r.items.all
	places := make([]int, len(all))
	for place := range places {
		places[place] = place
	}
	r.app.compute(func() {
		slices.SortStableFunc(places, func(a, b int) int { return compare(all[a], all[b]) })
	})
	if !slices.IsSorted(places) && r.announce("SortFunc") {
		r.items.reorder(places)
		r.tell("SortFunc", everywhere)
	}
}

// Set replaces all records by the elements of a slice, which it copies. Two with the same
// key are an error, which changes nothing.
//
// A List keeps the rows of the keys that stay. A Table keeps its position by number, and
// shows those as selected whose key is selected.
func (r *Records[T]) Set(records []T) {
	if !r.isChangeable("Set") {
		return
	}
	keys, places, wrong := r.keysOf(records)
	if wrong != "" {
		r.complain("Set", wrong)
		return
	}
	all := slices.Clone(records)
	if kept := r.items.kept; kept != nil {
		var order []int
		r.app.compute(func() { order = kept.placesOf(all) })
		sorted, sortedKeys := make([]T, len(all)), make([]string, len(all))
		for to, place := range order {
			sorted[to], sortedKeys[to] = all[place], keys[place]
			places[keys[place]] = to
		}
		all, keys = sorted, sortedKeys
	}
	if r.announce("Set") {
		r.replaceAll(all, keys, places)
		for _, one := range r.items.updating {
			one.isReplaced = true
		}
		r.tell("Set", everywhere)
	}
}

// Handle is the signal in the library that tells of a change, for tools and tests that
// work below this API. It is 0 if it could not be made, which is an error of its own.
func (r *Records[T]) Handle() uint64 {
	if r == nil {
		return 0
	}
	return uint64(r.id)
}

const noRecords = "there are no records: make them with nativane.NewRecords"

// isMade is false for a nil pointer and for Records that NewRecords has not made.
func (r *Records[T]) isMade(method string) bool {
	if r != nil && r.app != nil {
		return true
	}
	(*application)(nil).complain(&call{"Records", method, here()}, noRecords)
	return false
}

// isChangeable is asked before anything of them is looked at, which another goroutine must
// not do.
func (r *Records[T]) isChangeable(method string) bool {
	return r.isMade(method) && r.id != 0 &&
		r.app.check(C.nativane_go_refresh(r.id), "Records", method) &&
		!r.app.isComputing("Records", method)
}

func (r *Records[T]) complain(method, message string) {
	r.app.report((&call{"Records", method, here()}).error(message))
}

// keyOf is the key of a record, and what is wrong with it.
func (r *Records[T]) keyOf(record T) (key, wrong string) {
	r.app.compute(func() { key = r.key(record) })
	return key, checkKey(key)
}

// keysOf are the keys of some records and their places among them, and what is wrong.
func (r *Records[T]) keysOf(records []T) (keys []string, places map[string]int, wrong string) {
	if wrong := checkNumber(len(records)); wrong != "" {
		return nil, nil, wrong
	}
	keys, places = make([]string, len(records)), make(map[string]int, len(records))
	r.app.compute(func() {
		for place, record := range records {
			keys[place] = r.key(record)
		}
	})
	for place, key := range keys {
		if wrong := checkKey(key); wrong != "" {
			return nil, nil, wrong
		}
		if _, isThere := places[key]; isThere {
			return nil, nil, equalKeys(key)
		}
		places[key] = place
	}
	return keys, places, ""
}

func (r *Records[T]) replaceAll(all []T, keys []string, places map[string]int) {
	i := r.items
	i.all, i.keys, i.places, i.settled = all, keys, places, len(keys)
}

func checkKey(key string) (wrong string) {
	switch {
	case key == "":
		return "the key of a record cannot be empty"
	case !utf8.ValidString(key):
		return fmt.Sprintf("the key of a record has to be UTF-8, not %q", key)
	}
	return ""
}

func checkNumber(count int) (wrong string) {
	if count > mostRecords {
		return fmt.Sprintf("a Table or List takes at most %d records, not %d", mostRecords, count)
	}
	return ""
}

func equalKeys(key string) string { return fmt.Sprintf("two records have the key %q", key) }

// announce says that they are about to change, and whether they may. The library runs
// nothing of the application in here or in the calls of tell, and asks in the next turn.
func (r *Records[T]) announce(method string) bool {
	return r.app.check(C.nativane_go_source_changed(r.id), "Records", method)
}

// everywhere stands for all places.
const everywhere = -1

// tell tells the Tables and Lists that the record at this place has changed, or everywhere:
// that there are other records or that their order has changed.
func (r *Records[T]) tell(method string, place int) {
	for _, one := range r.items.shown {
		var result C.nativane_go_result
		if place == everywhere {
			result = C.nativane_go_reset_records(one.id, C.size_t(len(r.items.all)))
		} else {
			result = C.nativane_go_update_record(one.id, C.size_t(place))
		}
		r.app.check(result, "Records", method)
	}
}

// TableRecords shows records in a [Table], each as a row, in place of those that it has,
// and returns the Table. The function returns the texts of one, one for each column.
// Selection and position stay.
//
//	table := ui.Table().Children(
//		ui.TableColumn().Text("Name").Grow(1),
//		ui.TableColumn().Text("Size").Width(90),
//	)
//	nativane.TableRecords(table, files, func(f File) []string {
//		return []string{f.Name, fmt.Sprint(f.Size, " kB")}
//	})
//
// The function runs for the rows in view and some around them, and again when a record has
// changed. It only computes. If it uses anything else, such as a unit that the user can
// choose, call TableRecords again when that changes.
//
// If it panics, or returns another number of texts, the handler of [App.OnError] learns of
// it, and the rows that were asked for together stay empty until something changes.
func TableRecords[T any](table Table, records *Records[T], row func(record T) []string) Table {
	const of, method = "nativane", "TableRecords"
	from := call{of, method, here()}
	if isOpen(table.node, from, records, row == nil) {
		rows := &tableRows[T]{shownRecords[T]{callback{call: from, app: table.app}, table.id, records.items}, row}
		result := C.nativane_go_set_records(table.id, C.size_t(len(records.items.all)), newHandle(rows))
		if table.app.check(result, of, method) {
			records.items.shown = append(records.items.shown, &rows.shownRecords)
		}
	}
	return table
}

// ListRecords shows records in a [List], each as a row of nodes, in place of those that it
// has, and returns the List. The function builds the row of one and returns its node,
// which may have others in it:
//
//	list := ui.List()
//	nativane.ListRecords(list, tasks, func(task nativane.Signal[Task]) nativane.Child {
//		return ui.Checkbox().
//			BindText(nativane.Map(task, func(t Task) string { return t.Title })).
//			BindChecked(nativane.Map(task, func(t Task) bool { return t.IsDone })).
//			OnChange(func(isDone bool) {
//				tasks.Update(task.Get().Key, func(t *Task) { t.IsDone = isDone })
//			})
//	})
//
// The function runs for the rows in view and some around them. It gets a signal with the
// record of the row, which changes with the record, so bind the properties to it, and read
// it with Get in the handlers. It runs once each time a row is built, also again for one
// that comes back after scrolling, and changes nothing: [NewState], setting a state and
// changing records are errors within it. What it makes, such as nodes,
// signals and handlers with all that they capture, goes with the row. A row keeps its nodes
// while its record stays, also when the records are sorted.
//
// If it panics, or returns no node, the handler of [App.OnError] learns of it, and the row
// stays empty.
func ListRecords[T any](list List, records *Records[T], row func(record Signal[T]) Child) List {
	const of, method = "nativane", "ListRecords"
	from := call{of, method, here()}
	if isOpen(list.node, from, records, row == nil) {
		rows := &listRows[T]{shownRecords[T]{callback{call: from, app: list.app}, list.id, records.items}, row}
		result := C.nativane_go_set_list_records(list.id, C.size_t(len(records.items.all)), newHandle(rows))
		if list.app.check(result, of, method) {
			records.items.shown = append(records.items.shown, &rows.shownRecords)
		}
	}
	return list
}

// isOpen says whether the node of a Table or a List can show these records, and reports the
// error if not, unless they could not be made, which was reported.
func isOpen[T any](in node, from call, records *Records[T], isMissing bool) bool {
	if !in.isUsable(from.of, from.method) {
		return false
	}
	switch {
	case records == nil || records.app == nil:
		in.app.complain(&from, noRecords)
	case isMissing:
		in.app.complain(&from, nilFunction)
	case records.app != in.app && records.app != nowhere:
		in.app.complain(&from, differentApplications)
	case records.id != 0:
		// The items are not to be looked at on another goroutine.
		return in.app.check(C.nativane_go_app_check(in.app.id), from.of, from.method)
	}
	return false
}

// shownRecords is what the library asks a Table or a List for about its records.
type shownRecords[T any] struct {
	callback
	id    C.nva_node
	items *recordItems[T]
}

// tableRows is what the library asks for the rows of a Table.
type tableRows[T any] struct {
	shownRecords[T]
	texts func(T) []string
}

// listRows is what the library asks for the rows of a List.
type listRows[T any] struct {
	shownRecords[T]
	build func(Signal[T]) Child
}

// rowSource is a shownRecords for records of any type.
type rowSource interface {
	keys(first, count int, out C.nva_value)
	find(key string) (place int, isThere bool)
	released()
}

type tableSource interface {
	cells(first, count, columns int, out C.nva_value)
}

type listSource interface {
	row(place int, record C.nva_signal, list C.nva_node)
}

const differentApplications = "the signals or nodes belong to different applications"

// row builds the row of the record at place, or has the library destroy what was made and
// tell the application why.
func (l *listRows[T]) row(place int, record C.nva_signal, list C.nva_node) {
	items, key := l.items, l.items.keys[place]
	l.app.whileComputed(func() { l.fill(key, items, record, list) })
}

func (l *listRows[T]) fill(key string, items *recordItems[T], record C.nva_signal,
	list C.nva_node,
) {
	l.guard(func() {
		// A record that is put again may have been changed in place, so it counts as
		// changed each time. Once it is gone, the signal keeps what it had.
		follows := deriveComparing(l.app, l.call, [2]C.nva_signal{record}, func(out *cell[T]) {
			if place, isThere := items.find(key); isThere {
				out.value, out.isThere = items.all[place], true
			}
		}, func(T, T) bool { return false })
		made := nodeOf(l.build(follows))
		switch {
		case made.app == nil:
			l.fail(l.error("the function has returned no node"))
		case made.app != l.app && made.app != nowhere:
			l.fail(l.error(differentApplications))
		// One without a number could not be made, which was reported.
		case made.id != 0:
			if result := C.nativane_go_append(list, made.id); result.status < 0 {
				l.fail(l.error(message(result)))
			}
		}
	})
}

func (t *tableRows[T]) cells(first, count, columns int, out C.nva_value) {
	t.app.whileComputed(func() { t.fill(first, count, columns, out) })
}

func (t *tableRows[T]) fill(first, count, columns int, out C.nva_value) {
	texts := make([]string, 0, count*columns)
	wrong := ""
	isMade := false
	t.app.compute(func() {
		t.guard(func() {
			for place, record := range t.items.all[first : first+count] {
				row := t.texts(record)
				if len(row) != columns {
					wrong = fmt.Sprintf("the function has to return a text for each column, of which "+
						"there are %d, not %d as for the record %q", columns, len(row),
						t.items.keys[first+place])
					return
				}
				texts = append(texts, row...)
			}
			isMade = true
		})
	})
	if wrong != "" {
		t.fail(t.error(wrong))
	} else if isMade {
		t.pass(texts, out)
	}
}

func (t *shownRecords[T]) keys(first, count int, out C.nva_value) {
	last := min(first+count, len(t.items.keys))
	t.app.whileComputed(func() { t.pass(t.items.keys[min(first, last):last], out) })
}

func (t *shownRecords[T]) pass(texts []string, out C.nva_value) {
	if result := passStrings(out, texts); result.status < 0 {
		t.app.reportResult(result, &t.call)
	}
}

func (t *shownRecords[T]) find(key string) (place int, isThere bool) { return t.items.find(key) }

func (t *shownRecords[T]) released() {
	t.items.shown = slices.DeleteFunc(t.items.shown, func(one *shownRecords[T]) bool { return one == t })
}
