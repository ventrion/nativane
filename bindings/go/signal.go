package nativane

/*
#include "bridge.h"
*/
import "C"

import (
	"reflect"
	"runtime"
	"strings"
)

// The library orders the updates, and the values live here. Three objects, so
// that nothing keeps itself alive through the library: a cell has a value and
// nothing else; the signal that the application gets has the cell and the number
// of the signal, which is released when nobody has the signal any more; and what
// computes a signal holds the cells that it reads and the one that it writes.

// A Signal is a value that changes over time, to be read and to be followed by
// properties: a [State], or what [Map] and [Combine] derive from one.
//
// It lives as long as the application can reach it, or another signal or a
// property needs it. It does not keep the application alive.
type Signal[T any] interface {
	// Get returns the present value, also right after a state that it depends on
	// was set. Once [App.Run] has returned, every goroutine may call it, and it is
	// the last value that was computed.
	//
	// Before that, on another goroutine than that of the application, this is an
	// error, and returns the zero value. So it does for a signal that could not be computed,
	// because the function given to [Map] or [Combine] has panicked when it was
	// called first, for example.
	//
	// In a function that computes another signal it is an error, unless this one is an
	// input of that: [Map] says more.
	Get() T

	core() *signal[T]
}

const nilSignal = "the signal is nil"

// cell is the place for a value. It is empty only if the function that computes
// the value has panicked the first time, or was not allowed to run.
type cell[T any] struct {
	value   T
	isThere bool
	// How often the value has been another one, for what has to know whether it has
	// seen the present one.
	version uint64
}

type signal[T any] struct {
	app *application
	// 0 if it could not be made. That was reported, so what is done with it is
	// not.
	id   C.nva_signal
	cell *cell[T]
	// For errors: "Signal" or "State".
	of string
}

// releaseWhenUnused has a signal released once the application cannot reach
// owner, which holds it.
func releaseWhenUnused[O any](owner *O, app *application, id C.nva_signal) {
	if id != 0 {
		runtime.AddCleanup(owner, app.release, id)
	}
}

// coreOf is what is behind a signal, and nil for a nil one.
func coreOf[T any](of Signal[T]) *signal[T] {
	if of == nil {
		return nil
	}
	return of.core()
}

func (s *signal[T]) core() *signal[T] { return s }

func (s *signal[T]) Get() T {
	if s.isReadable() {
		if s.id != 0 && !s.app.hasEnded.Load() {
			// The text is built only when somebody is told.
			s.app.reads(s.id, func() string {
				return "this " + strings.ToLower(s.of) +
					" is read but is no input: name it with nativane.Combine"
			})
		}
		return s.cell.value
	}
	var zero T
	return zero
}

// isReadable brings the value up to date. It is false on another goroutine, where
// that of the application may be replacing the value at any moment.
func (s *signal[T]) isReadable() bool {
	if s.id == 0 || s.app.hasEnded.Load() {
		return true
	}
	result := C.nativane_go_refresh(s.id)
	return s.app.check(result, s.of, "Get") || !isElsewhere(result)
}

// isElsewhere says that a call was refused because of its goroutine, perhaps
// while the application was ending on its own.
func isElsewhere(result C.nativane_go_result) bool {
	return result.status == C.NVA_ERROR_THREAD || result.status == C.NVA_ERROR_ENDED
}

// A State is a signal whose value the application sets. [NewState] makes it.
//
// Setting a value that is equal to the present one does nothing. A value that
// cannot be compared, such as a slice or a map, counts as another one each time.
// A pointer is equal to itself, so changing what it points to and setting it
// again shows nothing: set another pointer, or keep the value itself.
type State[T any] struct {
	signal signal[T]
}

// NewState makes a value that changes over time. A property that is given the
// state, or a signal derived from it, follows it.
//
//	count := nativane.NewState(ui, 0)
//	width := nativane.NewState[nativane.Length](ui, 200)
//	second := nativane.NewState[*nativane.Window](ui, nil)
//
// It is a function and not a method of [UI], because a method in Go has no type
// parameters of its own before Go 1.27.
func NewState[T any](ui UI, value T) *State[T] {
	state := &State[T]{signal[T]{
		app: ui.app, cell: &cell[T]{value: value, isThere: true}, of: "State",
	}}
	if !ui.isUsable("nativane", "NewState") {
		state.signal.app = nowhere
		return state
	}
	result := C.nativane_go_make(C.nativane_go_make_fn(C.nva_source_new), ui.app.id)
	if ui.app.check(result, "nativane", "NewState") {
		state.signal.id = C.nva_signal(result.handle)
		releaseWhenUnused(state, ui.app, state.signal.id)
	}
	return state
}

