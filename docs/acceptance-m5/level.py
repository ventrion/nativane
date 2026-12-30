import math

from nativane import App, Ui
from nativane.gtk import Gtk

from gi.repository import Gdk, Graphene


class Level(Gtk.Widget, Gtk.AccessibleRange):
    __gtype_name__ = "MixerLevel"

    def __init__(self, on_change):
        super().__init__(accessible_role=Gtk.AccessibleRole.SLIDER, focusable=True)
        self.value = 0
        self.on_change = on_change
        drag = Gtk.GestureDrag()
        drag.connect("drag-begin", lambda g, x, y: (self.grab_focus(), self.point(x)))
        drag.connect("drag-update", lambda g, dx, dy: self.point(g.get_start_point()[1] + dx))
        self.add_controller(drag)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self.key)
        self.add_controller(keys)
        self.connect("state-flags-changed", lambda *a: self.queue_draw())
        self.update_property(
            [Gtk.AccessibleProperty.LABEL, Gtk.AccessibleProperty.VALUE_MIN,
             Gtk.AccessibleProperty.VALUE_MAX],
            ["Recording level", 0.0, 10.0])

    def do_measure(self, orientation, _):
        size = 200 if orientation == Gtk.Orientation.HORIZONTAL else 24
        return size, size, -1, -1

    def do_snapshot(self, snapshot):
        color = self.get_color()
        width = self.get_width() / 10
        for i in range(10):
            part = color.copy()
            if not self.is_sensitive():
                part.alpha *= 0.4
            part.alpha *= 1.0 if i < self.value else 0.2
            snapshot.append_color(part, Graphene.Rect().init(i * width + 1, 2, width - 2, 20))

    def show(self, value):
        self.value = value
        self.update_property([Gtk.AccessibleProperty.VALUE_NOW], [float(value)])
        self.queue_draw()

    def choose(self, value):
        value = min(max(value, 0), 10)
        if value != self.value:
            self.show(value)
            self.on_change(value)

    def point(self, x):
        self.choose(round(x / self.get_width() * 10))

    def key(self, _, key, _code, held):
        step = {Gdk.KEY_Right: 1, Gdk.KEY_Up: 1, Gdk.KEY_Left: -1, Gdk.KEY_Down: -1}.get(key)
        if step is None:
            return False
        self.choose(self.value + step)
        return True


def build(ui: Ui):
    value = ui.state(3)
    locked = ui.state(False)
    level = Level(value.set)
    host = (ui.native_host().id("level").enabled(locked.map(lambda on: not on)).content(level)
            .follow(value, level.show).follow(locked, lambda on: level.set_sensitive(not on)))
    ui.window().id("main").title("Level").child(ui.column().padding(16).gap(12).children([
        host,
        ui.label().id("value").text(value.map(lambda v: f"Level: {v}")),
        ui.button().id("reset").text("Reset").on_click(lambda: value.set(3)),
        ui.checkbox().id("lock").text("Lock").checked(locked).on_change(locked.set),
    ]))


App("dev.nativane.Level").run(build)
