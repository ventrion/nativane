//go:build standin

// Package standin reaches what the library in tests/stand_in.c has for the tests of the
// pen alone, in whose hand the clock and the size are. It is about the instance that was
// made last.
package standin

/*
#cgo CFLAGS: -I${SRCDIR}/../../../tests
#cgo LDFLAGS: -lnativane_canvas
#include <stdlib.h>
#include "stand_in.h"
*/
import "C"

import "unsafe"

// View is what `view` says from now on, also of instances that come.
func View(width, height, time float64, isAnimated bool) {
	C.nativane_canvas_test_view(C.double(width), C.double(height), C.double(time), flag(isAnimated))
}

// Frame has the next picture come, for a reason of the library or only because the pen
// has asked.
func Frame(isOutdated bool) { C.nativane_canvas_test_frame(flag(isOutdated)) }

// Choose is the user choosing the part of this name.
func Choose(name string) {
	text := C.CString(name)
	defer C.free(unsafe.Pointer(text))
	C.nativane_canvas_test_choose(text)
}

// Numbers are those of the drawing that is shown.
func Numbers() []float64 {
	var first *C.double
	count := C.nativane_canvas_test_numbers(&first)
	all := make([]float64, count)
	for i, one := range unsafe.Slice(first, count) {
		all[i] = float64(one)
	}
	return all
}

// TextOf is the text of the drawing that is shown.
func TextOf() string {
	var first *C.char
	size := C.nativane_canvas_test_text(&first)
	if first == nil {
		return ""
	}
	return C.GoStringN(first, C.int(size))
}

// Drawn, Tried and Animated are how often these were called since the last question.
func Drawn() int    { return int(C.nativane_canvas_test_drawn()) }
func Tried() int    { return int(C.nativane_canvas_test_tried()) }
func Animated() int { return int(C.nativane_canvas_test_animated()) }

func flag(value bool) C.int32_t {
	if value {
		return 1
	}
	return 0
}
