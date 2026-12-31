"""Widgets of PyGObject in a NativeHost, with the library for GTK."""

from __future__ import annotations

import ctypes
import gc
import os
import subprocess
import sys
import unittest
import weakref
from collections.abc import Iterator
from typing import Any

from support import ID, described, output_of, perform, run, start

from nativane import App, Error, InterfaceError, NativeHost, Ui
from nativane._library import library

HAS_GTK = hasattr(library, "nva_gtk_native_host_set_content")


@unittest.skipIf(HAS_GTK or sys.platform != "linux", "has other widgets")
class WithoutGtk(unittest.TestCase):
    def test_there_is_no_place_for_a_widget(self) -> None:
        def build(ui: Ui) -> None:
            ui.window().child(ui.native_host().content(5))
            ui.native_host().remove_content()

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [str(e).split(": ", 1)[1] for e in raised.exception.exceptions]
        self.assertEqual(
            errors,
            [
                "NativeHost.content: takes a widget of GTK 4, or its address as a "
                "ctypes.c_void_p, not 5",
                "NativeHost.remove_content: the backend does not have the capability "
                '"native_host"',
            ],
        )


@unittest.skipUnless(HAS_GTK, "the library has no GTK")
class WithGtk(unittest.TestCase):
    Gtk: Any

    @classmethod
    def setUpClass(cls) -> None:
        from nativane.gtk import Gtk

        cls.Gtk = Gtk

    def test_a_widget_is_shown_and_can_be_used_again(self) -> None:
        clicks: list[str] = []

        def interface(ui: Ui) -> Iterator[None]:
            first, second = ui.native_host().id("a"), ui.native_host().id("b")
            ui.window().child(ui.column().children([first, second]))
            button = self.Gtk.Button(label="Mine")
            button.connect("clicked", lambda _button: clicks.append("mine"))
            first.content(button)
            yield
            yield
            self.assertIsNotNone(button.get_parent())
            button.emit("clicked")
            first.remove_content()
            second.content(button)
            yield
            yield
            self.assertIsNotNone(button.get_parent())

        run(interface)
        self.assertEqual(clicks, ["mine"])

    def test_the_address_of_a_widget_will_do(self) -> None:
        gtk, gobject = ctypes.CDLL("libgtk-4.so.1"), ctypes.CDLL("libgobject-2.0.so.0")
        for new in (gtk.gtk_drawing_area_new, gtk.gtk_builder_new):
            new.restype = ctypes.c_void_p
        gtk.gtk_widget_get_parent.restype = ctypes.c_void_p
        for function in (gtk.gtk_widget_get_parent, gobject.g_object_ref_sink):
            function.argtypes = [ctypes.c_void_p]
        told: list[str] = []

        def interface(ui: Ui) -> Iterator[None]:
            # With a reference of its own, as a library in C has one.
            widget = ctypes.c_void_p(gtk.gtk_drawing_area_new())
            gobject.g_object_ref_sink(widget)
            host = ui.native_host()
            ui.window().child(host)
            host.content(widget)
            yield
            yield
            self.assertTrue(gtk.gtk_widget_get_parent(widget))
            address: Any = widget.value
            # Not even the right one, as nothing could tell a wrong one from it.
            host.content(address)
            host.content(ctypes.c_void_p())
            host.content(ctypes.c_void_p(gtk.gtk_builder_new()))
            ui.native_host().content(widget)

        run(interface, lambda error: told.append(error.message))
        self.assertIn("or its address as a ctypes.c_void_p, not ", told[0])
        self.assertEqual(
            told[1:3], ["the widget is NULL", "the object is not a GtkWidget"]
        )
        self.assertIn("parent", told[3])
        self.assertEqual(len(told), 4)

    def test_a_widget_goes_with_its_host(self) -> None:
        class Drawing(self.Gtk.DrawingArea):  # type: ignore[name-defined, misc]
            note = ""

        gone: list[weakref.ref[object]] = []

        def interface(ui: Ui) -> Iterator[None]:
            column = ui.column()
            ui.window().child(column)

            def host() -> NativeHost:
                area = Drawing()
                # What the application adds to a widget lives as long as that does.
                area.note = "mine"
                gone.append(weakref.ref(area))
                return ui.native_host().content(area)

            replaced, destroyed, kept = host(), host(), host()
            column.children([replaced, destroyed, kept])
            yield
            yield
            replaced.content(self.Gtk.Label(label="Another"))
            destroyed.destroy()
            for _ in range(3):
                yield
            gc.collect()
            self.assertEqual([ref() is None for ref in gone], [True, True, False])

        run(interface)
        gc.collect()
        self.assertIsNone(gone[2]())

    def test_what_is_no_widget_is_refused(self) -> None:
        errors: list[Error] = []

        def build(ui: Ui) -> None:
            host = ui.native_host()
            ui.window().child(host)
            host.content(self.Gtk.Adjustment())
            host.content(self.Gtk.Label)
            host.content(None)
            host.content(self.Gtk.Window())

        with self.assertRaises(InterfaceError) as raised:
            App(ID).on_error(errors.append).run(build)
        messages = [str(e).split(": ", 1)[1] for e in raised.exception.exceptions]
        self.assertEqual(len(messages), 4)
        for message in messages[:3]:
            self.assertRegex(message, r"^NativeHost\.content: takes a widget of GTK 4")
        self.assertRegex(messages[3], "cannot be hosted")

    def test_a_handler_of_gtk_uses_the_interface(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            typed = ui.state("")
            entry = self.Gtk.Entry()
            entry.connect("changed", lambda entry: typed.set(entry.get_text()))
            label = ui.label().text(typed)
            button = ui.button().on_click(lambda: entry.set_text("from a handler"))
            ui.window().child(
                ui.column().children([ui.native_host().content(entry), label, button])
            )
            yield
            yield
            perform(button, "click")
            yield
            yield
            self.assertEqual(described(label), 'Label text=String("from a handler")')

        run(interface)

    def test_a_widget_follows_a_state_that_it_changes(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            level = ui.state(3.0)
            scale = self.Gtk.Scale.new_with_range(
                self.Gtk.Orientation.HORIZONTAL, 0, 10, 1
            )
            scale.connect("value-changed", lambda scale: level.set(scale.get_value()))
            host = ui.native_host().follow(level, scale.set_value)
            ui.window().child(host.content(scale))
            yield
            self.assertEqual(scale.get_value(), 3)
            level.set(7)
            yield
            self.assertEqual(scale.get_value(), 7)
            scale.set_value(5)
            yield
            self.assertEqual((level.get(), scale.get_value()), (5, 5))

        run(interface)

    def test_an_application_in_the_loop_of_another(self) -> None:
        # Not in a handler, but in a function that GLib calls.
        from gi.repository import GLib

        order: list[str] = []

        def inner(ui: Ui) -> None:
            ui.window().on_closed(lambda: order.append("inner"))
            ui.post(ui.quit)

        def outer(ui: Ui) -> None:
            ui.window().on_closed(lambda: order.append("outer"))

            def later() -> bool:
                App("dev.nativane.Inner").run(inner)
                ui.quit()
                return False

            GLib.timeout_add(0, later)

        App(ID).run(outer)
        self.assertEqual(order, ["inner", "outer"])

    def test_gtk_3_is_not_mixed_in(self) -> None:
        # The library must not get a widget of the other version.
        status, out, err = output_of(
            start(
                """
import sys, types
from nativane import App
gtk = types.ModuleType("gi.repository.Gtk")
gtk.MAJOR_VERSION, gtk.Widget = 3, object
sys.modules["gi.repository.Gtk"] = gtk
def build(ui):
    ui.window().child(ui.native_host().content(object()))
try:
    App("dev.nativane.Test").run(build)
except ExceptionGroup as error:
    print(len(error.exceptions))
"""
            )
        )
        self.assertEqual((status, out, err), (0, "1\n", ""))

    def test_there_is_no_display(self) -> None:
        environment = {"DISPLAY": "", "WAYLAND_DISPLAY": ""}
        process: subprocess.Popen[str] = start(
            """
from nativane import App, RunError
try:
    App("dev.nativane.Test").run(lambda ui: ui.window())
except RunError as error:
    print(error)
""",
            env=environment,
        )
        status, out, _err = output_of(process)
        self.assertEqual(status, 0)
        self.assertRegex(out, "^the application cannot start: ")


if __name__ == "__main__":
    os.environ.setdefault("GTK_A11Y", "test")
    unittest.main()
