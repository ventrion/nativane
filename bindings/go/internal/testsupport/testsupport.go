// Package testsupport does what a user does, and sees what has arrived in the
// library. It needs the library with its feature test-support, which
// scripts/binding-tests.sh builds.
package testsupport

/*
#cgo LDFLAGS: -lnativane_ffi
#include <stdint.h>
#include <stdlib.h>
#include "../../nativane.h"

// See crates/nativane-ffi/tests/c/support.h.
extern nva_status nva_test_perform(nva_node node, const char *action);
extern const char *nva_test_property(nva_node node, const char *name);
extern const char *nva_test_parts(nva_node host);
extern const char *nva_test_rows(nva_node table);
extern nva_node nva_test_child(nva_node node, size_t index);
*/
import "C"

import (
	"errors"
	"unsafe"
)

// Perform does what a user does with a node, such as "click", "toggle" or
// "type Ada". The effect is there after the next turn.
func Perform(node uint64, action string) error {
	text := C.CString(action)
	defer C.free(unsafe.Pointer(text))
	if C.nva_test_perform(C.nva_node(node), text) != C.NVA_OK {
		return errors.New(action + ": " + C.GoString(C.nva_last_error_message()))
	}
	return nil
}

// Property is the value of a property as Rust shows it, such as String("Ada").
func Property(node uint64, name string) string {
	text := C.CString(name)
	defer C.free(unsafe.Pointer(text))
	return C.GoString(C.nva_test_property(C.nva_node(node), text))
}

// Rows are those of a Table that the platform was sent: "3 rows, 0-2 in view, a=x|y,
// *b=" with a * for a selected one and a ? for one without texts.
func Rows(table uint64) string { return C.GoString(C.nva_test_rows(C.nva_node(table))) }

// Parts are those that a NativeHost tells, asked for now: "a=text 0,0,20,10; b=..." with
// the frame of each.
func Parts(host uint64) string { return C.GoString(C.nva_test_parts(C.nva_node(host))) }

// Child is the child of a node at a place, such as a column of a Table.
func Child(node uint64, index int) uint64 {
	return uint64(C.nva_test_child(C.nva_node(node), C.size_t(index)))
}

// IsReleased says whether a signal is gone. The library takes the question for a
// wrong call, so the application must run already.
func IsReleased(signal uint64) bool {
	return C.nva_signal_refresh(C.nva_signal(signal)) == C.NVA_ERROR_HANDLE
}
