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

// Given is how often the last instance was given another number.
func Given() int { return int(C.nativane_sample_test_given()) }
