//go:build darwin

package main

// Go compiles solid_appkit.m itself, as it is in the same directory.

// #cgo CFLAGS: -fobjc-arc
// #cgo LDFLAGS: -framework AppKit -framework Metal -framework MetalKit
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
)

func content(host nativane.NativeHost, solid Solid) { appkit.Content(host, solid.widget) }
