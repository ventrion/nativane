//go:build linux

package main

// Go compiles stars_gtk.c itself, as it is in the same directory.

// #cgo pkg-config: gtk4
// #cgo LDFLAGS: -lm
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/gtk"
)

func content(host nativane.NativeHost, stars Stars) { gtk.Content(host, stars.widget) }
