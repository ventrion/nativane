"""The program of GTK around the page of `embedded.py`."""

# PyGObject has no types of its own.
# pyright: basic, reportMissingImports=false, reportAttributeAccessIssue=false

import sys

from appearance import appearance
from gi.repository import Gio

from nativane import App, Running, Ui, gtk
from nativane.gtk import Gtk


# snippet: embedded
def add_appearance(pages: Gtk.Stack) -> Running:
    """Adds the page that Nativane shows."""

    def build(ui: Ui) -> None:
        widget = gtk.widget(appearance(ui))
        pages.add_titled(widget, "appearance", "Appearance")

    return App("dev.nativane.Embedded").start(build)


# end: embedded


def main() -> int:
    started: list[Running] = []

    def activate(program: Gtk.Application) -> None:
        pages = Gtk.Stack(hexpand=True)
        general = Gtk.Label(label="A page of GTK")
        pages.add_titled(general, "general", "General")
        sidebar = Gtk.StackSidebar(stack=pages)
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        row.append(sidebar)
        row.append(Gtk.Separator(orientation=Gtk.Orientation.VERTICAL))
        row.append(pages)
        window = Gtk.ApplicationWindow(application=program, title="Preferences")
        window.set_default_size(560, 320)
        window.set_child(row)
        window.set_titlebar(Gtk.HeaderBar())

        started.append(add_appearance(pages))
        pages.set_visible_child_name("appearance")
        window.present()

    program = Gtk.Application(
        application_id="dev.nativane.Embedded",
        flags=Gio.ApplicationFlags.NON_UNIQUE,
    )
    program.connect("activate", activate)
    status: int = program.run(sys.argv)
    # The page has closed with the window, or does so now.
    for page in started:
        page.quit()
    return status
