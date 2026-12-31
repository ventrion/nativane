//go:build appkit && darwin

// The program of AppKit around the page.
package main

/*
#cgo CFLAGS: -x objective-c -fobjc-arc
#cgo LDFLAGS: -framework AppKit
#import <AppKit/AppKit.h>
#include <stdlib.h>

// Knows the pages, and shows the one that is chosen beside them.
@interface Preferences : NSObject <NSApplicationDelegate>
@property(readonly) NSMutableArray<NSView *> *pages;
@property NSWindow *window;
@end

@implementation Preferences
- (instancetype)init
{
    if ((self = [super init]))
        _pages = [NSMutableArray array];
    return self;
}
- (void)choose:(NSButton *)sender
{
    [self.pages enumerateObjectsUsingBlock:^(NSView *page, NSUInteger number, BOOL *stop) {
        page.hidden = number != (NSUInteger)sender.tag;
    }];
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)application
{
    return YES;
}
@end

static Preferences *preferences;

// Gives a page the room beside the list. The window gets no smaller than the page needs.
static void arrange(NSView *content, NSView *side, NSView *view)
{
    view.translatesAutoresizingMaskIntoConstraints = NO;
    [NSLayoutConstraint activateConstraints:@[
        [view.leadingAnchor constraintEqualToAnchor:side.trailingAnchor],
        [view.trailingAnchor constraintEqualToAnchor:content.trailingAnchor],
        [view.topAnchor constraintEqualToAnchor:content.topAnchor],
        [view.bottomAnchor constraintEqualToAnchor:content.bottomAnchor],
    ]];
}

// The window with its list and its own page.
static void make_preferences(void)
{
    @autoreleasepool {
        [NSApplication sharedApplication];
        // The tests of the examples leave the screen to whoever works at the Mac.
        const BOOL in_background = getenv("NATIVANE_BACKGROUND") != NULL;
        NSApp.activationPolicy = in_background ? NSApplicationActivationPolicyAccessory
                                               : NSApplicationActivationPolicyRegular;
        preferences = [[Preferences alloc] init];
        NSApp.delegate = preferences;
        NSWindow *const window = [[NSWindow alloc]
            initWithContentRect:NSMakeRect(0, 0, 560, 320)
                      styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
                                | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                        backing:NSBackingStoreBuffered
                          defer:YES];
        window.releasedWhenClosed = NO;
        window.title = @"Preferences";
        preferences.window = window;
        NSView *const content = window.contentView;

        NSView *const side = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 160, 320)];
        side.autoresizingMask = NSViewHeightSizable;
        [content addSubview:side];
        NSTextField *const general = [NSTextField labelWithString:@"A page of AppKit"];
        // A label would rather have the window as low as itself.
        [general setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationVertical];
        [content addSubview:general];
        arrange(content, side, general);
        [preferences.pages addObject:general];
    }
}

// snippet: embedded-appkit-helper
// Puts the page to the right of the list, with the other pages.
static void add_page(void *page)
{
    @autoreleasepool {
        NSView *const view = (__bridge NSView *)page;
        NSView *const content = preferences.window.contentView;
        [content addSubview:view];
        arrange(content, content.subviews[0], view);
        [preferences.pages addObject:view];
    }
}
// end: embedded-appkit-helper

static void run_loop(void)
{
    @autoreleasepool {
        NSView *const side = preferences.window.contentView.subviews[0];
        NSArray<NSString *> *const names = @[ @"General", @"Appearance" ];
        NSButton *chosen;
        for (NSUInteger number = 0; number < names.count; number++) {
            NSButton *const button = [NSButton radioButtonWithTitle:names[number]
                                                             target:preferences
                                                             action:@selector(choose:)];
            button.tag = number;
            button.frame = NSMakeRect(16, 280 - 28 * (CGFloat)number, 130, 20);
            button.state = number;
            [side addSubview:button];
            chosen = button;
        }
        [preferences choose:chosen];

        [preferences.window center];
        if (getenv("NATIVANE_BACKGROUND") != NULL) {
            [preferences.window orderBack:nil];
        } else {
            [preferences.window makeKeyAndOrderFront:nil];
            [NSApp activateIgnoringOtherApps:YES];
        }
    }
    // Ends the process, and the page with it.
    [NSApp run];
}
*/
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
)

// snippet: embedded-appkit

// addAppearance adds the page that Nativane shows, to the right of the list.
func addAppearance() (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		C.add_page(appkit.Widget(appearance(ui)))
		return nil
	})
}

// end: embedded-appkit

func run() error {
	C.make_preferences()
	page, err := addAppearance()
	if err != nil {
		return err
	}
	defer page.Quit()
	C.run_loop()
	return nil
}
