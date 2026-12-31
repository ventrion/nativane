// Package sample is the binding for Go of the extension nativane-sample, as the generator
// will write it.
package sample

/*
#cgo CFLAGS: -I${SRCDIR}/../../../extension-test -DNATIVANE_SAMPLE_API=
#cgo LDFLAGS: -lnativane_sample
#include <stdlib.h>
#include "nativane_sample.h"
*/
import "C"

import (
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
)

var library = &nativane.ExtensionLibrary{
	Version:    func() uint32 { return uint32(C.nativane_sample_version()) },
	Needs:      C.NATIVANE_SAMPLE_VERSION,
	LastError:  func() string { return C.GoString(C.nativane_sample_last_error()) },
	SetContent: setContent,
}

// Stepper is a number that the user changes with two buttons.
type Stepper struct {
	nativane.Extension[Stepper]
	of *C.nativane_sample_stepper
}

// NewStepper makes a node of the kind Stepper.
func NewStepper(ui nativane.UI) Stepper {
	var of *C.nativane_sample_stepper
	s := nativane.NewExtension(ui, library, func() (nativane.ExtensionInstance, bool) {
		of = C.nativane_sample_stepper_new()
		if of == nil {
			return nativane.ExtensionInstance{}, false
		}
		return nativane.ExtensionInstance{
			Widget: uintptr(C.nativane_sample_stepper_widget(of)),
			Free:   func() { C.nativane_sample_stepper_free(of) },
		}, true
	}, func(e nativane.Extension[Stepper]) Stepper { return Stepper{e, nil} })
	s.of = of
	if of != nil {
		nativane.ExtensionValueForAgent(s, "amount", func(text string) int32 {
			return int32(C.nativane_sample_stepper_enter(of, start(text), C.size_t(len(text))))
		})
		nativane.ExtensionEdits[float64](s, "amount", "OnChange", s.tellChange)
		nativane.ExtensionParts(s, func(function, data unsafe.Pointer) int32 {
			return int32(C.nativane_sample_stepper_parts(of,
				C.nativane_sample_part_fn(function), data))
		}, func(name string) int32 {
			return int32(C.nativane_sample_stepper_click_part(of, start(name), C.size_t(len(name))))
		})
	}
	return s
}

// start is that of a text for the library, which copies it.
func start(text string) *C.char {
	return (*C.char)(unsafe.Pointer(unsafe.StringData(text)))
}

func (s Stepper) setAmount(amount float64) int32 {
	return int32(C.nativane_sample_stepper_set_amount(s.of, C.double(amount)))
}

func (s Stepper) tellChange(function, data unsafe.Pointer) int32 {
	return int32(C.nativane_sample_stepper_on_change(s.of,
		C.nativane_sample_f64_fn(function), data))
}

// Amount is the number.
func (s Stepper) Amount(amount float64) Stepper {
	return nativane.ExtensionSet(s, "Amount", "amount", amount, s.setAmount)
}

// BindAmount has the number follow a signal.
func (s Stepper) BindAmount(amount nativane.Signal[float64]) Stepper {
	return nativane.ExtensionBind(s, "BindAmount", "amount", amount, s.setAmount)
}

// OnChange sets what hears that the user has changed the number.
func (s Stepper) OnChange(handler func(amount float64)) Stepper {
	return nativane.ExtensionOn(s, "OnChange", handler, s.tellChange)
}

// Reset goes back to the number that it began with.
func (s Stepper) Reset() Stepper {
	return nativane.ExtensionCall(s, "Reset", func() int32 {
		return int32(C.nativane_sample_stepper_reset(s.of))
	})
}
