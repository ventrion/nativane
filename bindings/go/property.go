package nativane

/*
#include "bridge.h"
*/
import "C"

import "unsafe"

// A Length is a width or height in logical pixels, or [Auto]. A constant needs no
// conversion:
//
//	label.Width(200)
//	label.Width(nativane.Auto)
//	label.Width(nativane.Length(columns * 80))
type Length float64

// Auto is a width or height that the layout decides.
const Auto Length = C.NVA_AUTO

// Insets are the distances from the four edges, in logical pixels.
type Insets struct {
	Top, Right, Bottom, Left float64
}

// UniformInsets returns insets that are equal on all sides.
func UniformInsets(all float64) Insets { return Insets{all, all, all, all} }

func boolOf(value bool) C.nva_bool {
	if value {
		return 1
	}
	return 0
}

// enum is a type with the numbers of the library.
type enum interface{ ~int32 }

// The functions that pass the value of a signal to a bound property.

func passBool(out C.nva_value, value bool) C.nativane_go_result {
	return C.nativane_go_pass_bool(out, boolOf(value))
}

func passF64(out C.nva_value, value float64) C.nativane_go_result {
	return C.nativane_go_pass_f64(out, C.double(value))
}

func passLength(out C.nva_value, value Length) C.nativane_go_result {
	return C.nativane_go_pass_length(out, C.double(value))
}

func passInsets(out C.nva_value, value Insets) C.nativane_go_result {
	return C.nativane_go_pass_insets(out, C.double(value.Top), C.double(value.Right),
		C.double(value.Bottom), C.double(value.Left))
}

func passEnum[T enum](out C.nva_value, value T) C.nativane_go_result {
	return C.nativane_go_pass_enum(out, C.int32_t(value))
}

func passString(out C.nva_value, value string) C.nativane_go_result {
	return C.nativane_go_pass_string(out, stringData(value), C.size_t(len(value)))
}

func passBytes(out C.nva_value, value []byte) C.nativane_go_result {
	return C.nativane_go_pass_bytes(out, unsafe.Pointer(unsafe.SliceData(value)),
		C.size_t(len(value)))
}

func passStrings(out C.nva_value, texts []string) C.nativane_go_result {
	data, lengths := listData(texts)
	return C.nativane_go_pass_strings(out, stringData(data), unsafe.SliceData(lengths),
		C.size_t(len(texts)))
}

// bind has a property follow a signal.
func bind[T any](n node, function C.nativane_go_bind_fn, of, method string, follows Signal[T],
	pass func(C.nva_value, T) C.nativane_go_result,
) {
	if !n.isUsable(of, method) {
		return
	}
	from := call{of, method, here()}
	signal := coreOf(follows)
	if signal == nil {
		n.app.complain(&from, nilSignal)
		return
	}
	// It holds the place with the value and not the signal, so that the signal
	// can be released.
	cell := signal.cell
	run := func(out C.nva_value) (C.nativane_go_result, bool) {
		if !cell.isThere {
			return C.nativane_go_result{}, false
		}
		return pass(out, cell.value), true
	}
	callback := &callback{call: from, app: n.app, run: run}
	result := C.nativane_go_bind(function, n.id, signal.id, newHandle(callback))
	if result.status < 0 {
		n.app.reportResult(result, &from)
	}
}
