//go:build windows && win32

// The program of Win32 around the page.
package main

import (
	"syscall"
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/win32"
)

const (
	wsChild, wsVisible, wsTabStop = 0x40000000, 0x10000000, 0x00010000
	wsBorder, wsOverlappedWindow  = 0x00800000, 0x00CF0000
	wsClipChildren                = 0x02000000
	lbsNotify, lbsNoIntegralSize  = 0x0001, 0x0100
	lbnSelChange                  = 1
	wmDestroy, wmSize, wmSetFont  = 0x0002, 0x0005, 0x0030
	wmNotify, wmCommand           = 0x004E, 0x0111
	lbAddString, lbSetCurSel      = 0x0180, 0x0186
	lbGetCurSel                   = 0x0188
)

var (
	user32           = syscall.NewLazyDLL("user32.dll")
	gdi32            = syscall.NewLazyDLL("gdi32.dll")
	defWindowProc    = user32.NewProc("DefWindowProcW")
	registerClass    = user32.NewProc("RegisterClassW")
	createWindow     = user32.NewProc("CreateWindowExW")
	loadCursor       = user32.NewProc("LoadCursorW")
	sendMessage      = user32.NewProc("SendMessageW")
	setParent        = user32.NewProc("SetParent")
	moveWindow       = user32.NewProc("MoveWindow")
	showWindow       = user32.NewProc("ShowWindow")
	getClientRect    = user32.NewProc("GetClientRect")
	getDpiForWindow  = user32.NewProc("GetDpiForWindow")
	setAwareness     = user32.NewProc("SetProcessDpiAwarenessContext")
	postQuitMessage  = user32.NewProc("PostQuitMessage")
	getMessage       = user32.NewProc("GetMessageW")
	isDialogMessage  = user32.NewProc("IsDialogMessageW")
	translateMessage = user32.NewProc("TranslateMessage")
	dispatchMessage  = user32.NewProc("DispatchMessageW")
	setWindowPos     = user32.NewProc("SetWindowPos")
	parametersForDpi = user32.NewProc("SystemParametersInfoForDpi")
	createFont       = gdi32.NewProc("CreateFontIndirectW")
)

type class struct {
	style                              uint32
	procedure                          uintptr
	classExtra, windowExtra            int32
	instance, icon, cursor, background uintptr
	menu, name                         *uint16
}

type message struct {
	window         uintptr
	message        uint32
	wparam, lparam uintptr
	time           uint32
	x, y           int32
	private        uint32
}

// header is NMHDR, with which a WM_NOTIFY begins.
type header struct {
	window, id uintptr
	code       uint32
}

// metrics is NONCLIENTMETRICSW, of which only the font of messages is used.
// winuser.h: 504 bytes, with lfMessageFont, a LOGFONTW of 92, at byte 408.
type metrics struct {
	size        uint32
	before      [404]byte
	messageFont [92]byte
	after       [4]byte
}

// preferences is the window with its list and its own page. page is that of Nativane.
type preferences struct {
	window, list, general, page uintptr
	font                        uintptr
}

func text(value string) *uint16 {
	wide, _ := syscall.UTF16PtrFromString(value) // None of them holds a zero.
	return wide
}

func (p *preferences) child(of, name string, style uintptr) uintptr {
	made, _, _ := createWindow.Call(0, uintptr(unsafe.Pointer(text(of))),
		uintptr(unsafe.Pointer(text(name))), wsChild|style, 0, 0, 0, 0, p.window, 0, 0, 0)
	sendMessage.Call(made, wmSetFont, p.font, 0)
	return made
}