func (s *State[T]) core() *signal[T] {
	if s == nil {
		return nil
	}
	return &s.signal
}

// Get returns the present value. It is like [Signal.Get], also on another
// goroutine and after the end.
func (s *State[T]) Get() T {
	if s.isMade("Get") {
		return s.signal.Get()
	}
	var zero T
	return zero
}

// Set changes the value. Properties follow in the next turn. It is an error,
// which changes nothing, on another goroutine than that of the application, after
// its end, and inside a function given to [Map] or [Combine].
func (s *State[T]) Set(value T) {
	if s.isChangeable("Set") {
		s.store(value, "Set")
	}
}

// Update sets what change returns for the present value:
//
//	count.Update(func(n int) int { return n + 1 })
//
// Where [State.Set] is an error, change does not run.
func (s *State[T]) Update(change func(value T) T) {
	if !s.isChangeable("Update") {
		return
	}
	if change == nil {
		s.signal.app.complain(&call{"State", "Update", here()}, nilFunction)
		return
	}
	s.store(change(s.signal.cell.value), "Update")
}

// Handle is the signal in the library, for tools and tests that work below this
// API. It is 0 if the state could not be made, which is an error of its own.
func (s *State[T]) Handle() uint64 {
	if s == nil {
		return 0
	}
	return uint64(s.signal.id)
}

// isMade is false for a nil pointer and a State that NewState has not made.
func (s *State[T]) isMade(method string) bool {
	if s != nil && s.signal.app != nil {
		return true
	}
	(*application)(nil).complain(&call{"State", method, here()},
		"there is no state: make one with nativane.NewState")
	return false
}

// isChangeable is asked before the value is looked at, which another goroutine
// must not do.
func (s *State[T]) isChangeable(method string) bool {
	return s.isMade(method) && s.signal.id != 0 &&
		s.signal.app.check(C.nativane_go_refresh(s.signal.id), "State", method) &&
		!s.signal.app.isComputing("State", method)
}

func (s *State[T]) store(value T, method string) {
	if isSame(s.signal.cell.value, value) {
		return
	}
	// Nothing runs inside this call, so the value may be stored after it.
	if s.signal.app.check(C.nativane_go_source_changed(s.signal.id), "State", method) {
		s.signal.cell.value = value
		s.signal.cell.version++
	}
}

// isSame is false for values that cannot be compared. An interface in a value may
// hold one of these although the type of the value can be compared.
func isSame[T any](a, b T) (same bool) {
	if !reflect.TypeFor[T]().Comparable() {
		return false
	}
	defer func() {
		if recover() != nil {
			same = false
		}
	}()
	return any(a) == any(b)
}

// Map returns a signal whose value is function of that of input. The function
// only computes: it must not set a state.
//
//	text := nativane.Map(count, func(n int) string { return fmt.Sprint("Count: ", n) })
//
// It runs again when the input has changed, and only then. So it is an error if it reads
// another state, signal or [Records] with Get: the signal would keep an old value. Name
// each with [Combine]:
//
//	share := nativane.Combine(nativane.Combine(amount, people, each), tip, withTip)
//
// The library holds the function for as long as the signal lives. So if it
// captures what holds the signal, such as a struct whose field gets the result,
// both stay until the application ends, and the function runs on each change:
// copy what it needs into a variable of its own, and capture that.
//
// On another goroutine than that of the application this is an error, the
// function does not run, and the signal has no value.
func Map[A, B any](input Signal[A], function func(A) B) Signal[B] {
	from := call{"nativane", "Map", here()}
	a := coreOf(input)
	if a == nil {
		return without[B](nil, &from, nilSignal)
	}
	if function == nil {
		return without[B](a.app, &from, nilFunction)
	}
	in := a.cell
	return derive(a.app, from, [2]C.nva_signal{a.id}, func(out *cell[B]) {
		if in.isThere {
			out.value, out.isThere = function(in.value), true
		}
	})
}

