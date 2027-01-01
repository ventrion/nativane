package nativane

// What an extension writes by hand on what is generated: a function of the application
// that computes from a signal, at times that the extension chooses, and errors of its
// own.

/*
#include "bridge.h"
*/
import "C"

// Computed is a function of the application that computes something from the value of a
// signal, such as a drawing, at times that the extension chooses.
//
// What holds for the function of [Map] holds for it: it is an error if it reads another
// state or signal, at the line that has made this, or sets a state. A panic is an error
// there too.
type Computed[T any] struct {
	extension *extended
	call      call
	// Nil if there is nothing to compute from, which was reported.
	signal   *signal[T]
	function signalFunction
	// The version of the value that was run last, plus 1, or 0.
	seen uint64
}

// NewComputed makes one for the handle of an extension, from the signal that the
// application gives. method is the one that its errors name, such as "Draw".
func NewComputed[T any](of ExtensionHandle, method string, signal Signal[T]) *Computed[T] {
	n, e := of.extension()
	c := &Computed[T]{extension: e}
	// Else the node could not be made either, which was reported.
	if n.app == nil || n.id == 0 {
		return c
	}
	c.call = call{e.kind, method, here()}
	core := coreOf(signal)
	switch {
	case core == nil:
		e.app.complain(&c.call, nilSignal)
	case core.app != e.app && core.app != nowhere && core.id != 0:
		e.app.complain(&c.call, "the signal belongs to another application")
	default:
		c.signal = core
		c.function = signalFunction{call: c.call, inputs: [2]C.nva_signal{core.id}}
	}
	return c
}

// IsUsable says whether there is a signal to compute from. Without one an error was
// reported.
func (c *Computed[T]) IsUsable() bool { return c.signal != nil }

// IsOutdated says whether the signal has another value than when this was run last, or
// it never was.
func (c *Computed[T]) IsOutdated() bool {
	version := c.present()
	return version != 0 && version != c.seen
}

// Run runs compute with the present value. Whether it has come to its end: it does not
// without a value, as the signal could not be computed, nor if it panics, which is
// reported.
func (c *Computed[T]) Run(compute func(value T)) bool {
	c.seen = c.present()
	if c.seen == 0 {
		return false
	}
	app := c.extension.app
	// Kept, as the function may do anything.
	value := c.signal.cell.value
	running := &callback{call: c.call, app: app}
	return app.attempt(running, func() {
		app.following(&c.function, func() { compute(value) })
	})
}

// Complain reports what is wrong with what the function does, at the line that has made
// this.
func (c *Computed[T]) Complain(message string) {
	if c.signal != nil {
		c.extension.app.report(c.call.error(message))
	}
}

// present is the version of the present value plus 1, or 0 without one.
func (c *Computed[T]) present() uint64 {
	if c.signal == nil {
		return 0
	}
	// One that depends on a state that has just been set is computed now. What is wrong
	// with that is told by the library.
	if c.signal.id != 0 {
		if result := C.nativane_go_refresh(c.signal.id); result.status < 0 {
			message(result)
		}
	}
	if !c.signal.cell.isThere {
		return 0
	}
	return c.signal.cell.version + 1
}

// ExtensionPlace is a call of the application of something of an extension that is no
// property, event or call of a node, as of the pen of a drawing. [ExtensionHere] makes
// it within that method.
type ExtensionPlace struct{ call call }

// ExtensionHere is the place of the call that is under way, whose errors name the type
// of and the method.
func ExtensionHere(of, method string) ExtensionPlace {
	return ExtensionPlace{call{of, method, here()}}
}

// ExtensionReport reports what the application does wrong at this place, also once the
// node of the handle has ended.
func ExtensionReport(of ExtensionHandle, at ExtensionPlace, message string) {
	if n, e := of.extension(); n.app != nil && n.id != 0 {
		e.app.report(at.call.error(message))
	}
}

// ExtensionSize is the width and the height that the layout of Nativane has given the
// node, for a package that needs them before the platform has laid its widget out. Both
// are 0 before the first layout. It says false once the node has ended, which is no
// error here.
func ExtensionSize(of ExtensionHandle) (width, height float64, isThere bool) {
	n, _ := of.extension()
	if n.app == nil || n.id == 0 {
		return 0, 0, false
	}
	var w, h C.double
	if C.nva_node_computed_size(n.id, &w, &h) < 0 {
		return 0, 0, false
	}
	return float64(w), float64(h), true
}
