"""The program of AppKit around the page of `embedded.py`, with PyObjC."""

# PyObjC has no types of its own.
# pyright: basic, reportMissingImports=false, reportAttributeAccessIssue=false

from __future__ import annotations

import os
import sys
from typing import Any

from appearance import appearance

from nativane import App, Running, Ui, appkit

assert sys.platform == "darwin"

import objc  # noqa: E402
from AppKit import (  # noqa: E402
    NSApplication,
    NSBackingStoreBuffered,
    NSButton,
    NSLayoutConstraint,
    NSObject,
    NSTextField,
    NSView,
    NSWindow,
)


class Preferences(NSObject):  # type: ignore[misc]
    """Knows the pages, and shows the one that is chosen beside them."""

    def initWithPages_(self, pages: list[Any]) -> Preferences:
        self = objc.super(Preferences, self).init()
        self.pages = pages
        return self

    def choose_(self, sender: Any) -> None:
        for number, page in enumerate(self.pages):
            page.setHidden_(number != sender.tag())

    def applicationShouldTerminateAfterLastWindowClosed_(self, _: Any) -> bool:
        return True


def arrange(content: Any, side: Any, view: Any) -> None:
    """Gives a page the room beside the list. The window gets no smaller than the page
    needs."""
    view.setTranslatesAutoresizingMaskIntoConstraints_(False)
    NSLayoutConstraint.activateConstraints_(
        [
            view.leadingAnchor().constraintEqualToAnchor_(side.trailingAnchor()),
            view.trailingAnchor().constraintEqualToAnchor_(content.trailingAnchor()),
            view.topAnchor().constraintEqualToAnchor_(content.topAnchor()),
            view.bottomAnchor().constraintEqualToAnchor_(content.bottomAnchor()),
        ]
    )


# snippet: embedded-appkit
def add_appearance(content: Any, side: Any, pages: list[Any]) -> Running:
    """Adds the page that Nativane shows, to the right of the list."""

    def build(ui: Ui) -> None:
        view = appkit.widget(appearance(ui))
        content.addSubview_(view)
        arrange(content, side, view)
        pages.append(view)

    return App("dev.nativane.Embedded").start(build)


# end: embedded-appkit


def main() -> int:
    with objc.autorelease_pool():
        program = NSApplication.sharedApplication()
        # The tests of the examples leave the screen to whoever works at the Mac.
        is_in_background = "NATIVANE_BACKGROUND" in os.environ
        # Accessory or regular.
        program.setActivationPolicy_(1 if is_in_background else 0)
        window = NSWindow.alloc().initWithContentRect_styleMask_backing_defer_(
            ((0, 0), (560, 320)),
            # Titled, closable, miniaturizable and resizable.
            1 | 2 | 4 | 8,
            NSBackingStoreBuffered,
            True,
        )
        window.setReleasedWhenClosed_(False)
        window.setTitle_("Preferences")
        content = window.contentView()

        side = NSView.alloc().initWithFrame_(((0, 0), (160, 320)))
        side.setAutoresizingMask_(16)  # NSViewHeightSizable
        content.addSubview_(side)
        general = NSTextField.labelWithString_("A page of AppKit")
        # A label would rather have the window as low as itself.
        general.setContentHuggingPriority_forOrientation_(1, 1)
        content.addSubview_(general)
        arrange(content, side, general)

        pages: list[Any] = [general]
        running = add_appearance(content, side, pages)
        preferences = Preferences.alloc().initWithPages_(pages)
        program.setDelegate_(preferences)
        for number, name in enumerate(("General", "Appearance")):
            button = NSButton.radioButtonWithTitle_target_action_(
                name, preferences, "choose:"
            )
            button.setTag_(number)
            button.setFrame_(((16, 280 - 28 * number), (130, 20)))
            button.setState_(number)
            side.addSubview_(button)
        preferences.choose_(side.subviews()[1])

        window.center()
        if is_in_background:
            window.orderBack_(None)
        else:
            window.makeKeyAndOrderFront_(None)
            program.activateIgnoringOtherApps_(True)
        # Ends the process, and the page before it.
        program.run()
    running.quit()
    return 0
