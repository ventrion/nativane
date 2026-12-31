//go:build !gtk

package sample

import "unsafe"

// The stand-in has no widget.
var setContent unsafe.Pointer
