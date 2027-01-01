package nativane

import (
	"fmt"
	"os"
	"reflect"
	"runtime"
	"strings"
	"sync"
)

// An Error is a wrong call, or a function of the application that has panicked.
//
// Error gives all of it in one line, apart from the stack:
//
//	/home/ada/notes/main.go:12: Row.Gap: property "gap" takes numbers >= 0, not -8
type Error struct {
	// Type is the type whose method was called, such as "Row", "UI" or "State",
	// or the package of a function, such as "nativane" for [Map]. It is empty if
	// the error belongs to no call, as one of the platform.
	Type string
	// Method is the name of the method or function. A panic in a handler has the
	// method that was given the handler, and a wrong value of a signal the one
	// that was given the signal.
	Method string
	// File and Line say where the application calls the method. Line is 0 if
	// that is not known.
	File string
	Line int
	// Message says what is wrong. For a panic it has the value and the place of
	// the panic.
	Message string
	// Stack is that of the goroutine at the time of a panic, as runtime/debug
	// formats it, and nil for every other error.
	Stack []byte

	cause error
}

// Error has the place, the method and the message.
func (e *Error) Error() string {
	var text strings.Builder
	if e.Line != 0 {
		fmt.Fprintf(&text, "%s:%d: ", e.File, e.Line)
	}
	if e.Type != "" {
		fmt.Fprintf(&text, "%s.%s: ", e.Type, e.Method)
	}
	text.WriteString(e.Message)
	return text.String()
}

// Unwrap returns the value of the panic if that is an error, and nil otherwise.
func (e *Error) Unwrap() error { return e.cause }

// A BuildError says why the interface of an application could not be built. With
// [errors.Is] and [errors.As] it is each of the errors that it has.
type BuildError struct {
	// Errors are the wrong calls that the function has made, in their order.
	Errors []*Error
	// Err is what the function has returned.
	Err error
}

// Error has a line for each error.
func (e *BuildError) Error() string {
	var text strings.Builder
	text.WriteString("nativane: the interface cannot be built:")
	for _, one := range e.Unwrap() {
		text.WriteString("\n  ")
		text.WriteString(one.Error())
	}
	return text.String()
}

// Unwrap returns all errors, that of the function as the last one.
func (e *BuildError) Unwrap() []error {
	all := make([]error, 0, len(e.Errors)+1)
	for _, one := range e.Errors {
		all = append(all, one)
	}
	if e.Err != nil {
		all = append(all, e.Err)
	}
	return all
}

// call is a call of the application, to name in its errors.
type call struct {
	of, method string
	at         place
}

// place is the top of the stack of a call. It is looked at only for an error.
type place [8]uintptr

// here is the place of the call that is under way.
func here() (at place) {
	runtime.Callers(2, at[:])
	return at
}

// ownFunctions is how the names of the functions of this package and those of
// its packages for a platform begin.
var ownFunctions = func() []string {
	path := reflect.TypeFor[App]().PkgPath()
	return []string{path + ".", path + "/gtk.", path + "/win32.", path + "/appkit."}
}()

func isOwn(function string) bool {
	for _, start := range ownFunctions {
		if strings.HasPrefix(function, start) {
			return true
		}
	}
	isOfBinding := false
	bindings.Range(func(start, _ any) bool {
		isOfBinding = strings.HasPrefix(function, start.(string))
		return !isOfBinding
	})
	return isOfBinding
}

// bindings has how the names of the functions of each binding of an extension begin,
// which [NewExtension] adds. Every goroutine may make an application.
var bindings sync.Map

// position is that of the first function that is not of the binding. There is
// none if the application has given a method as a handler or to a go statement.
func (at place) position() (file string, line int) {
	frames := runtime.CallersFrames(at[:])
	for {
		frame, more := frames.Next()
		isBelow := strings.HasPrefix(frame.Function, "runtime.") ||
			strings.HasPrefix(frame.Function, "_cgoexp_")
		if frame.Line == 0 || isBelow {
			return "", 0
		}
		if !isOwn(frame.Function) {
			return frame.File, frame.Line
		}
		if !more {
			return "", 0
		}
	}
}

func (c *call) error(message string) *Error {
	file, line := c.at.position()
	return &Error{Type: c.of, Method: c.method, File: file, Line: line, Message: message}
}

// panicked describes a panic with this value. It is called while the function
// that has recovered it runs, when the stack is still there.
func (c *call) panicked(value any, stack []byte) *Error {
	message := "panic: " + fmt.Sprint(value)
	if where := placeOfPanic(); where != "" {
		message += " (at " + where + ")"
	}
	err := c.error(message)
	err.Stack = stack
	err.cause, _ = value.(error)
	return err
}

// placeOfPanic is the first function below that of the runtime which panics. A
// nil pointer, for example, has further functions of the runtime in between.
func placeOfPanic() string {
	pcs := make([]uintptr, 32)
	frames := runtime.CallersFrames(pcs[:runtime.Callers(2, pcs)])
	isBelow := false
	for {
		frame, more := frames.Next()
		isOfRuntime := strings.HasPrefix(frame.Function, "runtime.")
		if isBelow && !isOfRuntime {
			return fmt.Sprintf("%s:%d", frame.File, frame.Line)
		}
		isBelow = isBelow || frame.Function == "runtime.gopanic"
		if !more {
			return ""
		}
	}
}

func printError(err error) {
	fmt.Fprintf(os.Stderr, "nativane: %v\n", err)
}
