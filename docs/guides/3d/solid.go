package main

/*
#include <stdint.h>
#include <stdlib.h>

#include "solid.h"

// Go gets these, which are below.
extern void solidTurned(uintptr_t handle, double angle);
extern void solidFreed(uintptr_t handle);

static inline void solid_turned(void *data, double angle) { solidTurned((uintptr_t)data, angle); }
static inline void solid_freed(void *data) { solidFreed((uintptr_t)data); }
static inline void *new_solid(const char *name, uintptr_t handle)
{
    return solid_new(name, solid_turned, (void *)handle, solid_freed);
}
*/
import "C"

import (
	"runtime/cgo"
	"unsafe"
)

// Solid is the crystal: a *GtkWidget, an HWND or an *NSView.
type Solid struct{ widget unsafe.Pointer }

// NewSolid makes one. onTurn is called when it has been turned, by the user or by itself, and
// lives as long as that. C cannot hold a function of Go, so it gets a handle for it.
func NewSolid(name string, onTurn func(float64)) Solid {
	text := C.CString(name)
	defer C.free(unsafe.Pointer(text))
	return Solid{C.new_solid(text, C.uintptr_t(cgo.NewHandle(onTurn)))}
}

//export solidTurned
func solidTurned(handle C.uintptr_t, angle C.double) {
	cgo.Handle(handle).Value().(func(float64))(float64(angle))
}

//export solidFreed
func solidFreed(handle C.uintptr_t) { cgo.Handle(handle).Delete() }

// Show shows an angle in degrees, without a call of onTurn.
func (solid Solid) Show(angle float64) { C.solid_show(solid.widget, C.double(angle)) }

// Paint takes red, green and blue, each between 0 and 1.
func (solid Solid) Paint(color [3]float32) {
	C.solid_paint(solid.widget, C.float(color[0]), C.float(color[1]), C.float(color[2]))
}

// Turn says whether it turns by itself.
func (solid Solid) Turn(isOn bool) {
	on := C.int(0)
	if isOn {
		on = 1
	}
	C.solid_turn(solid.widget, on)
}