// Combine returns a signal whose value is function of those of two others, which
// must belong to the same application. For the rest it is like [Map].
//
//	isComplete := nativane.Combine(name, isAccepted, func(name string, isAccepted bool) bool {
//		return name != "" && isAccepted
//	})
func Combine[A, B, R any](first Signal[A], second Signal[B], function func(A, B) R) Signal[R] {
	from := call{"nativane", "Combine", here()}
	a, b := coreOf(first), coreOf(second)
	if a == nil || b == nil {
		var app *application
		if a != nil {
			app = a.app
		} else if b != nil {
			app = b.app
		}
		return without[R](app, &from, nilSignal)
	}
	if function == nil {
		return without[R](a.app, &from, nilFunction)
	}
	one, two := a.cell, b.cell
	return derive(a.app, from, [2]C.nva_signal{a.id, b.id}, func(out *cell[R]) {
		if one.isThere && two.isThere {
			out.value, out.isThere = function(one.value, two.value), true
		}
	})
}

const nilFunction = "the function is nil"

// without is a signal that has no value and never gets one, for this reason.
func without[T any](app *application, from *call, reason string) Signal[T] {
	app.complain(from, reason)
	return &signal[T]{app: nowhere, cell: &cell[T]{}, of: "Signal"}
}

// derive makes a signal that is computed from inputs. Those that are 0 never
// change. The function leaves the cell that it gets empty if an input is.
func derive[T any](app *application, from call, inputs [2]C.nva_signal, compute func(*cell[T]),
) Signal[T] {
	return deriveComparing(app, from, inputs, compute, isSame[T])
}

// deriveComparing is derive with a say about which new value leaves things as they are.
func deriveComparing[T any](app *application, from call, inputs [2]C.nva_signal,
	compute func(*cell[T]), isSame func(old, new T) bool,
) Signal[T] {
	output := &cell[T]{}
	made := &signal[T]{app: app, cell: output, of: "Signal"}
	hasRun := false
	function := &signalFunction{call: from, inputs: inputs}
	run := func() bool {
		hasRun = true
		var next cell[T]
		app.following(function, func() { compute(&next) })
		if !next.isThere || output.isThere && isSame(output.value, next.value) {
			return false
		}
		next.version = output.version + 1
		*output = next
		return true
	}
	if app == nowhere {
		// Its input was made without an application, and has its value for good.
		if failed := from.try(func() { run() }); failed != nil {
			printError(failed)
		}
		return made
	}
	callback := &callback{call: from, app: app, run: run}
	result := C.nativane_go_derived_new(app.id, inputs[0], inputs[1], newHandle(callback))
	if result.status >= 0 {
		made.id = C.nva_signal(result.handle)
		releaseWhenUnused(made, app, made.id)
		return made
	}
	// It was refused before it was computed, so it gets the value that it would
	// have now, unless this goroutine must not look at the inputs, or run functions
	// of the application.
	isMissing := !hasRun && isHere(app, result, inputs)
	isTold := result.is_told != 0
	app.reportResult(result, &from)
	if isMissing {
		var failed *Error
		compute := func() { failed = from.try(func() { run() }) }
		if app.hasEnded.Load() {
			// Any goroutine may be here.
			compute()
		} else {
			app.whileComputed(compute)
		}
		if failed != nil {
			if isTold {
				app.report(failed)
			} else {
				printError(failed)
			}
		}
	}
	return made
}

// isHere brings the inputs of a signal that could not be made up to date, and
// says whether they can be read.
func isHere(app *application, refused C.nativane_go_result, inputs [2]C.nva_signal) bool {
	if app.hasEnded.Load() {
		return true
	}
	if isElsewhere(refused) {
		return false
	}
	for _, input := range inputs {
		if input == 0 {
			continue
		}
		if result := C.nativane_go_refresh(input); result.status < 0 {
			// Whatever else is wrong, the application need not hear of it again.
			message(result)
			if isElsewhere(result) {
				return false
			}
		}
	}
	return true
}
