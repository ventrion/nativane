//go:build windows

package main

// Go compiles solid_win32.c itself, as it is in the same directory.

// #cgo LDFLAGS: -ld3d11 -ld3dcompiler_47 -ldxgi -ldxguid -lgdi32 -luuid
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/win32"
)

func content(host nativane.NativeHost, solid Solid) { win32.Content(host, uintptr(solid.widget)) }
