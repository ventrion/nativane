//go:build appkit && darwin

// Package embedtest is a program with windows and a loop of its own for the tests of
// embedded Windows, with what each platform has for that.
package embedtest

/*
#cgo CFLAGS: -x objective-c -fobjc-arc
#cgo LDFLAGS: -framework AppKit
#import <AppKit/AppKit.h>

static void begin(void)
{
    @autoreleasepool {
        NSApplication.sharedApplication.activationPolicy = NSApplicationActivationPolicyAccessory;
        [NSApp finishLaunching];
    }
}

static void pass(void)
{
    @autoreleasepool {
        NSEvent *const event = [NSApp nextEventMatchingMask:NSEventMaskAny
                                                  untilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]
                                                     inMode:NSDefaultRunLoopMode
                                                    dequeue:YES];
        if (event != nil)
            [NSApp sendEvent:event];
    }
}

static void *around_new(void)
{
    @autoreleasepool {
        NSWindow *const window =
            [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 300, 200)
                                        styleMask:NSWindowStyleMaskTitled
                                          backing:NSBackingStoreBuffered
                                            defer:NO];
        window.releasedWhenClosed = NO;
        [window orderBack:nil];
        return (void *)CFBridgingRetain(window);
    }
}

static void around_put(void *around, void *view)
{
    @autoreleasepool {
        NSView *const content = ((__bridge NSWindow *)around).contentView;
        NSView *const widget = (__bridge NSView *)view;
        widget.frame = content.bounds;
        [content addSubview:widget];
    }
}

static void around_end(void *around)
{
    @autoreleasepool {
        NSWindow *const window = CFBridgingRelease(around);
        [window close];
    }
}
*/
import "C"

import (
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
)

// Available says whether the program is there: the tests are for a backend.
const Available = true

// Begin comes before the first window.
func Begin() { C.begin() }

// Pass is one round of the loop.
func Pass() { C.pass() }

// An Around is a window of the program.
type Around struct{ window unsafe.Pointer }

// New shows one.
func New() Around { return Around{C.around_new()} }

// Put puts the widget of a Window into it.
func (a Around) Put(widget uintptr) {
	C.around_put(a.window, *(*unsafe.Pointer)(unsafe.Pointer(&widget)))
}

// End destroys it.
func (a Around) End() { C.around_end(a.window) }

// Widget is that of a Window, as a number, 0 if there is none.
func Widget(window nativane.Window) uintptr { return uintptr(appkit.Widget(window)) }
