package nativane

/*
#cgo darwin LDFLAGS: -lobjc
#include "bridge.h"
*/
import "C"

import (
	"errors"
	"runtime"
	"runtime/cgo"
)

// A Running is an application that [App.Start] has started within a program that
// has the loop. It goes on until [Running.Quit], or until its last window has
// closed, as after the end of the window around it. Nothing ends it because this
// value is let go.
type Running struct{ app *application }

// Start builds the interface with build within a program that has windows and a
// loop of its own, and returns after the first turn. The program gets the widget of
// a window from the package of its platform, such as gtk.Widget, and puts it where
// it likes:
//
//	page, err := nativane.NewApp("org.example.Files").Start(func(ui nativane.UI) error {
//		window := ui.Window().Child(ui.Checkbox().Text("Show hidden files"))
//		C.gtk_stack_add_child(stack, (*C.GtkWidget)(gtk.Widget(window)))
//		return nil
//	})
//
// The loop of the program runs the application. The errors are those of [App.Run];
// those of later turns go to the handler of [App.OnError]. A panic in build is not
// recovered. It may be called in a handler of another application.
//
// Call it on the goroutine that runs the loop of the program, which for AppKit is
// that of main. The goroutine stays on its thread from then on, and only it may use
// the application, its nodes and its states. [UI.Post], [UI.Quit] and
// [Running.Quit] are for every goroutine.
func (a *App) Start(build func(ui UI) error) (*Running, error) {
	if build == nil {
		return nil, errors.New("nativane: the function that builds the interface is nil")
	}
	runtime.LockOSThread()
	isStarted := false
	defer func() {
		// In a callback the thread has to stay, as in Run.
		if !isStarted && C.nativane_go_is_in_callback() == 0 {
			runtime.UnlockOSThread()
		}
	}()
	pool := C.nativane_go_pool_push()
	defer C.nativane_go_pool_pop(pool)
	app, err := newApplication(a, true)
	if err != nil {
		return nil, err
	}
	app.current = newHandle(app)
	defer C.nativane_go_set_current(C.nativane_go_set_current(app.current))
	defer func() {
		// Also after a panic of build.
		if !isStarted {
			app.end()
		}
	}()
	if err := app.build(build); err != nil {
		return nil, err
	}
	if err := runError(C.nativane_go_app_start(app.id)); err != nil {
		return nil, err
	}
	isStarted = true
	return &Running{app}, nil
}

// end is that of an application of Start, whether the library has ended it or the
// binding gives up on it. It may be called more than once.
func (app *application) end() {
	if app.current == 0 {
		return
	}
	app.hasEnded.Store(true)
	// The handler would have got these in a turn that has not come.
	for _, err := range app.held {
		printError(err)
	}
	app.held = nil
	// The cleanups of the signals hold the application, and the handler may hold
	// states: it would keep their cleanups from ever running.
	app.onError = nil
	cgo.Handle(app.current).Delete()
	app.current = 0
}

// IsRunning reports whether the application has not ended. Every goroutine may call
// it.
func (r *Running) IsRunning() bool {
	return r != nil && r.app != nil && !r.app.hasEnded.Load()
}

// Quit ends the application as [UI.Quit] does, and at once: the OnClosed of its
// windows have run when this returns. Call it before the program ends its loop, as no
// turn comes after that.
//
// In a handler of the application, or another function that it runs, the end comes
// after that and Quit returns before. So it does on another goroutine than the one
// that has called Start, where the loop ends it. Not for an event of a widget in one
// of its native hosts, which would go within its own event: call [UI.Quit] there.
// Once the application has ended, or without one, it does nothing.
func (r *Running) Quit() {
	if !r.IsRunning() {
		return
	}
	result := C.nativane_go_app_quit_now(r.app.id)
	if result.status < 0 {
		message(result)
		if result.status == C.NVA_ERROR_THREAD {
			C.nva_app_quit(r.app.id)
		}
	}
}
