package nativane

/*
#include "bridge.h"
*/
import "C"

import (
	"fmt"
	"reflect"
	"unsafe"

	"github.com/ventrion/nativane/bindings/go/internal/platform"
)

// node is what the handles of all kinds have in common. It is a small value and
// can be compared: two handles are equal if they stand for the same node.
type node struct {
	app *application
	id  C.nva_node
}

// Handle is the node in the library, for tools and tests that work below this
// API. It is 0 if the node could not be made, which is an error of its own.
func (n node) Handle() uint64 { return uint64(n.id) }

// isUsable is false for a node that could not be made. That was reported, so
// whatever is done with it is not. The zero value of a handle is reported here.
func (n node) isUsable(of, method string) bool {
	if n.app == nil {
		message := fmt.Sprintf("there is no node: make one with UI.%s", of)
		// That of an extension has a constructor of its own.
		if _, isKind := reflect.TypeFor[UI]().MethodByName(of); !isKind {
			message = "there is no node: the handle is a zero value"
		}
		n.app.complain(&call{of, method, here()}, message)
	}
	return n.id != 0
}

// change does something with the node that needs nothing else.
func (n node) change(function C.nativane_go_node_fn, of, method string) {
	if n.isUsable(of, method) {
		n.app.check(C.nativane_go_node(function, n.id), of, method)
	}
}

func (n node) setBool(function C.nativane_go_bool_fn, of, method string, value bool) {
	if n.isUsable(of, method) {
		n.app.check(C.nativane_go_set_bool(function, n.id, boolOf(value)), of, method)
	}
}

// setNumber sets a number or a length.
func (n node) setNumber(function C.nativane_go_number_fn, of, method string, value float64) {
	if n.isUsable(of, method) {
		n.app.check(C.nativane_go_set_number(function, n.id, C.double(value)), of, method)
	}
}

func (n node) setInsets(function C.nativane_go_insets_fn, of, method string, value Insets) {
	if n.isUsable(of, method) {
		n.app.check(C.nativane_go_set_insets(function, n.id, C.double(value.Top),
			C.double(value.Right), C.double(value.Bottom), C.double(value.Left)), of, method)
	}
}

func (n node) setEnum(function C.nativane_go_enum_fn, of, method string, value int32) {
	if n.isUsable(of, method) {
		n.app.check(C.nativane_go_set_enum(function, n.id, C.int32_t(value)), of, method)
	}
}

func (n node) setString(function C.nativane_go_string_fn, of, method string, value string) {
	if n.isUsable(of, method) {
		n.app.check(C.nativane_go_set_string(function, n.id, stringData(value),
			C.size_t(len(value))), of, method)
	}
}

func (n node) setBytes(function C.nativane_go_bytes_fn, of, method string, value []byte) {
	if n.isUsable(of, method) {
		n.app.check(C.nativane_go_set_bytes(function, n.id, unsafe.Pointer(unsafe.SliceData(value)),
			C.size_t(len(value))), of, method)
	}
}

func (n node) setStrings(function C.nativane_go_strings_fn, of, method string, texts []string) {
	if n.isUsable(of, method) {
		data, lengths := listData(texts)
		n.app.check(C.nativane_go_set_strings(function, n.id, stringData(data),
			unsafe.SliceData(lengths), C.size_t(len(texts))), of, method)
	}
}

const nilHandler = "the handler is nil"

// handler is the callback for a handler, and false if there is none to be given.
func (n node) handler(of, method string, run any, isNil bool) (*callback, bool) {
	if !n.isUsable(of, method) {
		return nil, false
	}
	from := call{of, method, here()}
	if isNil {
		n.app.complain(&from, nilHandler)
		return nil, false
	}
	return &callback{call: from, app: n.app, run: run}, true
}

func (n node) onEvent(function C.nativane_go_event_fn, of, method string, run func()) {
	c, isGiven := n.handler(of, method, run, run == nil)
	if !isGiven {
		return
	}
	// The click on a header may sort records as well, which the column keeps.
	if of == "TableColumn" && method == "OnClick" {
		// What it keeps is not to be looked at on another goroutine.
		if !n.app.check(C.nativane_go_app_check(n.app.id), of, method) {
			return
		}
		if click := n.app.columnClick(n.id, c.call); click != nil {
			click.heard = c
		}
		return
	}
	n.app.check(C.nativane_go_on_event(function, n.id, newHandle(c)), of, method)
}

func (n node) onBoolEvent(function C.nativane_go_bool_event_fn, of, method string, run func(bool)) {
	if c, isGiven := n.handler(of, method, run, run == nil); isGiven {
		n.app.check(C.nativane_go_on_bool_event(function, n.id, newHandle(c)), of, method)
	}
}

func (n node) onF64Event(function C.nativane_go_f64_event_fn, of, method string,
	run func(float64),
) {
	if c, isGiven := n.handler(of, method, run, run == nil); isGiven {
		n.app.check(C.nativane_go_on_f64_event(function, n.id, newHandle(c)), of, method)
	}
}

