package nativane

/*
#cgo LDFLAGS: -lnativane_ffi
#include <stdlib.h>
#include "bridge.h"
*/
import "C"

import (
	"errors"
	"fmt"
	"os"
	"runtime"
	"runtime/cgo"
	"runtime/debug"
	"strings"
	"sync"
	"sync/atomic"
	"unsafe"
)

// The platforms want their user interface on the first thread of the process.
// A goroutine that is locked while the packages are initialized is that of
// main, and stays on that thread.
func init() {
	runtime.LockOSThread()
	C.nativane_go_note_main_thread()
}

// An App is an application: its id, and what it does with errors.
type App struct {
	id      string
	onError func(*Error)
}

// NewApp returns an application with an id such as "org.example.Notes", by which
// the platform knows it. The id has at least two parts with a "." between them.
// Each consists of ASCII letters, digits, "_" and "-", and does not begin with a
// digit.
func NewApp(id string) *App { return &App{id: id} }

// OnError has handler called for each error that arises after the interface was
// built, for example to write it to a log: wrong calls, panics in handlers, and
// failures of the platform. It runs on the goroutine of the application, and may
// use nodes and states, also to set a state and to open a [Message].
//
// An error that arises while a signal, a row of a List, the texts of a Table or a key
// or order of records is made waits until that is done, as the handler could not set a
// state before. It gets it in the next turn, or before the next error that arises
// otherwise. The order of errors stays.
//
// Without a handler these errors go to stderr. So do those that the handler
// itself makes, also in what it computes, those of calls on another goroutine,
// those after the end, and those that still wait then.
func (a *App) OnError(handler func(err *Error)) *App {
	a.onError = handler
	return a
}

// Run builds the interface with build, shows it, and returns when the last
// window has closed.
//
// Nothing is shown if build returns an error or has made wrong calls. The error
// is then a [*BuildError], which has all of them. Another error says that the
// application could not start, for lack of a display for example, that it has no
// window, or that the platform has failed while it was running.
//
// Call it from the function main, or a function that this calls: it blocks, and
// macOS shows windows only from the first thread of a process, where main runs
// in a program that imports this package. On another goroutine it returns an error
// there. Linux takes any goroutine, but with GTK all applications of a process have to
// run on the same thread. The goroutine stays on its thread until Run returns.
//
// Tests run on goroutines of their own. One that runs an application on macOS has to
// hand it to that of main, which is free in a function TestMain.
//
// Code after Run is not portable: where the platform owns the loop, as a browser
// does, Run returns at once and the application goes on. What belongs to the end
// belongs in [Window.OnClosed].
//
// It is an error to call it in a handler, in a posted function, or in another
// function that the application has given to the binding and that runs from the
// loop or from a call, such as that of [Map]. Then build does not run. A panic in
// build is not recovered: it goes on through Run, which releases the application.
func (a *App) Run(build func(ui UI) error) error {
	if build == nil {
		return errors.New("nativane: the function that builds the interface is nil")
	}
	// The library would refuse to run it there, and then to release it.
	if C.nativane_go_is_in_callback() != 0 {
		return errors.New("nativane: the application cannot start: Run was called in a " +
			"callback, such as a handler or a posted function")
	}
	runtime.LockOSThread()
	app, err := newApplication(a, false)
	if err != nil {
		runtime.UnlockOSThread()
		return err
	}
	handle := newHandle(app)
	before := C.nativane_go_set_current(handle)
	defer func() {
		C.nativane_go_set_current(before)
		cgo.Handle(handle).Delete()
		// The cleanups of the signals hold the application, and the handler may
		// hold states: it would keep their cleanups from ever running.
		app.onError = nil
		// Frames of C are left on a thread whose goroutine was ended in a
		// callback, so nothing else may run there. Without unlocking it, the
		// thread ends with the goroutine.
		if C.nativane_go_is_in_callback() == 0 {
			runtime.UnlockOSThread()
		}
	}()
	if err := app.build(build); err != nil {
		return err
	}
	return app.run()
}

