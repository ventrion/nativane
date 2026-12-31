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

// Tone is how the number looks.
type Tone int32

const (
	TonePlain  Tone = C.NATIVANE_SAMPLE_TONE_PLAIN
	ToneStrong Tone = C.NATIVANE_SAMPLE_TONE_STRONG
)

// String is the name of the tone, and empty for a value that there is none of.
func (t Tone) String() string {
	switch t {
	case TonePlain:
		return "plain"
	case ToneStrong:
		return "strong"
	}
	return ""
}

// Stepper is a number that the user changes with two buttons.
type Stepper struct {
	nativane.Extension[Stepper]
	of *C.nativane_sample_stepper
}

// NewStepper makes a node of the kind Stepper.
func NewStepper(ui nativane.UI) Stepper {
	s := nativane.NewExtension(ui, library, func() (*C.nativane_sample_stepper,
		nativane.ExtensionInstance, bool,
	) {
		of := C.nativane_sample_stepper_new()
		if of == nil {
			return nil, nativane.ExtensionInstance{}, false
		}
		return of, nativane.ExtensionInstance{
			Widget: uintptr(C.nativane_sample_stepper_widget(of)),
			Free:   func() { C.nativane_sample_stepper_free(of) },
		}, true
	}, func(e nativane.Extension[Stepper], of *C.nativane_sample_stepper) Stepper {
		return Stepper{e, of}
	})
	nativane.ExtensionValueForAgent(s, "amount", func(text string) int32 {
		return int32(C.nativane_sample_stepper_enter(s.of, start(text), C.size_t(len(text))))
	})
	nativane.ExtensionEdits[float64](s, "amount", "OnChange", s.tellChange)
	nativane.ExtensionEdits[bool](s, "wraps", "OnWrapsChange", s.tellWrapsChange)
	nativane.ExtensionEdits[string](s, "unit", "OnUnitChange", s.tellUnitChange)
	nativane.ExtensionEdits[Tone](s, "tone", "OnToneChange", s.tellToneChange)
	nativane.ExtensionParts(s, func(function, data unsafe.Pointer) int32 {
		return int32(C.nativane_sample_stepper_parts(s.of,
			C.nativane_sample_part_fn(function), data))
	}, func(name string) int32 {
		return int32(C.nativane_sample_stepper_click_part(s.of, start(name), C.size_t(len(name))))
	})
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

func flag(is bool) C.int32_t {
	if is {
		return 1
	}
	return 0
}

func (s Stepper) setWraps(wraps bool) int32 {
	return int32(C.nativane_sample_stepper_set_wraps(s.of, flag(wraps)))
}

func (s Stepper) tellWrapsChange(function, data unsafe.Pointer) int32 {
	return int32(C.nativane_sample_stepper_on_wraps_change(s.of,
		C.nativane_sample_i32_fn(function), data))
}

func (s Stepper) setUnit(unit string) int32 {
	return int32(C.nativane_sample_stepper_set_unit(s.of, start(unit), C.size_t(len(unit))))
}

func (s Stepper) tellUnitChange(function, data unsafe.Pointer) int32 {
	return int32(C.nativane_sample_stepper_on_unit_change(s.of,
		C.nativane_sample_string_fn(function), data))
}

func (s Stepper) setTone(tone Tone) int32 {
	return int32(C.nativane_sample_stepper_set_tone(s.of, C.int32_t(tone)))
}

func (s Stepper) tellToneChange(function, data unsafe.Pointer) int32 {
	return int32(C.nativane_sample_stepper_on_tone_change(s.of,
		C.nativane_sample_i32_fn(function), data))
}

// Wraps is whether it goes on from the other end.
func (s Stepper) Wraps(wraps bool) Stepper {
	return nativane.ExtensionSet(s, "Wraps", "wraps", wraps, s.setWraps)
}

// BindWraps has it follow a signal.
func (s Stepper) BindWraps(wraps nativane.Signal[bool]) Stepper {
	return nativane.ExtensionBind(s, "BindWraps", "wraps", wraps, s.setWraps)
}

// OnWrapsChange sets what hears that the user has changed it.
func (s Stepper) OnWrapsChange(handler func(wraps bool)) Stepper {
	return nativane.ExtensionOn(s, "OnWrapsChange", handler, s.tellWrapsChange)
}

// Wrap does what the user does to choose it.
func (s Stepper) Wrap(wraps bool) Stepper {
	return nativane.ExtensionCall(s, "Wrap", func() int32 {
		return int32(C.nativane_sample_stepper_wrap(s.of, flag(wraps)))
	})
}

// Unit is what stands behind the number.
func (s Stepper) Unit(unit string) Stepper {
	return nativane.ExtensionSet(s, "Unit", "unit", unit, s.setUnit)
}

// BindUnit has it follow a signal.
func (s Stepper) BindUnit(unit nativane.Signal[string]) Stepper {
	return nativane.ExtensionBind(s, "BindUnit", "unit", unit, s.setUnit)
}

// OnUnitChange sets what hears that the user has changed it.
func (s Stepper) OnUnitChange(handler func(unit string)) Stepper {
	return nativane.ExtensionOn(s, "OnUnitChange", handler, s.tellUnitChange)
}

// Rename does what the user does to choose another unit.
func (s Stepper) Rename(unit string) Stepper {
	return nativane.ExtensionCall(s, "Rename", func() int32 {
		return int32(C.nativane_sample_stepper_rename(s.of, start(unit), C.size_t(len(unit))))
	})
}

// Tone is how the number looks.
func (s Stepper) Tone(tone Tone) Stepper {
	return nativane.ExtensionSet(s, "Tone", "tone", tone, s.setTone)
}

// BindTone has it follow a signal.
func (s Stepper) BindTone(tone nativane.Signal[Tone]) Stepper {
	return nativane.ExtensionBind(s, "BindTone", "tone", tone, s.setTone)
}

// OnToneChange sets what hears that the user has changed it.
func (s Stepper) OnToneChange(handler func(tone Tone)) Stepper {
	return nativane.ExtensionOn(s, "OnToneChange", handler, s.tellToneChange)
}

// Paint does what the user does to choose a tone.
func (s Stepper) Paint(tone Tone) Stepper {
	return nativane.ExtensionCall(s, "Paint", func() int32 {
		return int32(C.nativane_sample_stepper_paint(s.of, C.int32_t(tone)))
	})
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
