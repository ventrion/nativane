package nativane

// What the binding of an extension is made with: a library of its own in C that makes a
// widget, whose handle is a type of its own and is used like those of Nativane.
//
// nativane-bindgen writes such a binding from the description of the extension, so an
// application calls none of the functions here. It looks like this for a kind, with cgo
// for the functions in acme_gauge.h:
//
//	type Gauge struct {
//		nativane.Extension[Gauge]
//		of *C.acme_gauge_gauge
//	}
//
//	func (g Gauge) Level(level float64) Gauge {
//		return nativane.ExtensionSet(g, "Level", "level", level, g.setLevel)
//	}
//
// An enum of the extension is a type with a method String, which returns the name in the
// description, and the empty string for a value that it does not have.
//
// The package that declares such a type is taken as the binding: errors name the line of
// who calls it.

/*
#include "bridge.h"
*/
import "C"

import (
	"fmt"
	"math"
	"reflect"
	"runtime/cgo"
	"strconv"
	"sync"
	"unsafe"
)

// An ExtensionLibrary is the shared library of an extension.
type ExtensionLibrary struct {
	// Version is what it was built with, and Needs what the binding was written for:
	// the major part times 65536 plus the minor one.
	Version func() uint32
	Needs   uint32
	// LastError says what was wrong with the last call that has failed.
	LastError func() string
}

// setContent returns the function that shows a widget in a host. A program that links it
// by its name could not use the library that was built without a platform, for tests.
var setContent = sync.OnceValue(func() unsafe.Pointer { return C.nativane_go_set_content() })

// An ExtensionInstance is one of the library.
type ExtensionInstance struct {
	// Widget is its GtkWidget, HWND or NSView, and 0 for a stand-in without one.
	Widget uintptr
	// Free is the end of it.
	Free func()
}

// ExtensionTell gives the library of an extension a function and its user data, and
// returns the status.
type ExtensionTell func(function, userData unsafe.Pointer) int32

// Extension is what the handle of an extension has as every [NativeHost] has it. The type
// of a kind embeds it with itself as Self:
//
//	type Gauge struct{ nativane.Extension[Gauge] }
type Extension[Self any] struct {
	item
	ref *extended
}

// ExtensionHandle is the handle of an extension, of any kind.
type ExtensionHandle interface {
	Followable

	extension() (node, *extended)
}

func (e Extension[Self]) extension() (node, *extended) { return e.node, e.ref }

func (e Extension[Self]) followed() (node, string) { return e.node, e.name() }

// name is that of the type, for errors and agents.
func (Extension[Self]) name() string { return reflect.TypeFor[Self]().Name() }

// self is the handle that embeds this one, or a zero value for a zero value.
func (e Extension[Self]) self() Self {
	var self Self
	if e.ref != nil {
		self, _ = e.ref.self.(Self)
	}
	return self
}

// extended is an instance, with what the binding keeps for it. An effect of the node
// owns it.
type extended struct {
	app     *application
	node    C.nva_node
	kind    string
	self    any
	made    call
	library *ExtensionLibrary
	// The property that is the value for an agent.
	value string
	// The node is gone, and so is the instance.
	hasEnded bool
	// How many internal events of it run, during which it is not freed.
	hearing    int
	free       func()
	properties map[string]*tracked
	slots      map[string]*eventSlot
}

// tracked is what is known of a property.
type tracked struct {
	// How many events wait that tell of a change of it.
	queued int
	// Whether the handler of such an event runs.
	isHandled bool
	// What the last event said that the widget has, until it is given something else.
	has any
	// The effect with which it follows a signal, what that does, and the effect that
	// did it once more after the last event.
	follows, again C.nva_effect
	show           func()
	// Gives the widget a value that was held back while events waited.
	waits func()
}

// eventSlot is one event, whose function the library is given once.
type eventSlot struct {
	instance *extended
	handle   cgo.Handle
	// The method that sets the handler.
	name string
	// The property that the event tells of.
	property *tracked
	// Called with the value of the event, nil without one.
	handler *callback
	// Tells the library that an event was handled, nil if it does not ask for that.
	heard *callback
	// The value of the type of the handler, and whether the binding knows it.
	value func(told any) (any, bool)
	// Whether the handler is that of an internal event, which runs at once, and
	// whether it does now.
	isHeard, isRunning bool
}