// application is one that is being built or runs. Only its own goroutine uses
// it, except where it says something else.
type application struct {
	// Never changed, so every goroutine may read it.
	id C.nva_app
	// Whether nothing works any more. A goroutine that sees it may read the
	// values of signals, as nobody changes them then.
	hasEnded atomic.Bool

	onError    func(*Error)
	isBuilding bool
	isHandling bool
	// Whether the handler for errors of the library is running, which prints
	// itself what goes wrong in there.
	isToldByLibrary bool
	collected       []*Error
	// The callback that is running, or nil.
	running *callback
	// How many functions are running that only compute and of which the library does
	// not know that, such as those that make a key or an order of records.
	computing int
	// How many callbacks are running with which the library computes something: rows,
	// texts and keys of records, and signals. It refuses changes itself then.
	computed int
	// The functions that compute a signal and are running, the innermost last.
	functions []*signalFunction
	// The lines whose signals have read what is no input of them. Each is told of once.
	toldAt map[string]bool
	// The last panic. The library tells of it when the callback has returned, and may
	// still compute then, if the callback did.
	failed           *Error
	isFailedComputed bool
	// The errors that wait until nothing is computed any more.
	held []*Error

	unused unusedSignals
	// The TableColumns that hear a click or sort.
	columns map[C.nva_node]*columnClick

	// Whether it is a part of a program that has the loop, made by App.Start.
	isWithin bool
	// The handle of such a one, from its beginning to its end, else 0: what the
	// goroutine knows it by while one of its callbacks runs.
	current C.uintptr_t
}

// nowhere is the application of what could not be made without one. That was
// reported, so whatever is done with it is not.
var nowhere = &application{}

// newApplication makes one with a loop of its own, or a part of a program that has one.
func newApplication(from *App, isWithin bool) (*application, error) {
	var result C.nativane_go_result
	if isWithin {
		result = C.nativane_go_app_new_within(stringData(from.id), C.size_t(len(from.id)))
	} else {
		result = C.nativane_go_app_new(stringData(from.id), C.size_t(len(from.id)))
	}
	if result.status < 0 {
		return nil, startError(result)
	}
	app := &application{id: C.nva_app(result.handle), onError: from.onError, isBuilding: true,
		isWithin: isWithin}
	result = C.nativane_go_app_on_error(app.id, newHandle(app))
	if result.status < 0 {
		return nil, startError(result)
	}
	return app, nil
}

func startError(result C.nativane_go_result) error {
	return errors.New("nativane: the application cannot start: " + message(result))
}

// message takes the message out of the result of a call that has failed.
func message(result C.nativane_go_result) string {
	defer C.free(unsafe.Pointer(result.message))
	return C.GoString(result.message)
}

func (app *application) build(build func(UI) error) error {
	hasReturned := false
	var own error
	defer func() {
		if hasReturned && own == nil && len(app.collected) == 0 {
			return
		}
		C.nativane_go_node(C.nativane_go_node_fn(C.nva_app_destroy), C.nva_node(app.id))
		app.hasEnded.Store(true)
		if !hasReturned {
			// Perhaps the reason for the panic, and nobody else will tell.
			for _, err := range app.collected {
				printError(err)
			}
		}
	}()
	own = build(UI{app})
	hasReturned = true
	app.isBuilding = false
	if own != nil || len(app.collected) > 0 {
		return &BuildError{Errors: app.collected, Err: own}
	}
	return nil
}

func (app *application) run() error {
	defer func() {
		app.hasEnded.Store(true)
		// The handler would have got these in a turn that has not come.
		for _, err := range app.held {
			printError(err)
		}
		app.held = nil
	}()
	return runError(C.nativane_go_app_run(app.id))
}

// runError is what Run and Start return for the result of the library.
func runError(result C.nativane_go_result) error {
	switch {
	case result.status >= 0:
		return nil
	case result.status == C.NVA_ERROR_INTERFACE:
		message(result)
		return errors.New("nativane: the interface has no window: make one with ui.Window()")
	case result.status == C.NVA_ERROR_TURN:
		return errors.New("nativane: the application has failed: " + message(result))
	default:
		return startError(result)
	}
}

// report collects an error, tells the handler of the application, or prints it.
func (app *application) report(err *Error) {
	if err.Line == 0 && err.Type != "" && app.running != nil {
		err.File, err.Line = app.running.at.position()
	}
	if app.isBuilding {
		app.collected = append(app.collected, err)
		return
	}
	// Those that the handler itself makes are printed.
	if app.onError == nil || app.isHandling {
		printError(err)
		return
	}
	// While something is computed, the handler could not set a state, and what it made
	// for a row would go with that.
	if app.computed > 0 || app.computing > 0 {
		app.hold(err)
		return
	}
	app.tellHeld()
	app.tell(err)
}

