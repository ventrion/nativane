//go:build windows

package win32_test

import (
	"runtime"
	"strings"
	"syscall"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/win32"
)

var user32 = syscall.NewLazyDLL("user32.dll")

func call(name string, arguments ...uintptr) bool {
	result, _, _ := user32.NewProc(name).Call(arguments...)
	return result != 0
}

// Whose a window is, and the errors.
func TestContent(t *testing.T) {
	// Windows destroys a window only for the thread that has made it, and `Run` gives this one back.
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	check := func(isTrue bool, what string) {
		t.Helper()
		if !isTrue {
			t.Error("not true: ", what)
		}
	}
	isShown := func(window uintptr) bool { return call("IsWindowVisible", window) }
	const tabStop = 0x00010000
	var first, second uintptr
	var told []string
	app := nativane.NewApp("org.example.Test")
	app.OnError(func(err *nativane.Error) { told = append(told, err.Error()) })
	err := app.Run(func(ui nativane.UI) error {
		first = win32.Control(ui, "Static", "First", 0, 80, 20)
		second = win32.Control(ui, "SysMonthCal32", "", tabStop, 230, 165)
		host := win32.Content(ui.NativeHost().Grow(1), first)
		other := ui.NativeHost()
		ui.Window().Child(ui.Column().Children(host, other))
		// In a turn after the one that shows the window.
		ui.Post(func() {
			ui.Post(func() {
				check(isShown(first), "the host shows the first one")
				win32.Content(host, syscall.Handle(second))
				check(!isShown(first) && isShown(second), "the second one is in its place")
				win32.RemoveContent(host)
				check(!isShown(second), "it is in no window")
				win32.Content(other, second)
				other.Destroy()
				win32.Content(other, second)
				win32.Content(host, uintptr(0))
				win32.RemoveContent(nativane.NativeHost{})
				check(win32.Control(ui, "NoSuchClass", "", 0, 80, 20) == 0, "there is no such class")
				ui.Quit()
			})
		})
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	check(call("DestroyWindow", first) && call("DestroyWindow", second), "they belong to the test")
	if len(told) != 4 {
		t.Fatalf("not four errors: %q", told)
	}
	for i, start := range []string{"win32.Content: the node was destroyed", "win32.Content: the window is NULL",
		"NativeHost.RemoveContent: there is no node", "win32.Control: "} {
		check(strings.Contains(told[i], "win32_test.go:") && strings.Contains(told[i], ": "+start), told[i])
	}
	check(strings.Contains(told[3], "NoSuchClass"), told[3])
}
