//go:build windows

package main

// Go compiles stars_win32.c itself, as it is in the same directory.

// #cgo LDFLAGS: -lcomctl32 -lgdi32 -lgdiplus -lole32 -loleacc -luuid -luxtheme
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/win32"
)

func content(host nativane.NativeHost, stars Stars) { win32.Content(host, uintptr(stars.widget)) }