func (n node) onStringEvent(function C.nativane_go_string_event_fn, of, method string,
	run func(string),
) {
	if c, isGiven := n.handler(of, method, run, run == nil); isGiven {
		n.app.check(C.nativane_go_on_string_event(function, n.id, newHandle(c)), of, method)
	}
}

func (n node) onStringsEvent(function C.nativane_go_strings_event_fn, of, method string,
	run func([]string),
) {
	if c, isGiven := n.handler(of, method, run, run == nil); isGiven {
		n.app.check(C.nativane_go_on_strings_event(function, n.id, newHandle(c)), of, method)
	}
}

// A Child is a node that can be in another one, of whatever kind: every kind but
// a [Window], a [Dialog] and a [Message]. A function that makes a part of an interface can return it.
type Child interface {
	// Handle is the node in the library, for tools and tests.
	Handle() uint64

	asChild() node
}

// item is what the kinds embed whose nodes can be a [Child].
type item struct{ node }

func (i item) asChild() node { return i.node }

// An Owner is what a [Dialog] or a [Message] can be opened over: a [Window] or a Dialog.
type Owner interface {
	// Handle is the node in the library, for tools and tests.
	Handle() uint64

	asOwner() node
}

// window is what the kinds embed that are an [Owner].
type window struct{ node }

func (w window) asOwner() node { return w.node }

func (n node) open(of, method string, owner Owner) {
	if !n.isUsable(of, method) {
		return
	}
	given := nodeOfOwner(owner)
	if given.app == nil {
		n.app.complain(&call{of, method, here()}, "the owner is nil")
	} else if given.id != 0 {
		n.app.check(C.nativane_go_open(n.id, given.id), of, method)
	}
}

// setNode sets a property whose value is another node.
func (n node) setNode(function C.nativane_go_node_value_fn, of, method string, other Child) {
	if !n.isUsable(of, method) {
		return
	}
	given := nodeOf(other)
	if given.app == nil {
		n.app.complain(&call{of, method, here()}, "the node is nil")
	} else if given.id != 0 {
		n.app.check(C.nativane_go_set_node(function, n.id, given.id), of, method)
	}
}

func (n node) contextMenu(of, method string, menu node) {
	if !n.isUsable(of, method) {
		return
	}
	if menu.app == nil {
		n.app.complain(&call{of, method, here()}, "the Menu is a zero value")
	} else if menu.id != 0 {
		n.app.check(C.nativane_go_set_context_menu(n.id, menu.id), of, method)
	}
}

// nodeOfOwner is what [nodeOf] is for a child.
func nodeOfOwner(owner Owner) (of node) {
	defer func() { _ = recover() }()
	return owner.asOwner()
}

func (n node) append(of, method string, children ...Child) {
	if !n.isUsable(of, method) {
		return
	}
	for _, child := range children {
		if child, isGiven := n.child(of, method, child); isGiven {
			n.app.check(C.nativane_go_append(n.id, child), of, method)
		}
	}
}

func (n node) insert(of, method string, index int, child Child) {
	if !n.isUsable(of, method) {
		return
	}
	if index < 0 {
		n.app.complain(&call{of, method, here()}, fmt.Sprintf("there is no position %d", index))
		return
	}
	if child, isGiven := n.child(of, method, child); isGiven {
		n.app.check(C.nativane_go_insert(n.id, child, C.size_t(index)), of, method)
	}
}

// child is the number of a node that is to become a child, and false if there is
// none.
func (n node) child(of, method string, child Child) (C.nva_node, bool) {
	given := nodeOf(child)
	if given.app == nil {
		n.app.complain(&call{of, method, here()}, "the child is nil")
		return 0, false
	}
	return given.id, given.id != 0
}

// nodeOf is the node of a child, and the zero value if there is none. A nil
// pointer to a handle is a [Child] as well, as is a struct that embeds one, and
// asking that for its node panics.
func nodeOf(child Child) (of node) {
	defer func() { _ = recover() }()
	return child.asChild()
}

// A UI makes the nodes and the states of an application.
//
// The function given to [App.Run] gets it. It is a small value, so a handler that
// makes nodes later just uses it. Besides one method for each kind of node it has
// [UI.Post] and [UI.Quit]; [NewState] makes a state, and [NewRecords] what a [Table] or a
// [List] shows.
type UI struct {
	app *application
}

func (ui UI) isUsable(of, method string) bool {
	if ui.app == nil {
		ui.app.complain(&call{of, method, here()},
			"the UI is empty: the function given to App.Run gets one")
		return false
	}
	return ui.app != nowhere
}

// make makes a node with the function for its kind.
func (ui UI) make(function C.nativane_go_make_fn, method string) node {
	if !ui.isUsable("UI", method) {
		return node{app: nowhere}
	}
	result := C.nativane_go_make(function, ui.app.id)
	ui.app.check(result, "UI", method)
	return node{ui.app, C.nva_node(result.handle)}
}

