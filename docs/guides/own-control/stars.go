package main

/*
#include <stdint.h>
#include <stdlib.h>

#include "stars.h"

// Go gets these, which are below.
extern void starsChanged(uintptr_t handle, int value);
extern void starsFreed(uintptr_t handle);

static inline void stars_changed(void *data, int value) { starsChanged((uintptr_t)data, value); }
static inline void stars_freed(void *data) { starsFreed((uintptr_t)data); }
static inline void *new_stars(const char *name, uintptr_t handle)
{
    return stars_new(name, stars_changed, (void *)handle, stars_freed);
}
*/
import "C"

import (
	"runtime/cgo"
	"unsafe"
)

// snippet: wrapper

// Stars is the control: a *GtkWidget, an HWND or an *NSView.
type Stars struct{ widget unsafe.Pointer }

// NewStars makes one. onChange is called when the user has changed the value, and lives as
// long as the control. C cannot hold a function of Go, so it gets a handle for it.
func NewStars(name string, onChange func(int)) Stars {
	text := C.CString(name)
	defer C.free(unsafe.Pointer(text))
	return Stars{C.new_stars(text, C.uintptr_t(cgo.NewHandle(onChange)))}
}

//export starsChanged
func starsChanged(handle C.uintptr_t, value C.int) {
	cgo.Handle(handle).Value().(func(int))(int(value))
}

//export starsFreed
func starsFreed(handle C.uintptr_t) { cgo.Handle(handle).Delete() }

// Show shows a value, without a call of onChange.
func (stars Stars) Show(value int) { C.stars_show(stars.widget, C.int(value)) }

// Enable says whether the user can change it.
func (stars Stars) Enable(isEnabled bool) {
	on := C.int(0)
	if isEnabled {
		on = 1
	}
	C.stars_enable(stars.widget, on)
}

// end: wrapper
