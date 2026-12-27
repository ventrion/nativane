//go:build !windows

package nativane_test

import (
	"os"
	"syscall"
)

// ofItsOwn starts a program that Ctrl-C reaches alone.
var ofItsOwn *syscall.SysProcAttr

func pressCtrlC() { _ = syscall.Kill(os.Getpid(), syscall.SIGINT) }
