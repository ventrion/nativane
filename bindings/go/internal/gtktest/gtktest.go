//go:build !windows && !darwin

// Package gtktest makes widgets of GTK and tells whether they are still there.
package gtktest

/*
#cgo LDFLAGS: -lgtk-4 -lgobject-2.0
#include <stdlib.h>

// Without the headers of GTK, which take longer to compile than all the rest.
extern void *gtk_drawing_area_new(void);
extern void g_object_add_weak_pointer(void *object, void **location);
extern void *g_object_ref_sink(void *object);
extern int g_object_is_floating(void *object);
extern void g_object_unref(void *object);

static void **watch(void *object)
{
    void **location = malloc(sizeof *location);
    *location = object;
    g_object_add_weak_pointer(object, location);
    return location;
}
*/
import "C"

import "unsafe"

// A Widget is a GtkDrawingArea with a floating reference.
type Widget struct {
	Pointer unsafe.Pointer
	// GObject sets it to NULL when the widget is finalized.
	location *unsafe.Pointer
}

// New makes a widget that nobody owns yet.
func New() Widget {
	widget := C.gtk_drawing_area_new()
	return Widget{widget, C.watch(widget)}
}

// IsAlive says whether the widget has not been finalized.
func (w Widget) IsAlive() bool { return *w.location != nil }

// IsFloating says whether nobody owns the widget yet.
func (w Widget) IsFloating() bool { return C.g_object_is_floating(w.Pointer) != 0 }

// Own takes a reference, the floating one if there is one.
func (w Widget) Own() { C.g_object_ref_sink(w.Pointer) }

// Disown gives a reference back.
func (w Widget) Disown() { C.g_object_unref(w.Pointer) }