// NewExtension makes a node of the kind Self and its instance, for the constructor in the
// binding of an extension. create makes an instance I, or returns false if the library
// cannot, which then says why. wrap makes the handle from what Self embeds and from that
// instance, which is the zero value if there is none. It is called last, so that every
// handle has it, also those that the shared methods return.
//
// An error is one of the method "New", and the handle can be used without another one.
func NewExtension[Self ExtensionHandle, I any](ui UI, library *ExtensionLibrary,
	create func() (I, ExtensionInstance, bool), wrap func(Extension[Self], I) Self,
) Self {
	// Those that no turn was left for.
	freeEnded()
	of := reflect.TypeFor[Self]()
	bindings.Store(of.PkgPath()+".", nil)
	kind := of.Name()
	ref := &extended{kind: kind, library: library}
	handle := func(id C.nva_node, instance I) Self {
		self := wrap(Extension[Self]{item{node{ui.app, id}}, ref}, instance)
		ref.self = self
		return self
	}
	var none I
	if !ui.isUsable(kind, "New") {
		return handle(0, none)
	}
	ref.app, ref.made = ui.app, call{kind, "New", here()}
	// Checked first, as it also says that this is the goroutine of the application.
	made := C.nativane_go_make(C.nativane_go_make_fn(C.nva_native_host_new), ui.app.id)
	if made.status < 0 {
		ui.app.reportResult(made, &ref.made)
		return handle(0, none)
	}
	ref.node = C.nva_node(made.handle)
	var instance I
	isFilled := ref.fill(func() (ExtensionInstance, bool) {
		of, shared, isMade := create()
		instance = of
		return shared, isMade
	})
	if !isFilled {
		ui.app.check(C.nativane_go_node(C.nativane_go_node_fn(C.nva_node_destroy), ref.node),
			kind, "New")
		return handle(0, none)
	}
	return handle(ref.node, instance)
}

// fill puts an instance into the new node. It reports what is wrong.
func (e *extended) fill(create func() (ExtensionInstance, bool)) bool {
	version, needs := e.library.Version(), e.library.Needs
	// Before 1.0 nothing is promised, as in the C ABI.
	major := needs >> 16
	isServed := version>>16 == major && version >= needs && (major > 0 || version == needs)
	if !isServed {
		e.app.report(e.made.error(fmt.Sprintf("the library has the version %d.%d, and this needs %d.%d",
			version>>16, version&0xFFFF, needs>>16, needs&0xFFFF)))
		return false
	}
	instance, isMade := create()
	if !isMade {
		e.app.report(e.made.error(e.library.LastError()))
		return false
	}
	e.free = instance.Free
	if instance.Widget != 0 {
		show := setContent()
		if show == nil {
			// Else the widget would be missing and nothing would say so.
			e.app.report(e.made.error("there is a widget, and the library of Nativane " +
				"has no function that shows the widget: it is built without the platform"))
			e.release()
			return false
		}
		shown := C.nativane_go_pointer(C.nativane_go_pointer_fn(show), e.node,
			C.uintptr_t(instance.Widget))
		// Without a screen there is nothing to show it in.
		if shown.status < 0 && shown.status != C.NVA_ERROR_CAPABILITY {
			e.app.reportResult(shown, &e.made)
			e.release()
			return false
		}
	}
	if !e.setText(C.nativane_go_string_fn(C.nva_native_host_set_kind_name), e.kind, "New") {
		e.release()
		return false
	}
	// The effect runs once and does nothing. It ends with the node, and the instance
	// with it. One that is refused is released at once.
	owner := &callback{call: e.made, app: e.app, run: func() {}, forget: e.release}
	result := C.nativane_go_effect_new(e.node, 0, newHandle(owner))
	if result.status < 0 {
		e.app.reportResult(result, &e.made)
		return false
	}
	return true
}

// release is the end of the node.
func (e *extended) release() {
	e.hasEnded = true
	// Else `hear` has the instance freed once the library is through with it.
	if e.hearing == 0 {
		e.finish()
	}
}