func newPreferences() *preferences {
	p := &preferences{}
	cursor, _, _ := loadCursor.Call(0, 32512) // IDC_ARROW
	kind := class{
		procedure:  syscall.NewCallback(p.procedure),
		cursor:     cursor,
		background: 6, // COLOR_WINDOW + 1
		name:       text("Preferences"),
	}
	registerClass.Call(uintptr(unsafe.Pointer(&kind)))
	everywhere := uintptr(0x80000000) // CW_USEDEFAULT
	p.window, _, _ = createWindow.Call(0, uintptr(unsafe.Pointer(kind.name)),
		uintptr(unsafe.Pointer(kind.name)), wsOverlappedWindow|wsClipChildren,
		everywhere, everywhere, 560, 320, 0, 0, 0, 0)
	// Sizes are in pixels of the screen, whose scale the window knows once it is there.
	// The flags are SWP_NOMOVE, SWP_NOZORDER and SWP_NOACTIVATE.
	dpi, _, _ := getDpiForWindow.Call(p.window)
	setWindowPos.Call(p.window, 0, 0, 0, 560*dpi/96, 320*dpi/96, 0x0002|0x0004|0x0010)
	look := metrics{}
	look.size = uint32(unsafe.Sizeof(look))
	// SPI_GETNONCLIENTMETRICS
	parametersForDpi.Call(0x0029, uintptr(look.size), uintptr(unsafe.Pointer(&look)), 0, dpi)
	// The controls have it until the process ends.
	p.font, _, _ = createFont.Call(uintptr(unsafe.Pointer(&look.messageFont)))
	p.list = p.child("ListBox", "",
		wsVisible|wsTabStop|wsBorder|lbsNotify|lbsNoIntegralSize)
	for _, name := range []string{"General", "Appearance"} {
		sendMessage.Call(p.list, lbAddString, 0, uintptr(unsafe.Pointer(text(name))))
	}
	p.general = p.child("Static", "A page of Win32", 0)
	return p
}

// snippet: embedded-win32

// addAppearance adds the page that Nativane shows.
func (p *preferences) addAppearance() (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		p.page = win32.Widget(appearance(ui))
		setParent.Call(p.page, p.window)
		return nil
	})
}

// arrange gives the list its place, and the pages theirs: in WM_SIZE, and in a WM_NOTIFY
// with win32.SizeChanged, when the page needs another size than before.
func (p *preferences) arrange() {
	var area struct{ left, top, right, bottom int32 }
	getClientRect.Call(p.window, uintptr(unsafe.Pointer(&area)))
	dpi, _, _ := getDpiForWindow.Call(p.window)
	side := 160 * int32(dpi) / 96
	moveWindow.Call(p.list, 0, 0, uintptr(side), uintptr(area.bottom), 1)
	// What does not fit is cut off, so the page is never lower than it has to be.
	width := area.right - side
	height := max(area.bottom, int32(win32.SizesOf(p.page, int(width)).LeastHeight))
	for _, one := range []uintptr{p.general, p.page} {
		moveWindow.Call(one, uintptr(side), 0, uintptr(width), uintptr(height), 1)
	}
}

// end: embedded-win32

// choose shows a page and chooses it in the list.
func (p *preferences) choose(chosen uintptr) {
	sendMessage.Call(p.list, lbSetCurSel, chosen, 0)
	show := [2]uintptr{0, 0}
	show[chosen&1] = 5
	showWindow.Call(p.general, show[0])
	showWindow.Call(p.page, show[1])
}

func (p *preferences) procedure(window, message, wparam, lparam uintptr) uintptr {
	switch {
	case message == wmSize && p.general != 0:
		p.arrange()
		return 0
	case message == wmNotify && p.general != 0:
		// lparam is an address of the system, not of Go.
		notice := *(**header)(unsafe.Pointer(&lparam))
		if notice.code == win32.SizeChanged {
			p.arrange()
		}
		return 0
	case message == wmCommand && lparam == p.list:
		if wparam>>16 == lbnSelChange {
			chosen, _, _ := sendMessage.Call(p.list, lbGetCurSel, 0, 0)
			p.choose(chosen)
		}
		return 0
	case message == wmDestroy:
		postQuitMessage.Call(0)
		return 0
	}
	result, _, _ := defWindowProc.Call(window, message, wparam, lparam)
	return result
}

func run() error {
	// Most programs say this in their manifest. PER_MONITOR_AWARE_V2.
	setAwareness.Call(^uintptr(3))
	p := newPreferences()
	// The page ends with the window.
	page, err := p.addAppearance()
	if err != nil {
		return err
	}
	defer page.Quit()
	p.arrange()
	p.choose(1)
	showWindow.Call(p.window, 1)
	var next message
	for {
		got, _, _ := getMessage.Call(uintptr(unsafe.Pointer(&next)), 0, 0, 0)
		if int32(got) <= 0 {
			return nil
		}
		// Tab goes into the page and out of it, as among the controls of the window.
		dialog, _, _ := isDialogMessage.Call(p.window, uintptr(unsafe.Pointer(&next)))
		if dialog == 0 {
			translateMessage.Call(uintptr(unsafe.Pointer(&next)))
			dispatchMessage.Call(uintptr(unsafe.Pointer(&next)))
		}
	}
}
