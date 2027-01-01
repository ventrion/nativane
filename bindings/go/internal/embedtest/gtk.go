//go:build gtk && !windows && !darwin

// Package embedtest is a program with windows and a loop of its own for the tests of
// embedded Windows, with what each platform has for that.
package embedtest

/*
#cgo LDFLAGS: -lgtk-4 -lgobject-2.0 -lglib-2.0

// Without the headers of GTK, which take longer to compile than all the rest.
extern void gtk_init(void);
extern void *gtk_window_new(void);
extern void *gtk_box_new(int orientation, int spacing);
extern void gtk_window_set_child(void *window, void *child);
extern void gtk_window_present(void *window);
extern void gtk_window_destroy(void *window);
extern void gtk_box_append(void *box, void *child);
extern int g_main_context_iteration(void *context, int may_block);
extern unsigned int g_timeout_add(unsigned int milliseconds, int (*function)(void *), void *data);

static int tick(void *data)
{
    (void)data;
    return 1;
}

static void begin(void)
{
    gtk_init();
    // So that no round waits for long.
    g_timeout_add(10, tick, 0);
}
*/
import "C"

import (
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/gtk"
)

// Available says whether the program is there: the tests are for a backend.
const Available = true

// Begin comes before the first window.
func Begin() { C.begin() }

// Pass is one round of the loop.
func Pass() { C.g_main_context_iteration(nil, 1) }

// An Around is a window of the program.
type Around struct{ window, box unsafe.Pointer }

// New shows one.
func New() Around {
	around := Around{C.gtk_window_new(), C.gtk_box_new(1, 0)}
	C.gtk_window_set_child(around.window, around.box)
	C.gtk_window_present(around.window)
	return around
}

// Put puts the widget of a Window into it.
func (a Around) Put(widget uintptr) {
	C.gtk_box_append(a.box, *(*unsafe.Pointer)(unsafe.Pointer(&widget)))
}

// End destroys it.
func (a Around) End() { C.gtk_window_destroy(a.window) }

// Widget is that of a Window, as a number, 0 if there is none.
func Widget(window nativane.Window) uintptr { return uintptr(gtk.Widget(window)) }
