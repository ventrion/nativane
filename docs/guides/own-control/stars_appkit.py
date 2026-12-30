"""The rating on macOS: a view of AppKit, with PyObjC."""

from __future__ import annotations

import math
import time
from collections.abc import Callable

import objc
from AppKit import (
    NSAccessibilityPostNotification,
    NSAccessibilitySliderRole,
    NSAccessibilityValueChangedNotification,
    NSBezierPath,
    NSColor,
    NSEvent,
    NSInsetRect,
    NSLineJoinStyleRound,
    NSRect,
    NSSize,
    NSView,
    NSWorkspace,
    NSZeroRect,
)


class Stars:
    """What the rest of the application has of the control. `on_change` is called when
    the user has changed the value."""

    def __init__(self, name: str, on_change: Callable[[int], object]) -> None:
        self.widget = OwnStars.alloc().initWithName_changed_(name, on_change)

    def show(self, value: int) -> None:
        """Shows a value, without a call of `on_change`."""
        self.widget.show_(value)

    def enable(self, on: bool) -> None:
        self.widget.enable_(on)


# snippet: widget
class OwnStars(NSView):
    def initWithName_changed_(
        self, name: str, on_change: Callable[[int], object]
    ) -> OwnStars:
        self = objc.super(OwnStars, self).initWithFrame_(NSZeroRect)
        self._value = 0
        # How many stars are filled just now, while that changes.
        self._filled = 0.0
        self._last_picture: float | None = None
        self._is_enabled = True
        self._on_change = on_change
        self.setName_(name)
        return self

    def isFlipped(self) -> bool:
        """It counts from the top."""
        return True

    def intrinsicContentSize(self) -> NSSize:
        return NSSize(5 * 28 - 4, 24)

    def drawRect_(self, _: NSRect) -> None:
        _draw(self._filled, self._is_enabled)

    # end: widget

    # snippet: value
    def show_(self, value: int) -> None:
        self._value = value
        self.setAccessibilityValue_(value)
        self.setAccessibilityValueDescription_(f"{value} of 5")
        NSAccessibilityPostNotification(self, NSAccessibilityValueChangedNotification)
        self.fill()

    def choose_(self, wanted: int) -> None:
        """The user wants this value."""
        wanted = min(max(wanted, 0), 5)
        if self._is_enabled and wanted != self._value:
            self.show_(wanted)
            self._on_change(wanted)

    def enable_(self, on: bool) -> None:
        """AppKit knows no disabled views, so the view has to be told."""
        self._is_enabled = on
        self.setAccessibilityEnabled_(on)
        self.setNeedsDisplay_(True)

    # end: value

    # snippet: input
    def acceptsFirstResponder(self) -> bool:
        return self._is_enabled

    def mouseDown_(self, event: NSEvent) -> None:
        self.window().makeFirstResponder_(self)
        place = self.convertPoint_fromView_(event.locationInWindow(), None)
        self.choose_(int(place.x // 28) + 1)

    def keyDown_(self, event: NSEvent) -> None:
        down, up = self._value - 1, self._value + 1
        # Left and down, right and up, Home, End.
        keys = {123: down, 125: down, 124: up, 126: up, 115: 0, 119: 5}
        digits = {str(digit): digit for digit in range(6)}
        wanted = keys.get(event.keyCode(), digits.get(event.characters()))
        if wanted is None:
            # Tab and the shortcuts are for others.
            objc.super(OwnStars, self).keyDown_(event)
        else:
            self.choose_(wanted)

    # end: input

    # snippet: names
    def setName_(self, name: str) -> None:
        """For VoiceOver. The value follows in `show_`."""
        self.setAccessibilityElement_(True)
        self.setAccessibilityRole_(NSAccessibilitySliderRole)
        self.setAccessibilityLabel_(name)
        # A view that is no control of AppKit is disabled for VoiceOver until it says
        # otherwise.
        self.setAccessibilityEnabled_(True)

    def accessibilityPerformIncrement(self) -> bool:
        self.choose_(self._value + 1)
        return True

    def accessibilityPerformDecrement(self) -> bool:
        self.choose_(self._value - 1)
        return True

    # end: names

    # snippet: colors
    def drawFocusRingMask(self) -> None:
        """AppKit draws the ring around this, while the view has the focus."""
        area = self.focusRingMaskBounds()
        NSBezierPath.bezierPathWithRoundedRect_xRadius_yRadius_(area, 4, 4).fill()

    def focusRingMaskBounds(self) -> NSRect:
        return NSInsetRect(self.bounds(), -3, -3)

    # end: colors

    # snippet: animation
    def fill(self) -> None:
        is_still = (
            NSWorkspace.sharedWorkspace().accessibilityDisplayShouldReduceMotion()
        )
        window = self.window()
        # Not before it is seen, and not if the user wants less motion.
        if is_still or window is None or not window.isVisible():
            self._filled = self._value
            self.setNeedsDisplay_(True)
        elif self._last_picture is None:
            self.fillMore()

    def fillMore(self) -> None:
        """Fills the stars one after the other, each in 40 ms. Each picture asks for the
        next one, and nothing runs once `value` is reached."""
        now = time.monotonic()
        step = 0.0 if self._last_picture is None else (now - self._last_picture) / 0.04
        rest = self._value - self._filled
        # Exactly the value at the end, which a sum would miss by a hair.
        self._filled = self._value - (rest - min(max(rest, -step), step))
        self.setNeedsDisplay_(True)
        self._last_picture = now if abs(rest) > step else None
        if self._last_picture is not None:
            self.performSelector_withObject_afterDelay_("fillMore", None, 1 / 60)

    # end: animation


# snippet: colors
def _color(is_enabled: bool) -> NSColor:
    """These are as the window is, light or dark, and AppKit draws again when that
    changes."""
    # Not that of a disabled text: one sees through it, and where a line lies over what
    # it goes around, it would be darker.
    return NSColor.controlAccentColor() if is_enabled else NSColor.systemGrayColor()


# end: colors


# snippet: drawing
def _draw(filled: float, is_enabled: bool) -> None:
    """Draws five stars of 24 by 24, 28 from one to the next, in points: AppKit brings
    them to the scale of the screen."""
    color = _color(is_enabled)
    for star in range(5):
        path = NSBezierPath.bezierPath()
        path.setLineWidth_(1.5)
        path.setLineJoinStyle_(NSLineJoinStyleRound)
        for corner in range(10):
            # The first one is at the top, and each second one further inside.
            angle = math.radians(corner * 36 - 90)
            radius = 4.8 if corner % 2 else 10.5
            x = 28 * star + 12 + radius * math.cos(angle)
            y = 12.6 + radius * math.sin(angle)
            path.lineToPoint_((x, y)) if corner else path.moveToPoint_((x, y))
        path.closePath()
        # One that is just being filled is seen through.
        color.colorWithAlphaComponent_(min(max(filled - star, 0), 1)).set()
        path.fill()
        color.set()
        path.stroke()


# end: drawing