// hold keeps an error until nothing is computed any more. The handler gets it in the next
// turn, or before the next error.
func (app *application) hold(err *Error) {
	app.held = append(app.held, err)
	if len(app.held) == 1 {
		// If the application ends before, run prints them.
		app.post(&callback{app: app, run: app.tellHeld})
	}
}

func (app *application) tellHeld() {
	// One that the handler makes itself does not call it again.
	for len(app.held) > 0 && !app.isHandling {
		err := app.held[0]
		app.held = app.held[1:]
		app.tell(err)
	}
}

func (app *application) tell(err *Error) {
	app.isHandling = true
	defer func() { app.isHandling = false }()
	from := call{of: "App", method: "OnError"}
	if failed := from.try(func() { app.onError(err) }); failed != nil {
		printError(failed)
	}
}

// whileComputed runs what the library asks for while it computes something. Errors wait
// until it has done so.
func (app *application) whileComputed(function func()) {
	app.computed++
	// Also after a panic.
	defer func() { app.computed-- }()
	function()
}

// compute runs something that only computes: no state and no records can be changed
// meanwhile.
func (app *application) compute(function func()) {
	app.computing++
	// Also after a panic.
	defer func() { app.computing-- }()
	function()
}

// attempt runs a function of the application that the library of an extension has called,
// or nobody: it only computes, and its panic is an error of the application. Whether
// there was none.
func (app *application) attempt(c *callback, function func()) bool {
	// The loop of an application of Start is not that of a call of this package.
	if app.current != 0 {
		defer C.nativane_go_set_current(C.nativane_go_set_current(app.current))
	}
	before := app.running
	app.running = c
	defer func() { app.running = before }()
	isDone := true
	app.compute(func() {
		// Told here, so that the error waits until nothing is computed any more.
		if failed := c.try(function); failed != nil {
			isDone = false
			app.report(failed)
		}
	})
	return isDone
}

// signalFunction is a function of the application that computes a signal, and what that
// signal follows.
type signalFunction struct {
	call   call
	inputs [2]C.nva_signal
	// Whether it has read something else.
	isTold bool
}

// following runs a function that computes a signal.
func (app *application) following(by *signalFunction, function func()) {
	// Nothing changes after the end, when every goroutine may do this, so nothing gets
	// out of date. The same holds without an application.
	if app == nowhere || app.hasEnded.Load() {
		function()
		return
	}
	depth := len(app.functions)
	app.functions = append(app.functions, by)
	// Also after a panic.
	defer func() { app.functions = app.functions[:depth] }()
	function()
}

// reads is called when the application reads a signal, or records with this one, on its
// goroutine and before its end. It reports that if the function of another signal does it,
// which would not learn of a change.
func (app *application) reads(id C.nva_signal, wrong func() string) {
	if len(app.functions) == 0 {
		return
	}
	by := app.functions[len(app.functions)-1]
	if by.isTold || id == by.inputs[0] || id == by.inputs[1] {
		return
	}
	by.isTold = true
	err := by.call.error(wrong())
	if err.Line != 0 {
		line := fmt.Sprint(err.File, ":", err.Line)
		if app.toldAt[line] {
			return
		}
		if app.toldAt == nil {
			app.toldAt = map[string]bool{}
		}
		app.toldAt[line] = true
	}
	app.report(err)
}

// isComputing says whether a change is refused for that reason, which is reported then, in
// the words of the library.
func (app *application) isComputing(of, method string) bool {
	if app.computing > 0 {
		app.report((&call{of, method, here()}).error(onlyComputes))
	}
	return app.computing > 0
}

// check reports the error of a call, if it is one. Whether it is none.
func (app *application) check(result C.nativane_go_result, of, method string) bool {
	if result.status >= 0 {
		return true
	}
	app.reportResult(result, &call{of, method, here()})
	return false
}

func (app *application) reportResult(result C.nativane_go_result, from *call) {
	text := message(result)
	if result.status == C.NVA_ERROR_CALLBACK && result.is_told != 0 && app.failed != nil {
		app.report(app.failed)
		return
	}
	// The library has printed it already: it does not call its handler while that
	// runs.
	if app.isToldByLibrary && result.is_told == 0 &&
		result.status != C.NVA_ERROR_THREAD && result.status != C.NVA_ERROR_ENDED {
		return
	}
	if result.status == C.NVA_ERROR_THREAD {
		start := "App.Run"
		if app.isWithin {
			start = "App.Start"
		}
		text = "this belongs to the goroutine that has called " + start + ": bring the work there with UI.Post"
	}
	err := from.error(text)
	if result.is_told != 0 {
		app.report(err)
		return
	}
	// On another thread or after the end the handler must not run.
	printError(err)
}

