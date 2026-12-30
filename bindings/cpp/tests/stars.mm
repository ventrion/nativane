// The stars of the guide "A control of your own" in Objective-C, which C++ and Go share:
// what VoiceOver gets of them, and what they do with the mouse and the keys. A process
// cannot try that with another one on macOS.

#import <AppKit/AppKit.h>

#include <cstdio>
#include <cstdlib>

#include "stars.h"

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

namespace {

// What the application has been told. -1: the control is gone.
int told = 3;

void press(NSView* view, unsigned short code, NSString* text)
{
    [view keyDown:[NSEvent keyEventWithType:NSEventTypeKeyDown
                                      location:NSZeroPoint
                                 modifierFlags:0
                                     timestamp:0
                                  windowNumber:view.window.windowNumber
                                       context:nil
                                    characters:text
                   charactersIgnoringModifiers:text
                                     isARepeat:NO
                                       keyCode:code]];
}

void click(NSView* view, double x)
{
    [view mouseDown:[NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
                                       location:[view convertPoint:NSMakePoint(x, 12) toView:nil]
                                  modifierFlags:0
                                      timestamp:0
                                   windowNumber:view.window.windowNumber
                                        context:nil
                                    eventNumber:0
                                     clickCount:1
                                       pressure:1]];
}

void check(NSWindow* window)
{
    void* stars = stars_new(
        "Rating", [](void* data, int value) { *static_cast<int*>(data) = value; }, &told,
        [](void* data) { *static_cast<int*>(data) = -1; });
    NSView* view = (__bridge NSView*)stars;
    [window.contentView addSubview:view];
    CHECK(NSEqualSizes(view.intrinsicContentSize, NSMakeSize(136, 24)));
    view.frame = NSMakeRect(0, 0, 136, 24);
    stars_show(stars, 3);
    CHECK(told == 3 && [view.accessibilityValue isEqual:@3]);

    CHECK(view.accessibilityElement && view.accessibilityEnabled);
    CHECK([view.accessibilityLabel isEqual:@"Rating"]);
    CHECK([view.accessibilityRole isEqual:NSAccessibilitySliderRole]);
    CHECK([view.accessibilityValueDescription isEqual:@"3 of 5"]);
    CHECK([view accessibilityPerformIncrement] && told == 4);
    CHECK([view accessibilityPerformDecrement] && told == 3);
    CHECK([view.accessibilityValue isEqual:@3]);

    click(view, 100);
    CHECK(told == 4 && window.firstResponder == view);
    const struct {
        unsigned short code;
        NSString* text;
        int value;
    } keys[] = {{124, @"", 5}, {126, @"", 5}, {123, @"", 4}, {125, @"", 3}, {115, @"", 0},
        {119, @"", 5}, {18, @"1", 1}, {22, @"6", 1}};
    for (const auto& key : keys) {
        press(view, key.code, key.text);
        CHECK(told == key.value);
    }

    stars_enable(stars, 0);
    CHECK(!view.accessibilityEnabled && !view.acceptsFirstResponder);
    click(view, 100);
    CHECK(told == 1);
    [view removeFromSuperview];
}

} // namespace

int main()
{
    @autoreleasepool {
        [NSApplication sharedApplication];
        // Never shown.
        NSWindow* window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 200, 100)
                                                       styleMask:NSWindowStyleMaskTitled
                                                         backing:NSBackingStoreBuffered
                                                           defer:YES];
        window.releasedWhenClosed = NO;
        @autoreleasepool {
            check(window);
        }
        // The window was the last owner.
        CHECK(told == -1);
    }
    return 0;
}