// freeLater frees the instance in the next turn, or with the end of the application.
// The library has called an internal event, and goes on with the instance when that
// has returned.
func (e *extended) freeLater() {
	// A post that is refused releases what it was given at once, which is too early.
	// The library refuses none before the application has ended, and calls nobody
	// after that.
	isPosting := true
	isPosted := e.app.post(&callback{app: e.app, run: func() {}, forget: func() {
		if !isPosting {
			e.finish()
		}
	}})
	isPosting = false
	// The application has ended, such as within this event. The next extension that is
	// made on this thread frees it.
	if !isPosted {
		ended.Lock()
		defer ended.Unlock()
		if ended.on == nil {
			ended.on = map[C.uintptr_t][]*extended{}
		}
		thread := C.nativane_go_thread()
		ended.on[thread] = append(ended.on[thread], e)
	}
}

// ended are the instances that no turn is left for, by the thread of their application,
// which is the one that their libraries take a call on.
var ended struct {
	sync.Mutex
	on map[C.uintptr_t][]*extended
}

// freeEnded frees those of this thread.
func freeEnded() {
	thread := C.nativane_go_thread()
	ended.Lock()
	all := ended.on[thread]
	delete(ended.on, thread)
	ended.Unlock()
	// Nothing is locked while the libraries end them.
	for _, e := range all {
		e.finish()
	}
}

// finish frees the instance, and what the library was given lives until that has
// returned.
func (e *extended) finish() {
	e.free()
	for _, slot := range e.slots {
		slot.handle.Delete()
		slot.handler = nil
	}
	e.slots, e.properties = nil, nil
}

func (e *extended) setText(function C.nativane_go_string_fn, text, method string) bool {
	result := C.nativane_go_set_string(function, e.node, stringData(text), C.size_t(len(text)))
	return e.app.check(result, e.kind, method)
}

// reach is the instance, unless the node has ended or this is another goroutine than
// that of the application, which is reported. Nothing of the instance is looked at
// before.
func reach(of ExtensionHandle, method string) *extended {
	n, e := of.extension()
	if n.app == nil {
		// The type is known to the handle alone.
		of := reflect.TypeOf(of).Name()
		n.app.complain(&call{of, method, here()}, "there is no node: the handle is a zero value")
		return nil
	}
	if n.id == 0 {
		return nil
	}
	// It has the name already, so this only asks.
	if !e.setText(C.nativane_go_string_fn(C.nva_native_host_set_kind_name), e.kind, method) {
		return nil
	}
	return e
}

// succeeds reports the error of a call of the library, if it is one.
func (e *extended) succeeds(status int32, from *call) bool {
	if status >= 0 {
		return true
	}
	e.app.report(from.error(e.library.LastError()))
	return false
}

func (e *extended) property(name string) *tracked {
	if e.properties == nil {
		e.properties = map[string]*tracked{}
	}
	found := e.properties[name]
	if found == nil {
		found = &tracked{}
		e.properties[name] = found
	}
	return found
}

// isUnknown says whether a value of an enum is one that the binding does not have, which a
// newer library may tell of.
func isUnknown(value any) bool {
	name, hasName := value.(fmt.Stringer)
	return hasName && name.String() == ""
}

// textOfValue is a value for an agent.
func textOfValue(value any) string {
	number, isNumber := value.(float64)
	switch {
	case isUnknown(value):
		return fmt.Sprintf("%d", value)
	case !isNumber:
		return fmt.Sprint(value)
	case math.IsInf(number, 1):
		return "inf"
	case math.IsInf(number, -1):
		return "-inf"
	case math.IsNaN(number):
		return "nan"
	}
	// As C and most languages write it.
	for precision := 15; precision < 17; precision++ {
		text := strconv.FormatFloat(number, 'g', precision, 64)
		if back, err := strconv.ParseFloat(text, 64); err == nil && back == number {
			return text
		}
	}
	return strconv.FormatFloat(number, 'g', 17, 64)
}

func (e *extended) tellValue(name string, value any) {
	if name == e.value {
		e.setText(C.nativane_go_string_fn(C.nva_native_host_set_value), textOfValue(value), "New")
	}
}

// keptStatus is that of a library whose widget has understood a value and keeps what it
// shows.
const keptStatus = 1

// give gives the widget a value, and says whether that is done or will be.
func give[T comparable](e *extended, name string, property *tracked, value T,
	set func(T) int32, from *call,
) bool {
	// The widget has something newer, and the last event of it compares.
	if property.queued > 0 || property.has == any(value) {
		return true
	}
	status := set(value)
	if !e.succeeds(status, from) {
		return false
	}
	// It has what the last event said, and an agent reads that already.
	if status == keptStatus {
		return true
	}
	property.has = nil
	e.tellValue(name, value)
	return true
}