// complain reports an error that the binding itself has found, before a call of
// the library. What belongs to no application, such as a nil signal, is told to
// the one of this goroutine.
func (app *application) complain(from *call, message string) {
	if app == nil || app == nowhere {
		current := C.nativane_go_current()
		if current == 0 {
			printError(from.error(message))
			return
		}
		app = cgo.Handle(current).Value().(*application)
	}
	// Another goroutine gets the error for that, and the present one another way.
	if result := C.nativane_go_app_check(app.id); result.status < 0 {
		app.reportResult(result, from)
		return
	}
	app.report(from.error(message))
}

// callback is a function of the application that the library calls, and where it
// was given to the binding. It is a [cgo.Handle] for the library, which releases
// it exactly once.
type callback struct {
	call
	app *application
	run any
	// Called when the library releases it, or nil.
	forget func()
}

func newHandle(value any) C.uintptr_t { return C.uintptr_t(cgo.NewHandle(value)) }

// try runs a function of the application and returns its panic, if there is one.
func (c *call) try(function func()) (failed *Error) {
	hasReturned := false
	defer func() {
		if hasReturned {
			return
		}
		if value := recover(); value != nil {
			failed = c.panicked(value, debug.Stack())
			return
		}
		c.exited()
	}()
	function()
	hasReturned = true
	return nil
}

// exited is called while runtime.Goexit ends the goroutine. Nothing can stop
// that, and the frames of C below are never returned to.
func (c *call) exited() {
	printError(c.error("runtime.Goexit was called, which ends the application: it has to return"))
	// Without its goroutine main, a program would hang. Any other one may end,
	// so that FailNow in a handler ends a test as it should.
	if C.nativane_go_is_main_thread() != 0 {
		os.Exit(2)
	}
}

// guard runs a function inside a callback of the library, which no panic may
// leave.
func (c *callback) guard(function func()) {
	// The loop of an application of Start is not that of a call of this package.
	if c.app.current != 0 {
		defer C.nativane_go_set_current(C.nativane_go_set_current(c.app.current))
	}
	before := c.app.running
	c.app.running = c
	failed := c.try(function)
	c.app.running = before
	if failed == nil {
		return
	}
	c.fail(failed)
}

// fail says that the callback which is running has failed.
func (c *callback) fail(failed *Error) {
	c.app.failed = failed
	c.app.isFailedComputed = c.app.computed > 0
	C.nva_callback_fail(stringData(failed.Message), C.size_t(len(failed.Message)))
}

// stringData is the start of a text for the library, which copies it.
func stringData(text string) *C.char {
	if text == "" {
		return nil
	}
	return (*C.char)(unsafe.Pointer(unsafe.StringData(text)))
}

// listData are texts for the library, one after the other, and the length of each.
func listData(texts []string) (string, []C.size_t) {
	lengths := make([]C.size_t, len(texts))
	for index, text := range texts {
		lengths[index] = C.size_t(len(text))
	}
	return strings.Join(texts, ""), lengths
}

// post runs a function on the goroutine of the application. Every goroutine may
// call it. It returns whether the function is on the way.
func (app *application) post(function *callback) bool {
	if app.hasEnded.Load() {
		return false
	}
	result := C.nativane_go_app_post(app.id, newHandle(function))
	if result.status < 0 {
		message(result)
		return false
	}
	return true
}

// unusedSignals are those that the application cannot reach any more. The
// garbage collector says so on a goroutine of its own, and only the application
// may release them. They wait for each other, since each task is a turn.
type unusedSignals struct {
	mutex sync.Mutex
	ids   []C.nva_signal
}

// release gives a signal back. Every goroutine may call it.
func (app *application) release(id C.nva_signal) {
	if app.hasEnded.Load() {
		return
	}
	app.unused.mutex.Lock()
	app.unused.ids = append(app.unused.ids, id)
	isFirst := len(app.unused.ids) == 1
	app.unused.mutex.Unlock()
	if isFirst {
		app.post(&callback{app: app, run: app.releaseUnused})
	}
}

func (app *application) releaseUnused() {
	app.unused.mutex.Lock()
	ids := app.unused.ids
	app.unused.ids = nil
	app.unused.mutex.Unlock()
	for _, id := range ids {
		C.nva_signal_release(id)
	}
}
