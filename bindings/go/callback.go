package nativane

/*
#include "bridge.h"
*/
import "C"

import (
	"runtime/cgo"
	"unsafe"
)

// What bridge.c calls. No panic leaves these functions.

func callbackOf(handle C.uintptr_t) *callback {
	return cgo.Handle(handle).Value().(*callback)
}

// textOf copies a text of the library, of any size.
func textOf(start *C.char, size C.size_t) string {
	return string(unsafe.Slice((*byte)(unsafe.Pointer(start)), size))
}

//export nativaneGoRelease
func nativaneGoRelease(handle C.uintptr_t) {
	if rows, isRows := cgo.Handle(handle).Value().(rowSource); isRows {
		rows.released()
	}
	if c, isCallback := cgo.Handle(handle).Value().(*callback); isCallback && c.forget != nil {
		c.forget()
	}
	// The handler for errors of the library is released last, which is the end of
	// an application that no call of this package runs.
	if app, isApp := cgo.Handle(handle).Value().(*application); isApp && app.isWithin {
		app.end()
	}
	cgo.Handle(handle).Delete()
}

//export nativaneGoRun
func nativaneGoRun(handle C.uintptr_t) {
	c := callbackOf(handle)
	c.guard(c.run.(func()))
}

//export nativaneGoBoolEvent
func nativaneGoBoolEvent(handle C.uintptr_t, value C.nva_bool) {
	c := callbackOf(handle)
	c.guard(func() { c.run.(func(bool))(value != 0) })
}

//export nativaneGoF64Event
func nativaneGoF64Event(handle C.uintptr_t, value C.double) {
	c := callbackOf(handle)
	c.guard(func() { c.run.(func(float64))(float64(value)) })
}

//export nativaneGoStringEvent
func nativaneGoStringEvent(handle C.uintptr_t, value *C.char, size C.size_t) {
	c := callbackOf(handle)
	c.guard(func() { c.run.(func(string))(textOf(value, size)) })
}

//export nativaneGoStringsEvent
func nativaneGoStringsEvent(handle C.uintptr_t, starts **C.char, lengths *C.size_t,
	count C.size_t,
) {
	c := callbackOf(handle)
	texts := make([]string, count)
	for i, start := range unsafe.Slice(starts, count) {
		texts[i] = textOf(start, unsafe.Slice(lengths, count)[i])
	}
	c.guard(func() { c.run.(func([]string))(texts) })
}

//export nativaneGoForeign
func nativaneGoForeign(handle C.uintptr_t) {
	cgo.Handle(handle).Value().(*eventSlot).post(nil)
}

//export nativaneGoForeignI32
func nativaneGoForeignI32(handle C.uintptr_t, value C.int32_t) {
	cgo.Handle(handle).Value().(*eventSlot).post(int32(value))
}

//export nativaneGoForeignF64
func nativaneGoForeignF64(handle C.uintptr_t, value C.double) {
	cgo.Handle(handle).Value().(*eventSlot).post(float64(value))
}

//export nativaneGoForeignString
func nativaneGoForeignString(handle C.uintptr_t, value *C.char, size C.size_t) {
	// Copied, as it is valid only now.
	cgo.Handle(handle).Value().(*eventSlot).post(textOf(value, size))
}

//export nativaneGoForeignPart
func nativaneGoForeignPart(handle C.uintptr_t, name *C.char, nameSize C.size_t, text *C.char,
	textSize C.size_t, x, y, width, height C.double,
) {
	parts := cgo.Handle(handle).Value().(*[]Part)
	*parts = append(*parts, Part{textOf(name, nameSize), textOf(text, textSize),
		Rect{float64(x), float64(y), float64(width), float64(height)}})
}

//export nativaneGoCells
func nativaneGoCells(handle C.uintptr_t, first, count, columns C.size_t, out C.nva_value) {
	cgo.Handle(handle).Value().(tableSource).cells(int(first), int(count), int(columns), out)
}

//export nativaneGoRow
func nativaneGoRow(handle C.uintptr_t, place C.size_t, record C.nva_signal, list C.nva_node) {
	cgo.Handle(handle).Value().(listSource).row(int(place), record, list)
}

//export nativaneGoKeys
func nativaneGoKeys(handle C.uintptr_t, first, count C.size_t, out C.nva_value) {
	cgo.Handle(handle).Value().(rowSource).keys(int(first), int(count), out)
}

//export nativaneGoParts
func nativaneGoParts(handle C.uintptr_t, out C.nva_value) {
	c := callbackOf(handle)
	c.app.whileComputed(func() {
		c.guard(func() {
			for _, part := range c.run.(func() []Part)() {
				at := part.Frame
				result := C.nativane_go_add_part(out,
					stringData(part.Name), C.size_t(len(part.Name)),
					stringData(part.Text), C.size_t(len(part.Text)),
					C.double(at.X), C.double(at.Y), C.double(at.Width), C.double(at.Height))
				if result.status < 0 {
					c.app.reportResult(result, &c.call)
				}
			}
		})
	})
}

//export nativaneGoFind
func nativaneGoFind(handle C.uintptr_t, starts **C.char, lengths *C.size_t, count C.size_t,
	places *C.int64_t,
) {
	rows := cgo.Handle(handle).Value().(rowSource)
	for i, start := range unsafe.Slice(starts, count) {
		// The key is only looked at, so it is no copy.
		key := unsafe.String((*byte)(unsafe.Pointer(start)), unsafe.Slice(lengths, count)[i])
		if place, isThere := rows.find(key); isThere {
			unsafe.Slice(places, count)[i] = C.int64_t(place)
		}
	}
}

//export nativaneGoValue
func nativaneGoValue(handle C.uintptr_t, out C.nva_value) {
	c := callbackOf(handle)
	result, isThere := c.run.(func(C.nva_value) (C.nativane_go_result, bool))(out)
	// Without a value the property stays as it is.
	if isThere && result.status < 0 {
		c.app.reportResult(result, &c.call)
	}
}

//export nativaneGoRecompute
func nativaneGoRecompute(handle C.uintptr_t) (hasChanged C.nva_bool) {
	c := callbackOf(handle)
	c.app.whileComputed(func() {
		c.guard(func() {
			if c.run.(func() bool)() {
				hasChanged = 1
			}
		})
	})
	return hasChanged
}

//export nativaneGoError
func nativaneGoError(handle C.uintptr_t, status C.nva_status, message *C.char) {
	app := cgo.Handle(handle).Value().(*application)
	app.isToldByLibrary = true
	defer func() { app.isToldByLibrary = false }()
	// That of a turn, which belongs to no call, unless a callback has failed.
	err := &Error{Message: C.GoString(message)}
	// A List with too many rows for their height is told of while its rows are computed.
	isComputed := status == C.NVA_ERROR_LIMIT
	if status == C.NVA_ERROR_CALLBACK && app.failed != nil {
		err, isComputed = app.failed, app.isFailedComputed
	}
	if isComputed {
		app.whileComputed(func() { app.report(err) })
		return
	}
	app.report(err)
}
