"""The stars of the guide "A control of your own" on macOS, made with PyObjC: what
VoiceOver gets of them, and what they do with the mouse and the keys. A process cannot
try that with another one there, as the tests of the examples do elsewhere."""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path
from typing import Any

GUIDE = Path(__file__).parents[3] / "docs/guides/own-control"
HAS_PYOBJC = sys.platform == "darwin" and importlib.util.find_spec("AppKit") is not None


@unittest.skipUnless(HAS_PYOBJC, "needs macOS and PyObjC")
class OwnControl(unittest.TestCase):
    def setUp(self) -> None:
        sys.path.insert(0, str(GUIDE))
        self.addCleanup(sys.path.remove, str(GUIDE))

    def test_it_is_a_slider_with_a_name_a_mouse_and_keys(self) -> None:
        import AppKit
        from stars_appkit import Stars

        AppKit.NSApplication.sharedApplication()
        # Never shown.
        window = AppKit.NSWindow.alloc()
        window = window.initWithContentRect_styleMask_backing_defer_(
            ((0, 0), (200, 100)), 1, AppKit.NSBackingStoreBuffered, True
        )
        window.setReleasedWhenClosed_(False)
        told: list[int] = []
        stars = Stars("Rating", told.append)
        view: Any = stars.widget
        window.contentView().addSubview_(view)
        self.assertEqual(tuple(view.intrinsicContentSize()), (136, 24))
        view.setFrame_(((0, 0), (136, 24)))
        stars.show(3)
        self.assertEqual(told, [])

        self.assertTrue(view.isAccessibilityElement())
        self.assertTrue(view.isAccessibilityEnabled())
        self.assertEqual(view.accessibilityLabel(), "Rating")
        self.assertEqual(view.accessibilityRole(), "AXSlider")
        self.assertEqual(view.accessibilityValue(), 3)
        self.assertEqual(view.accessibilityValueDescription(), "3 of 5")
        self.assertTrue(view.accessibilityPerformIncrement())
        self.assertTrue(view.accessibilityPerformDecrement())
        self.assertEqual(told, [4, 3])

        def click(x: float) -> None:
            place = view.convertPoint_toView_((x, 12), None)
            event = AppKit.NSEvent
            event = event.mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure_(  # noqa: E501
                *(AppKit.NSEventTypeLeftMouseDown, place, 0, 0),
                *(window.windowNumber(), None, 0, 1, 1),
            )
            view.mouseDown_(event)

        def press(code: int, text: str) -> None:
            event = AppKit.NSEvent
            event = event.keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode_(  # noqa: E501
                *(AppKit.NSEventTypeKeyDown, (0, 0), 0, 0, window.windowNumber()),
                *(None, text, text, False, code),
            )
            view.keyDown_(event)

        click(100)
        self.assertEqual(told[-1], 4)
        self.assertEqual(window.firstResponder(), view)
        keys = [(124, "", 5), (126, "", 5), (123, "", 4), (125, "", 3), (115, "", 0)]
        for code, text, value in [*keys, (119, "", 5), (18, "1", 1), (22, "6", 1)]:
            press(code, text)
            self.assertEqual(told[-1], value, (code, text))

        stars.enable(False)
        self.assertFalse(view.isAccessibilityEnabled())
        self.assertFalse(view.acceptsFirstResponder())
        click(100)
        self.assertEqual(told[-1], 1)
        view.removeFromSuperview()


if __name__ == "__main__":
    unittest.main()