// effect has a function run in the next turn and then whenever a signal changes. 0 if
// that fails, which is reported.
func (e *extended) effect(signal C.nva_signal, from call, run func()) C.nva_effect {
	c := &callback{call: from, app: e.app, run: run}
	result := C.nativane_go_effect_new(e.node, signal, newHandle(c))
	if result.status < 0 {
		e.app.reportResult(result, &from)
		return 0
	}
	return C.nva_effect(result.handle)
}

func (e *extended) releaseEffect(effect C.nva_effect) {
	if effect != 0 {
		e.app.check(C.nativane_go_effect_release(effect), e.kind, "New")
	}
}

// end takes away what a property follows or waits for.
func (e *extended) end(property *tracked) {
	again, follows := property.again, property.follows
	property.again, property.follows = 0, 0
	property.show, property.waits = nil, nil
	e.releaseEffect(again)
	e.releaseEffect(follows)
}

// compare gives what has waited for the events, and has a property that follows a signal
// look at it again, after all that the handler of the last event has caused: the signal
// may say something else than the widget.
func (e *extended) compare(property *tracked) {
	waits := property.waits
	property.waits = nil
	if waits != nil {
		waits()
	}
	if property.follows == 0 || property.show == nil {
		return
	}
	before := property.again
	property.again = e.effect(0, e.made, property.show)
	e.releaseEffect(before)
}

// ExtensionSet gives a property a value at once, in place of what it was given before.
// While an event waits that tells of a change of it, the value waits too, and is dropped
// if the handler of an older one has given it. method is that of the handle, and property
// the name in the description.
func ExtensionSet[S ExtensionHandle, T comparable](of S, method, property string, value T,
	set func(T) int32,
) S {
	e := reach(of, method)
	if e == nil {
		return of
	}
	from := call{e.kind, method, here()}
	p := e.property(property)
	if p.queued > 0 && !p.isHandled {
		p.waits = func() {
			// One that the library refuses changes nothing, so the signal is still
			// followed.
			if give(e, property, p, value, set, &from) {
				e.end(p)
			}
		}
	} else if give(e, property, p, value, set, &from) {
		// Also while a handler runs with events waiting: what it says of an edit, the
		// next edit makes out of date, so it is dropped.
		e.end(p)
	}
	return of
}

// ExtensionBind has a property follow a signal, in place of what it was given before.
func ExtensionBind[S ExtensionHandle, T comparable](of S, method, property string,
	signal Signal[T], set func(T) int32,
) S {
	e := reach(of, method)
	if e == nil {
		return of
	}
	from := call{e.kind, method, here()}
	follows := coreOf(signal)
	if follows == nil {
		e.app.complain(&from, nilSignal)
		return of
	}
	p := e.property(property)
	// It holds the place with the value and not the signal, so that the signal can be
	// released.
	cell := follows.cell
	show := func() {
		if !e.hasEnded && cell.isThere {
			give(e, property, p, cell.value, set, &from)
		}
	}
	if effect := e.effect(follows.id, from, show); effect != 0 {
		e.end(p)
		p.follows, p.show = effect, show
	}
	return of
}

// ExtensionCall calls the library at once.
func ExtensionCall[S ExtensionHandle](of S, method string, function func() int32) S {
	if e := reach(of, method); e != nil {
		e.succeeds(function(), &call{e.kind, method, here()})
	}
	return of
}

// ExtensionOn sets the handler of an event with a value, in place of the one before. It
// runs in the turn after the event. T is bool, float64, string or an enum of the
// extension.
func ExtensionOn[S ExtensionHandle, T comparable](of S, method string, handler func(T),
	tell ExtensionTell,
) S {
	e := reach(of, method)
	if e == nil {
		return of
	}
	from := call{e.kind, method, here()}
	if handler == nil {
		e.app.complain(&from, nilHandler)
		return of
	}
	if slot := slotFor[T](e, method, tell, &from, false); slot != nil {
		slot.handler = &callback{call: from, app: e.app, run: func(told any) {
			value, _ := told.(T)
			handler(value)
		}}
	}
	return of
}

// ExtensionOnEvent is [ExtensionOn] for an event without a value.
func ExtensionOnEvent[S ExtensionHandle](of S, method string, handler func(),
	tell ExtensionTell,
) S {
	e := reach(of, method)
	if e == nil {
		return of
	}
	from := call{e.kind, method, here()}
	if handler == nil {
		e.app.complain(&from, nilHandler)
		return of
	}
	if slot := slotFor[struct{}](e, method, tell, &from, false); slot != nil {
		slot.handler = &callback{call: from, app: e.app, run: func(any) { handler() }}
	}
	return of
}

