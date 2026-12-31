//go:build windows && win32

// Package embedtest is a program with windows and a loop of its own for the tests of
// embedded Windows, with what each platform has for that.
package embedtest

import (
	"sync"
	"syscall"
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/win32"
)

// Available says whether the program is there: the tests are for a backend.
const Available = true

var (
	user32          = syscall.NewLazyDLL("user32.dll")
	createWindow    = user32.NewProc("CreateWindowExW")
	showWindow      = user32.NewProc("ShowWindow")
	setParent       = user32.NewProc("SetParent")
	moveWindow      = user32.NewProc("MoveWindow")
	destroyWindow   = user32.NewProc("DestroyWindow")
	waitForMessages = user32.NewProc("MsgWaitForMultipleObjects")
	peekMessage     = user32.NewProc("PeekMessageW")
	translate       = user32.NewProc("TranslateMessage")
	dispatch        = user32.NewProc("DispatchMessageW")
)

type message struct {
	window         uintptr
	message        uint32
	wparam, lparam uintptr
	time           uint32
	x, y           int32
	private        uint32
}

var (
	registerClass = user32.NewProc("RegisterClassW")
	defWindowProc = user32.NewProc("DefWindowProcW")
	// SizeChanges are the widgets that have said that they need another size.
	SizeChanges []uintptr
)

type class struct {
	style                              uint32
	procedure                          uintptr
	classExtra, windowExtra            int32
	instance, icon, cursor, background uintptr
	menu, name                         *uint16
}

// header is NMHDR, with which a WM_NOTIFY begins.
type header struct {
	window, id uintptr
	code       uint32
}

var className, _ = syscall.UTF16PtrFromString("Around")

func procedure(window, number, wparam, lparam uintptr) uintptr {
	if number == 0x004E { // WM_NOTIFY
		// lparam is an address of the system, not of Go.
		notice := *(**header)(unsafe.Pointer(&lparam))
		if notice.code == win32.SizeChanged {
			SizeChanges = append(SizeChanges, notice.window)
		}
	}
	result, _, _ := defWindowProc.Call(window, number, wparam, lparam)
	return result
}

var register = sync.OnceFunc(func() {
	kind := class{procedure: syscall.NewCallback(procedure), name: className}
	registerClass.Call(uintptr(unsafe.Pointer(&kind)))
})

// Begin comes before the first window.
func Begin() { register() }

// Pass is one round of the loop.
func Pass() {
	waitForMessages.Call(0, 0, 0, 10, 0x04FF) // QS_ALLINPUT
	var next message
	for {
		found, _, _ := peekMessage.Call(uintptr(unsafe.Pointer(&next)), 0, 0, 0, 1)
		if found == 0 {
			return
		}
		translate.Call(uintptr(unsafe.Pointer(&next)))
		dispatch.Call(uintptr(unsafe.Pointer(&next)))
	}
}

// An Around is a window of the program.
type Around struct{ window uintptr }

// New shows one.
func New() Around {
	// WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
	window, _, _ := createWindow.Call(0, uintptr(unsafe.Pointer(className)),
		uintptr(unsafe.Pointer(className)), 0x02CF0000, 20, 20, 400, 300, 0, 0, 0, 0)
	showWindow.Call(window, 4)
	return Around{window}
}

// Put puts the widget of a Window into it.
func (a Around) Put(widget uintptr) {
	setParent.Call(widget, a.window)
	moveWindow.Call(widget, 0, 0, 300, 200, 1)
	showWindow.Call(widget, 5)
}

// End destroys it.
func (a Around) End() { destroyWindow.Call(a.window) }

// Widget is that of a Window, as a number, 0 if there is none.
func Widget(window nativane.Window) uintptr { return win32.Widget(window) }
