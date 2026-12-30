//go:build darwin

package main

// Go compiles stars_appkit.m itself, as it is in the same directory.

// #cgo CFLAGS: -fobjc-arc
// #cgo LDFLAGS: -framework AppKit
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
)

func content(host nativane.NativeHost, stars Stars) { appkit.Content(host, stars.widget) }
