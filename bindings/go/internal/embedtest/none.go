//go:build !(gtk && !windows && !darwin) && !(windows && win32) && !(appkit && darwin)

// Package embedtest is a program with windows and a loop of its own for the tests of
// embedded Windows, with what each platform has for that. The library without a screen
// has none.
package embedtest

import nativane "github.com/ventrion/nativane/bindings/go"

// Available says whether the program is there: the tests are for a backend.
const Available = false

// Begin comes before the first window.
func Begin() {}

// Pass is one round of the loop.
func Pass() {}

// An Around is a window of the program.
type Around struct{}

// New shows one.
func New() Around { return Around{} }

// Put puts the widget of a Window into it.
func (Around) Put(uintptr) {}

// End destroys it.
func (Around) End() {}

// Widget is that of a Window, as a number, 0 if there is none.
func Widget(nativane.Window) uintptr { return 0 }
