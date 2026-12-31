package sample

/*
#include "nativane_sample.h"
*/
import "C"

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
