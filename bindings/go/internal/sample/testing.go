package sample

/*
#include "nativane_sample.h"

// NVA_ERROR_CAPABILITY.
int32_t nativane_sample_no_screen(uint64_t node, void *widget) { return -11; }
*/
import "C"

import "unsafe"

// What the library has for tests, nativane_sample_test_*.

// Begin has the next NewStepper find out this number, or fail.
func Begin(amount float64, fails bool) {
	is := 0
	if fails {
		is = 1
	}
	C.nativane_sample_test_begin(C.double(amount), C.int32_t(is))
}

// Count is how many instances there are.
func Count() int { return int(C.nativane_sample_test_count()) }

// Step is what the user does with the buttons.
func Step(by float64) { C.nativane_sample_test_step(C.double(by)) }

// Idle is that the loop comes back to the library.
func Idle() { C.nativane_sample_test_idle() }

// Amount is that of the last instance.
func Amount() float64 { return float64(C.nativane_sample_test_amount()) }

// Has is what the last instance has besides the amount.
func Has() (wraps bool, unit string, tone Tone) {
	return C.nativane_sample_test_wraps() != 0, C.GoString(C.nativane_sample_test_unit()),
		Tone(C.nativane_sample_test_tone())
}

// Given is how often the last instance was given another value.
func Given() int { return int(C.nativane_sample_test_given()) }

// TellTone is a library that is newer than the binding, which tells of this tone.
func TellTone(tone int32) { C.nativane_sample_test_tell_tone(C.int32_t(tone)) }

// Need has the binding need this version, until the function that it returns is called.
func Need(version uint32) (restore func()) {
	before := library.Needs
	library.Needs = version
	return func() { library.Needs = before }
}

// ShowNowhere has the widget shown by a function that says that there is no screen, until
// the function that it returns is called.
func ShowNowhere() (restore func()) {
	before := library.SetContent
	library.SetContent = unsafe.Pointer(C.nativane_sample_no_screen)
	return func() { library.SetContent = before }
}
