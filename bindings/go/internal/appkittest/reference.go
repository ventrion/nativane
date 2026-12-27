// The platform widget of the skill for coding agents (skills/nativane) on macOS, as
// `cargo xtask gen` copies it into its reference. It is here because a file with tests
// cannot use cgo.

//go:build darwin

package appkittest

// snippet: appkit

/*
#cgo CFLAGS: -x objective-c
#cgo LDFLAGS: -framework AppKit
#import <AppKit/AppKit.h>

static void *new_calendar(void)
{
    NSDatePicker *calendar = [[NSDatePicker alloc] init];
    calendar.datePickerStyle = NSDatePickerStyleClockAndCalendar;
    calendar.datePickerElements = NSDatePickerElementFlagYearMonthDay;
    return calendar;
}

static void release_view(void *view)
{
    [(NSView *)view release];
}
*/
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
)

// Calendar shows a view that Objective-C has made.
func Calendar(ui nativane.UI) nativane.NativeHost {
	calendar := C.new_calendar()
	// Once the host has it, that is the only owner.
	defer C.release_view(calendar)
	return appkit.Content(ui.NativeHost().AccessibleLabel("Calendar"), calendar)
}

// end: appkit