// ExtensionHear sets the function of an internal event with a value, which the package
// of the extension hears and no application: it asks for something that the platform
// needs now. It runs at once, within the library, and only computes, as that given to
// [Map]: it must not set a state. A panic is an error, which OnError gets in a turn that
// comes. It never runs within itself, and the instance is not freed while it runs.
func ExtensionHear[S ExtensionHandle, T comparable](of S, method string, function func(T),
	tell ExtensionTell,
) S {
	var run func(any)
	if function != nil {
		run = func(told any) {
			value, _ := told.(T)
			function(value)
		}
	}
	return hearing[T](of, method, run, tell)
}

// ExtensionHearEvent is [ExtensionHear] for an event without a value.
func ExtensionHearEvent[S ExtensionHandle](of S, method string, function func(),
	tell ExtensionTell,
) S {
	var run func(any)
	if function != nil {
		run = func(any) { function() }
	}
	return hearing[struct{}](of, method, run, tell)
}

func hearing[T any, S ExtensionHandle](of S, method string, run func(any),
	tell ExtensionTell,
) S {
	e := reach(of, method)
	if e == nil {
		return of
	}
	from := call{e.kind, method, here()}
	if run == nil {
		e.app.complain(&from, nilFunction)
		return of
	}
	if slot := slotFor[T](e, method, tell, &from, true); slot != nil {
		slot.handler = &callback{call: from, app: e.app, run: run}
	}
	return of
}

// slotFor is the slot of an event. If it is new, the library is given a function for it.
// Nil if it takes none, which is reported.
func slotFor[T any](e *extended, method string, tell ExtensionTell, from *call, isHeard bool,
) *eventSlot {
	if slot := e.slots[method]; slot != nil {
		return slot
	}
	slot := &eventSlot{instance: e, name: method, isHeard: isHeard}
	var function unsafe.Pointer
	of := reflect.TypeFor[T]()
	switch of.Kind() {
	case reflect.Struct:
		function = C.nativane_go_foreign
		slot.value = func(any) (any, bool) { return nil, true }
	case reflect.Float64:
		function = C.nativane_go_foreign_f64
		slot.value = func(told any) (any, bool) { return told, true }
	case reflect.String:
		function = C.nativane_go_foreign_string
		slot.value = func(told any) (any, bool) { return told, true }
	default:
		// A bool or an enum.
		function = C.nativane_go_foreign_i32
		slot.value = func(told any) (any, bool) {
			value := reflect.New(of).Elem()
			number, _ := told.(int32)
			if of.Kind() == reflect.Bool {
				value.SetBool(number != 0)
			} else {
				value.SetInt(int64(number))
			}
			found := value.Interface()
			return found, !isUnknown(found)
		}
	}
	slot.handle = cgo.NewHandle(slot)
	if e.slots == nil {
		e.slots = map[string]*eventSlot{}
	}
	// Before the call, as the library keeps the handle.
	e.slots[method] = slot
	if e.succeeds(tell(function, C.nativane_go_user_data(C.uintptr_t(slot.handle))), from) {
		return slot
	}
	delete(e.slots, method)
	slot.handle.Delete()
	return nil
}

// hear runs the function of an internal event.
func (s *eventSlot) hear(told any) {
	e, handler := s.instance, s.handler
	// Never within itself, whatever the library does.
	if e.hasEnded || s.isRunning || handler == nil {
		return
	}
	value, isKnown := s.value(told)
	s.isRunning = true
	e.hearing++
	// Also after runtime.Goexit.
	defer func() {
		s.isRunning = false
		e.hearing--
		if e.hasEnded && e.hearing == 0 {
			e.freeLater()
		}
	}()
	e.app.attempt(handler, func() {
		if !isKnown {
			e.app.report(handler.error(unknownValue(value)))
			return
		}
		handler.run.(func(any))(value)
	})
}

func unknownValue(value any) string {
	return fmt.Sprintf("the library tells the value %d, which this binding does not know", value)
}

