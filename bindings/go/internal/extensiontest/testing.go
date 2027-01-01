// What is here is written by hand, for the tests of the binding.

package extensiontest

/*
#cgo CFLAGS: -I${SRCDIR}/../../../extension-test
#include "nativane_extension_test_test.h"

// NVA_ERROR_CAPABILITY.
int32_t nativane_extension_test_no_screen(uint64_t node, void *widget) { return -11; }
*/
import "C"

import (
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// What the library has for tests, nativane_extension_test_test_*.

// Begin has the next NewStepper find out this number, or fail.
func Begin(amount float64, fails bool) {
	C.nativane_extension_test_test_begin(C.double(amount), flag_(fails))
}

// Count is how many instances there are.
func Count() int { return int(C.nativane_extension_test_test_count()) }

// Step is what the user does with the buttons.
func Step(by float64) { C.nativane_extension_test_test_step(C.double(by)) }

// Heard is what the application has handled since the last NewStepper: each event with the
// number of that moment, such as "change 3;limit 100;".
func Heard() string { return C.GoString(C.nativane_extension_test_test_heard()) }

// WhenHeard has the user press a button the next time that the library learns of that, or the
// library refuse it.
func WhenHeard(step float64, refuses bool) {
	C.nativane_extension_test_test_when_heard(C.double(step), flag_(refuses))
}

// Lead is that the widget goes from the number that it was given on to this one, and keeps it
// when it is given the former one again.
func Lead(to float64) { C.nativane_extension_test_test_lead(C.double(to)) }

// KeepWith has the library keep it with this status, until the function that it returns is
// called.
func KeepWith(status int32) (restore func()) {
	C.nativane_extension_test_test_keep_with(C.int32_t(status))
	return func() { C.nativane_extension_test_test_keep_with(C.NATIVANE_EXTENSION_TEST_KEPT) }
}

// Calls is how often the last instance was given a number at all.
func Calls() int { return int(C.nativane_extension_test_test_calls()) }

// Idle is that the loop comes back to the library.
func Idle() { C.nativane_extension_test_test_idle() }

// Amount is that of the last instance.
func Amount() float64 { return float64(C.nativane_extension_test_test_amount()) }

// Has is what the last instance has besides the amount.
func Has() (wraps bool, unit string, tone Tone) {
	return C.nativane_extension_test_test_wraps() != 0, C.GoString(C.nativane_extension_test_test_unit()),
		Tone(C.nativane_extension_test_test_tone())
}

// Shown is the drawing that the last instance has.
func Shown() (numbers []float64, text string) {
	var first *C.double
	count := C.nativane_extension_test_test_numbers(&first)
	for _, number := range unsafe.Slice(first, count) {
		numbers = append(numbers, float64(number))
	}
	return numbers, C.GoString(C.nativane_extension_test_test_text())
}

// Given is how often the last instance was given another value.
func Given() int { return int(C.nativane_extension_test_test_given()) }

// TellTone is a library that is newer than the binding, which tells of this tone.
func TellTone(tone int32) { C.nativane_extension_test_test_tell_tone(C.int32_t(tone)) }

// Need has the binding need this version, until the function that it returns is called.
func Need(version uint32) (restore func()) {
	before := library.Needs
	library.Needs = version
	return func() { library.Needs = before }
}

// ShowSomething says whether the stand-in has a widget.
func ShowSomething(isThere bool) { C.nativane_extension_test_test_show_something(flag_(isThere)) }

// NoScreen shows a widget in a host as if there were no screen.
var NoScreen = unsafe.Pointer(C.nativane_extension_test_no_screen)

// OnAsk hears an internal event, as a package hears one of its extension.
func (s Stepper) OnAsk(function func()) Stepper {
	return nativane.ExtensionHearEvent(s, "test_on_ask", function, func(tell, data unsafe.Pointer) int32 {
		return int32(C.nativane_extension_test_stepper_test_on_ask(s.of,
			C.nativane_extension_test_fn(tell), data))
	})
}

// OnLevel hears an internal event with a value.
func (s Stepper) OnLevel(function func(float64)) Stepper {
	return nativane.ExtensionHear(s, "test_on_level", function, func(tell, data unsafe.Pointer) int32 {
		return int32(C.nativane_extension_test_stepper_test_on_level(s.of,
			C.nativane_extension_test_f64_fn(tell), data))
	})
}

// Level has the last instance tell that event.
func Level(level float64) { C.nativane_extension_test_test_level(C.double(level)) }

// Ask has the last instance tell that event, and AskOf this one.
func Ask() { C.nativane_extension_test_test_ask() }

// AskOf is a call of the library within which the event comes.
func AskOf(s Stepper) {
	nativane.ExtensionCall(s, "test_ask_of", func() int32 {
		return int32(C.nativane_extension_test_stepper_test_ask_of(s.of))
	})
}

// FreedWithin is 1 if an instance was freed within that event, 0 if one was freed
// outside of it, and -1 if none was since the last one.
func FreedWithin() int { return int(C.nativane_extension_test_test_freed_within()) }
