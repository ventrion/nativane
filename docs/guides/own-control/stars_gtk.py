"""The rating on Linux: a widget of GTK4."""

# PyGObject has no types of its own.
# pyright: reportAttributeAccessIssue=false
from __future__ import annotations

import math
from collections.abc import Callable

import gi

from nativane.gtk import Gtk

gi.require_version("Graphene", "1.0")
from gi.repository import Gdk, GLib, Gsk  # noqa: E402

# snippet: colors
# The colours are those of the theme, also when it changes, because GTK gives them to
# the widget by its name in CSS. It draws the outline by itself.
_STYLE = Gtk.CssProvider()
_STYLE.load_from_string(
    # Nearer to the text, so that it is light enough where the theme is dark.
    """own-stars { color: mix(@theme_selected_bg_color, @theme_fg_color, 0.3); }
    own-stars:disabled { color: @insensitive_fg_color; }
    own-stars:focus-visible { outline: 2px solid alpha(currentColor, 0.5);
        outline-offset: 3px; border-radius: 4px; }"""
)


def _follow_the_theme(display: Gdk.Display) -> None:
    priority = Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    # Without effect for one that is there already.
    Gtk.StyleContext.add_provider_for_display(display, _STYLE, priority)


# end: colors


# snippet: widget
class Stars(Gtk.Widget, Gtk.AccessibleRange):
    """`on_change` is called when the user has changed the value."""

    __gtype_name__ = "OwnStars"

    def __init__(self, name: str, on_change: Callable[[int], object]) -> None:
        super().__init__(
            css_name="own-stars",
            accessible_role=Gtk.AccessibleRole.SLIDER,
            focusable=True,
        )
        self._value = 0
        # How many stars are filled just now, while that changes.
        self._filled = 0.0
        self._is_filling = False
        self._on_change = on_change
        _follow_the_theme(self.get_display())
        self._take_input()
        self._set_name(name)

    @property
    def widget(self) -> Gtk.Widget:
        return self

    def do_measure(
        self, orientation: Gtk.Orientation, _: int
    ) -> tuple[int, int, int, int]:
        size = 5 * 28 - 4 if orientation == Gtk.Orientation.HORIZONTAL else 24
        return size, size, -1, -1

    def do_snapshot(self, snapshot: Gtk.Snapshot) -> None:
        _draw(snapshot, self.get_color(), self._filled)

    # end: widget

    # snippet: value
    def show(self, value: int) -> None:
        """Shows a value, without a call of `on_change`."""
        self._value = value
        self.update_property(
            [Gtk.AccessibleProperty.VALUE_NOW, Gtk.AccessibleProperty.VALUE_TEXT],
            [float(value), f"{value} of 5"],
        )
        self._fill()

    def _choose(self, wanted: int) -> None:
        """The user wants this value."""
        wanted = min(max(wanted, 0), 5)
        if wanted != self._value:
            self.show(wanted)
            self._on_change(wanted)

    def enable(self, on: bool) -> None:
        """GTK takes the input from what is in a host that is disabled, but tells screen
        readers only of the widget itself."""
        self.set_sensitive(on)

    # end: value

    # snippet: input
    def _take_input(self) -> None:
        click = Gtk.GestureClick()
        click.connect("pressed", self._pressed)
        self.add_controller(click)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self._key_pressed)
        self.add_controller(keys)

    def _pressed(self, _: Gtk.GestureClick, _count: int, x: float, _y: float) -> None:
        self.grab_focus()
        self._choose(int(x / 28) + 1)

    def _key_pressed(
        self, _: Gtk.EventControllerKey, key: int, _code: int, held: Gdk.ModifierType
    ) -> bool:
        # The shortcuts are for others.
        if held & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK):
            return Gdk.EVENT_PROPAGATE
        keys = {
            "Left": self._value - 1,
            "Down": self._value - 1,
            "Right": self._value + 1,
            "Up": self._value + 1,
            "Home": 0,
            "End": 5,
        }
        digit = chr(Gdk.keyval_to_unicode(key))
        wanted = int(digit) if digit in "012345" else keys.get(Gdk.keyval_name(key))
        # And so is Tab.
        if wanted is None:
            return Gdk.EVENT_PROPAGATE
        self._choose(wanted)
        return Gdk.EVENT_STOP

    # end: input

    # snippet: names
    # The role is in `__init__`. The value follows in `show`.
    def _set_name(self, name: str) -> None:
        self.update_property(
            [
                Gtk.AccessibleProperty.LABEL,
                Gtk.AccessibleProperty.VALUE_MIN,
                Gtk.AccessibleProperty.VALUE_MAX,
            ],
            [name, 0.0, 5.0],
        )

    def do_set_current_value(self, value: float) -> bool:
        """A screen reader can set the value, too."""
        self._choose(round(value))
        return True

    # end: names

    # snippet: animation
    def _fill(self) -> None:
        """Fills the stars one after the other, each in 40 ms. The time is that of the
        picture, so it takes as long on every screen, and nothing runs once `value` is
        reached."""
        # Not before it is seen, and not if the user has switched animations off.
        is_animated = self.get_settings().get_property("gtk-enable-animations")
        if not is_animated or not self.get_mapped():
            self._filled = self._value
            self.queue_draw()
        elif not self._is_filling:
            self._is_filling = True
            self._last_picture: int | None = None
            self.add_tick_callback(Stars._fill_more)

    def _fill_more(self, clock: Gdk.FrameClock) -> bool:
        now = clock.get_frame_time()
        step = 0.0
        if self._last_picture is not None:
            step = (now - self._last_picture) / 40_000
        self._last_picture = now
        rest = self._value - self._filled
        # Exactly the value at the end, which a sum would miss by a hair.
        self._filled = self._value - (rest - min(max(rest, -step), step))
        self.queue_draw()
        self._is_filling = abs(rest) > step
        return GLib.SOURCE_CONTINUE if self._is_filling else GLib.SOURCE_REMOVE

    # end: animation


# snippet: drawing
def _draw(snapshot: Gtk.Snapshot, color: Gdk.RGBA, filled: float) -> None:
    """Draws five stars of 24 by 24, 28 from one to the next, in logical pixels: GTK
    brings them to the scale of the screen."""
    line = Gsk.Stroke.new(1.5)
    line.set_line_join(Gsk.LineJoin.ROUND)
    for star in range(5):
        path = Gsk.PathBuilder.new()
        for corner in range(10):
            # The first one is at the top, and each second one further inside.
            angle = math.radians(corner * 36 - 90)
            radius = 4.8 if corner % 2 else 10.5
            x = 28 * star + 12 + radius * math.cos(angle)
            y = 12.6 + radius * math.sin(angle)
            path.line_to(x, y) if corner else path.move_to(x, y)
        path.close()
        shape = path.to_path()
        # One that is just being filled is seen through.
        inside = color.copy()
        inside.alpha *= min(max(filled - star, 0), 1)
        snapshot.append_fill(shape, Gsk.FillRule.WINDING, inside)
        snapshot.append_stroke(shape, line, color)


# end: drawing
