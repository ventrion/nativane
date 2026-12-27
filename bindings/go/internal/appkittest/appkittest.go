//go:build darwin

// Package appkittest makes views of AppKit and tells whether they are still there.
package appkittest

/*
#cgo CFLAGS: -x objective-c
#cgo LDFLAGS: -framework AppKit
#import <AppKit/AppKit.h>
#include <stdlib.h>

// Of the runtime of Objective-C, as compilers call them for a __weak variable.
extern id objc_initWeak(id *location, id object);
extern id objc_loadWeakRetained(id *location);

static void *new_view(void)
{
    return [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 80, 20)];
}

static void *new_object(void)
{
    return [[NSObject alloc] init];
}

static void *watch(void *object)
{
    id *location = malloc(sizeof *location);
    objc_initWeak(location, object);
    return location;
}

static int is_alive(void *location)
{
    id object = objc_loadWeakRetained(location);
    [object release];
    return object != nil;
}

static int is_shown(void *view)
{
    return [(NSView *)view window] != nil;
}

static void release(void *object)
{
    [(id)object release];
}
*/
import "C"

import "unsafe"

// A View is an NSView that the test owns until Release.
type View struct{ Pointer, location unsafe.Pointer }

// New makes a view.
func New() View {
	view := C.new_view()
	return View{view, C.watch(view)}
}

// Release gives the reference of the test back.
func (v View) Release() { C.release(v.Pointer) }

// IsAlive says whether anybody still has a reference.
func (v View) IsAlive() bool { return C.is_alive(v.location) != 0 }

// IsShown says whether it is in a window. It has to be alive.
func (v View) IsShown() bool { return C.is_shown(v.Pointer) != 0 }

// NewObject makes an object that is no view.
func NewObject() unsafe.Pointer { return C.new_object() }
