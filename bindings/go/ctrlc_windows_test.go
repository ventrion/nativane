package nativane_test

import "syscall"

// ofItsOwn starts a program that Ctrl-C reaches alone: with a console of its own,
// which is not shown (CREATE_NO_WINDOW), as the key goes to all programs of one.
var ofItsOwn = &syscall.SysProcAttr{CreationFlags: 0x08000000}

func pressCtrlC() {
	kernel32 := syscall.NewLazyDLL("kernel32.dll")
	// A program that was started without Ctrl-C needs it back.
	_, _, _ = kernel32.NewProc("SetConsoleCtrlHandler").Call(0, 0)
	_, _, _ = kernel32.NewProc("GenerateConsoleCtrlEvent").Call(syscall.CTRL_C_EVENT, 0)
}