// post is called by the library. That of an event of the application may not call the
// library before this returns.
func (s *eventSlot) post(told any) {
	if s.isHeard {
		s.hear(told)
		return
	}
	if s.property != nil {
		s.property.queued++
	}
	value, isKnown := s.value(told)
	run := func() { s.run(value, isKnown) }
	s.instance.app.post(&callback{call: s.instance.made, app: s.instance.app, run: run})
}

func (s *eventSlot) run(value any, isKnown bool) {
	e, p := s.instance, s.property
	if e.hasEnded {
		return
	}
	if p != nil {
		p.queued--
		p.isHandled = true
		defer func() { p.isHandled = false }()
		p.has = value
		for name, one := range e.properties {
			if one == p {
				e.tellValue(name, value)
			}
		}
	}
	// That of now, also if it sets another one while it runs.
	switch handler := s.handler; {
	case !isKnown:
		// As the handler that would have heard of it, or else the one who made the node.
		from := call{e.kind, s.name, e.made.at}
		if handler != nil {
			from = handler.call
		}
		e.app.report(from.error(unknownValue(value)))
	case handler != nil:
		handler.guard(func() { handler.run.(func(any))(value) })
	}
	if p != nil {
		p.isHandled = false
		if p.queued == 0 && !e.hasEnded {
			e.compare(p)
		}
	}
	// The turn settles all that this has caused, however many rounds that takes, and what
	// is posted in it has the next one.
	if s.heard != nil && !e.hasEnded {
		e.app.post(s.heard)
	}
}

// ExtensionValueForAgent makes a property the value for an agent, and has enter do what
// the user does to choose another one.
func ExtensionValueForAgent[S ExtensionHandle](of S, property string,
	enter func(text string) int32,
) {
	if e := reach(of, "New"); e != nil {
		e.value = property
		e.act(C.nativane_go_string_event_fn(C.nva_native_host_on_set_value), "Enter", enter)
	}
}

// ExtensionEdits has the event with the method event tell of the changes of a property
// that the widget shows already. While one of them waits for its turn, the widget is not
// given the value of a signal, which would be older than what the user sees.
func ExtensionEdits[T comparable, S ExtensionHandle](of S, property, event string,
	tell ExtensionTell,
) {
	if e := reach(of, "New"); e != nil {
		if slot := slotFor[T](e, event, tell, &e.made, false); slot != nil {
			slot.property = e.property(property)
		}
	}
}

// ExtensionHeard has the library learn, by heard with the name of a method, when the
// application has handled an event of the method event: once for each, in their order, in
// the turn after that of the handler. So all that the handler has caused is done, and the
// widget has the value of a signal that says something else than the event. It does not
// learn of it once the node has ended. T is struct{} for an event without a value.
func ExtensionHeard[T comparable, S ExtensionHandle](of S, event string, tell ExtensionTell,
	method string, heard func() int32,
) {
	e := reach(of, "New")
	if e == nil {
		return
	}
	if slot := slotFor[T](e, event, tell, &e.made, false); slot != nil {
		from := call{e.kind, method, e.made.at}
		slot.heard = &callback{call: from, app: e.app, run: func() {
			if !e.hasEnded {
				e.succeeds(heard(), &from)
			}
		}}
	}
}

// ExtensionParts has an agent know the parts of the widget, and click them.
func ExtensionParts[S ExtensionHandle](of S, parts ExtensionTell, click func(name string) int32) {
	e := reach(of, "New")
	if e == nil {
		return
	}
	all := func() []Part {
		var found []Part
		if !e.hasEnded {
			handle := cgo.NewHandle(&found)
			defer handle.Delete()
			e.succeeds(parts(C.nativane_go_foreign_part,
				C.nativane_go_user_data(C.uintptr_t(handle))), &e.made)
		}
		return found
	}
	c := &callback{call: e.made, app: e.app, run: all}
	e.app.check(C.nativane_go_set_parts(e.node, newHandle(c)), e.kind, "New")
	e.act(C.nativane_go_string_event_fn(C.nva_native_host_on_click_part), "ClickPart", click)
}

// act has the library do what an agent does.
func (e *extended) act(on C.nativane_go_string_event_fn, method string, do func(string) int32) {
	from := call{e.kind, method, e.made.at}
	c := &callback{call: from, app: e.app, run: func(text string) {
		if !e.hasEnded {
			e.succeeds(do(text), &from)
		}
	}}
	e.app.check(C.nativane_go_on_string_event(on, e.node, newHandle(c)), e.kind, method)
}