// Post runs a function on the goroutine of the application, in its next turn.
// This is how another goroutine, one that downloads something for example, brings
// its result into the interface. It may be called on any goroutine:
//
//	go func() {
//		text := download()
//		ui.Post(func() { result.Set(text) })
//	}()
//
// States and nodes may travel through the other goroutine like this, but only the
// function uses them. Functions run in the order of the calls, and never inside
// Post. If the application ends first, the function does not run.
//
// Post returns whether the function is on the way. It returns false once the
// application is ending, so that a goroutine can stop. [App.Run] may not have
// returned by then: wait until it has before reading states or signals.
//
// The window goes on to react, however much is posted: a turn has 8 ms for it and
// leaves the rest to the next. Nothing tells a goroutine that it posts faster than
// the application gets the functions done, so one that reports its progress should
// do so no more often than the screen changes.
func (ui UI) Post(function func()) bool {
	if !ui.isUsable("UI", "Post") {
		return false
	}
	from := call{"UI", "Post", here()}
	if function == nil {
		// No goroutine is wrong here, but the application is told on its own only.
		if result := C.nativane_go_app_check(ui.app.id); result.status < 0 {
			message(result)
			printError(from.error(nilFunction))
		} else {
			ui.app.report(from.error(nilFunction))
		}
		return false
	}
	return ui.app.post(&callback{call: from, app: ui.app, run: function})
}

// CopyText puts a text on the clipboard, in place of what is there, for a button such
// as "Copy link". Text fields copy by themselves.
//
//	ui.Button().Text("Copy link").OnClick(func() { ui.CopyText(link) })
//
// It takes effect after the handler that is running, or when the application starts. If
// the platform refuses the text, the error handler is told.
func (ui UI) CopyText(text string) {
	if ui.isUsable("UI", "CopyText") && !ui.app.isComputing("UI", "CopyText") {
		ui.app.check(C.nativane_go_app_copy_text(ui.app.id, stringData(text),
			C.size_t(len(text))), "UI", "CopyText")
	}
}

// PasteText reads the text on the clipboard and gives it to a function, with "\n" for
// each line break. Text fields paste by themselves.
//
//	ui.Button().Text("Paste").OnClick(func() { ui.PasteText(address.Set) })
//
// The function runs once and later, never inside PasteText: many platforms answer later,
// and may ask the user first. It gets an empty text if there is none, or if it is refused.
// If the application ends before the answer, the function does not run.
func (ui UI) PasteText(function func(string)) {
	if !ui.isUsable("UI", "PasteText") || ui.app.isComputing("UI", "PasteText") {
		return
	}
	from := call{"UI", "PasteText", here()}
	if function == nil {
		ui.app.complain(&from, nilFunction)
		return
	}
	handler := newHandle(&callback{call: from, app: ui.app, run: function})
	ui.app.check(C.nativane_go_app_paste_text(ui.app.id, handler), "UI", "PasteText")
}

// Quit ends the application, for a "Quit" in a menu: it closes all windows
// without asking their OnCloseRequested, and runs their OnClosed. A window that
// one of these handlers opens is not shown. [App.Run] then returns.
//
// It takes effect after the handler that is running, and after the handlers for what
// the user has done before. It does not wait for posted functions: those that have
// not run do not run any more. To end after them, post it: ui.Post(ui.Quit). It may
// be called on any goroutine, for example when a signal of the system arrives, and
// does nothing after the end.
func (ui UI) Quit() {
	if ui.isUsable("UI", "Quit") {
		C.nva_app_quit(ui.app.id)
	}
}

// Handle is the application in the library, for tools and tests that work below
// this API.
func (ui UI) Handle() uint64 {
	if ui.app == nil {
		return 0
	}
	return uint64(ui.app.id)
}

func init() {
	platform.Widget = func(window any, of, method string, function unsafe.Pointer) unsafe.Pointer {
		n := window.(Window).node
		if !n.isUsable(of, method) {
			return nil
		}
		var widget unsafe.Pointer
		result := C.nativane_go_widget(C.nativane_go_widget_fn(function), n.id, &widget)
		if !n.app.check(result, of, method) {
			return nil
		}
		return widget
	}
	platform.Call = func(host any, of, method string, function unsafe.Pointer) {
		n := host.(NativeHost).node
		if n.isUsable("NativeHost", method) {
			n.app.check(C.nativane_go_node(C.nativane_go_node_fn(function), n.id), of, method)
		}
	}
	platform.CallWith = func(host any, of, method string, function unsafe.Pointer, argument uintptr) {
		n := host.(NativeHost).node
		if n.isUsable("NativeHost", method) {
			n.app.check(C.nativane_go_pointer(C.nativane_go_pointer_fn(function), n.id,
				C.uintptr_t(argument)), of, method)
		}
	}
	platform.Control = func(ui any, of, method string, function unsafe.Pointer, class, text string,
		style uint32, width, height float64) uintptr {
		app := ui.(UI).app
		if !ui.(UI).isUsable(of, method) {
			return 0
		}
		result := C.nativane_go_control(C.nativane_go_control_fn(function), app.id,
			stringData(class), C.size_t(len(class)), stringData(text), C.size_t(len(text)),
			C.uint32_t(style), C.double(width), C.double(height))
		app.check(result, of, method)
		return uintptr(result.handle)
	}
}
