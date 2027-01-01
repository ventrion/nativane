/* A program with windows and a loop of its own that shows Windows of the library in
   them. It is built with ARC, so what the shared tests hold are plain pointers, which
   keep nothing. */

#import <AppKit/AppKit.h>

#include "nativane_appkit.h"

#include "../support.h"

#define WIDGET void *
#define AROUND void *

static WIDGET widget_of(nva_node window)
{
    @autoreleasepool {
        return (__bridge void *)nva_appkit_window_widget(window);
    }
}

static AROUND around_new(void)
{
    @autoreleasepool {
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 300, 200)
                                                       styleMask:NSWindowStyleMaskTitled
                                                         backing:NSBackingStoreBuffered
                                                           defer:NO];
        window.releasedWhenClosed = NO;
        [window orderBack:nil];
        return (void *)CFBridgingRetain(window);
    }
}

static NSView *content_of(AROUND around)
{
    return ((__bridge NSWindow *)around).contentView;
}

static void around_put(AROUND around, WIDGET widget)
{
    @autoreleasepool {
        NSView *view = (__bridge NSView *)widget;
        view.frame = content_of(around).bounds;
        [content_of(around) addSubview:view];
    }
}

static void around_end(AROUND around)
{
    @autoreleasepool {
        NSWindow *window = CFBridgingRelease(around);
        [window close];
    }
}

static void pass(void)
{
    @autoreleasepool {
        NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
                                            untilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]
                                               inMode:NSDefaultRunLoopMode
                                              dequeue:YES];
        if (event != nil)
            [NSApp sendEvent:event];
    }
}

#include "../embedded.h"

/* The caller owns no reference, and nobody has to give one back. */
static void the_view_is_held_as_any_other(void)
{
    struct page page;
    __weak NSView *view;
    AROUND around = page_shown(&page);
    @autoreleasepool {
        /* With a reference of the program it moves, also outside of any window. */
        NSView *held = nva_appkit_window_widget(page.window);
        view = held;
        CHECK(held.superview == content_of(around));
        CHECK(held.intrinsicContentSize.width > 0);
        [held removeFromSuperview];
        CHECK(nva_app_post(page.app, page_task, &page, NULL) == NVA_OK);
        LOOP_UNTIL(page.tasks == 1);
        CHECK(!page.closed);
        [content_of(around) addSubview:held];
    }
    page_click(&page);
    @autoreleasepool {
        /* The last one is that of the superview. */
        [content_of(around).subviews.firstObject removeFromSuperview];
    }
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
    CHECK(view == nil);
    around_end(around);

    /* Nobody has put it anywhere. */
    page_new(&page);
    @autoreleasepool {
        view = nva_appkit_window_widget(page.window);
    }
    CHECK(nva_app_start(page.app) == NVA_OK);
    CHECK(view != nil);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    LOOP_UNTIL(view == nil);
}

static struct page last;

static void look_at_the_last(void)
{
    if (last.closed != 1 || last.ended != 1) {
        fprintf(stderr, "terminate: closed %d, ended %d\n", last.closed, last.ended);
        _Exit(1);
    }
}

/* The end of NSApplication is that of the page. */
static void the_program_terminates(void)
{
    page_shown(&last);
    page_click(&last);
    CHECK(atexit(look_at_the_last) == 0);
    [NSApp terminate:nil];
}

int main(void)
{
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSApp.activationPolicy = NSApplicationActivationPolicyAccessory;
        [NSApp finishLaunching];
    }
    test_embedded();
    the_view_is_held_as_any_other();
    the_program_terminates();
    return 1;
}
