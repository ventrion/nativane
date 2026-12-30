//go:build darwin

// The rating on macOS: a view of AppKit, with ARC.

#import <AppKit/AppKit.h>

#include "stars.h"

static void draw(double filled, BOOL is_enabled);

// snippet: widget
@interface OwnStars : NSView
@property(nonatomic) int value;
// How many stars are filled just now, while that changes.
@property(nonatomic) double filled;
@property(nonatomic) NSTimeInterval lastPicture;
@property(nonatomic) BOOL isEnabled;
@property(nonatomic) void (*onChange)(void *data, int value);
@property(nonatomic) void *data;
@property(nonatomic) void (*freeData)(void *data);
@end

@implementation OwnStars

- (void)dealloc
{
    self.freeData(self.data);
}

// It counts from the top.
- (BOOL)isFlipped
{
    return YES;
}

- (NSSize)intrinsicContentSize
{
    return NSMakeSize(5 * 28 - 4, 24);
}

- (void)drawRect:(NSRect)area
{
    (void)area;
    draw(self.filled, self.isEnabled);
}
// end: widget

// snippet: value
- (void)show:(int)value
{
    self.value = value;
    self.accessibilityValue = @(value);
    self.accessibilityValueDescription = [NSString stringWithFormat:@"%d of 5", value];
    NSAccessibilityPostNotification(self, NSAccessibilityValueChangedNotification);
    [self fill];
}

// The user wants this value.
- (void)choose:(int)wanted
{
    wanted = MAX(0, MIN(wanted, 5));
    if (!self.isEnabled || wanted == self.value)
        return;
    [self show:wanted];
    self.onChange(self.data, wanted);
}

// AppKit knows no disabled views, so the view has to be told.
- (void)enable:(BOOL)on
{
    self.isEnabled = on;
    self.accessibilityEnabled = on;
    self.needsDisplay = YES;
}
// end: value

// snippet: input
- (BOOL)acceptsFirstResponder
{
    return self.isEnabled;
}

- (void)mouseDown:(NSEvent *)event
{
    [self.window makeFirstResponder:self];
    NSPoint place = [self convertPoint:event.locationInWindow fromView:nil];
    [self choose:(int)(place.x / 28) + 1];
}

- (void)keyDown:(NSEvent *)event
{
    NSString *text = event.characters;
    unichar digit = text.length == 1 ? [text characterAtIndex:0] : 0;
    switch (event.keyCode) {
    case 123: // Left
    case 125: // Down
        return [self choose:self.value - 1];
    case 124: // Right
    case 126: // Up
        return [self choose:self.value + 1];
    case 115: // Home
        return [self choose:0];
    case 119: // End
        return [self choose:5];
    }
    if (digit >= '0' && digit <= '5')
        return [self choose:digit - '0'];
    // Tab and the shortcuts are for others.
    [super keyDown:event];
}
// end: input

// snippet: names
// For VoiceOver. The value follows in `show`.
- (void)setName:(const char *)name
{
    self.accessibilityElement = YES;
    self.accessibilityRole = NSAccessibilitySliderRole;
    self.accessibilityLabel = @(name);
    // A view that is no control of AppKit is disabled for VoiceOver until it says otherwise.
    self.accessibilityEnabled = YES;
}

- (BOOL)accessibilityPerformIncrement
{
    [self choose:self.value + 1];
    return YES;
}

- (BOOL)accessibilityPerformDecrement
{
    [self choose:self.value - 1];
    return YES;
}
// end: names

// snippet: colors
// AppKit draws the ring around this, while the view has the focus.
- (void)drawFocusRingMask
{
    [[NSBezierPath bezierPathWithRoundedRect:self.focusRingMaskBounds xRadius:4 yRadius:4] fill];
}

- (NSRect)focusRingMaskBounds
{
    return NSInsetRect(self.bounds, -3, -3);
}
// end: colors

// snippet: animation
- (void)fill
{
    // Not before it is seen, and not if the user wants less motion.
    if (NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion || !self.window.isVisible) {
        self.filled = self.value;
        self.needsDisplay = YES;
    } else if (self.lastPicture == 0) {
        [self fillMore];
    }
}

// Fills the stars one after the other, each in 40 ms. Each picture asks for the next one, and
// nothing runs once `value` is reached.
- (void)fillMore
{
    NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
    double step = self.lastPicture == 0 ? 0 : (now - self.lastPicture) / 0.04;
    double rest = self.value - self.filled;
    // Exactly the value at the end, which a sum would miss by a hair.
    self.filled = self.value - (rest - MAX(-step, MIN(rest, step)));
    self.needsDisplay = YES;
    self.lastPicture = fabs(rest) > step ? now : 0;
    if (self.lastPicture != 0)
        [self performSelector:@selector(fillMore) withObject:nil afterDelay:1.0 / 60];
}
// end: animation

@end

// snippet: colors
// These are as the window is, light or dark, and AppKit draws again when that changes.
static NSColor *color(BOOL is_enabled)
{
    // Not that of a disabled text: one sees through it, and where a line lies over what it goes
    // around, it would be darker.
    return is_enabled ? NSColor.controlAccentColor : NSColor.systemGrayColor;
}
// end: colors

// snippet: drawing
// Draws five stars of 24 by 24, 28 from one to the next, in points: AppKit brings them to the
// scale of the screen.
static void draw(double filled, BOOL is_enabled)
{
    NSColor *line = color(is_enabled);
    for (int star = 0; star < 5; star++) {
        NSBezierPath *path = [NSBezierPath bezierPath];
        path.lineWidth = 1.5;
        path.lineJoinStyle = NSLineJoinStyleRound;
        for (int corner = 0; corner < 10; corner++) {
            // The first one is at the top, and each second one further inside.
            double angle = (corner * 36 - 90) * M_PI / 180, radius = corner % 2 ? 4.8 : 10.5;
            NSPoint place = NSMakePoint(28 * star + 12 + radius * cos(angle), 12.6 + radius * sin(angle));
            if (corner == 0)
                [path moveToPoint:place];
            else
                [path lineToPoint:place];
        }
        [path closePath];
        // One that is just being filled is seen through.
        [[line colorWithAlphaComponent:MAX(0, MIN(filled - star, 1))] set];
        [path fill];
        [line set];
        [path stroke];
    }
}
// end: drawing

// snippet: widget
void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data))
{
    OwnStars *view = [[OwnStars alloc] initWithFrame:NSZeroRect];
    view.onChange = on_change;
    view.data = data;
    view.freeData = free_data;
    view.isEnabled = YES;
    [view setName:name];
    // Kept until the event that it is made in is over. By then the host has it.
    return (void *)CFAutorelease(CFBridgingRetain(view));
}
// end: widget

void stars_show(void *stars, int value)
{
    [(__bridge OwnStars *)stars show:value];
}

void stars_enable(void *stars, int is_enabled)
{
    [(__bridge OwnStars *)stars enable:is_enabled != 0];
}
