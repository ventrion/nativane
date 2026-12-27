"""What comes from outside the binding: widgets of the platform, and work from
another thread. What each has to do says `platform.rs` of the program in Rust."""

# pyright: basic, reportAttributeAccessIssue=false
# There are no types for GTK.

import threading

from log import Log
from scenarios import button

from nativane import Ui


def content(ui: Ui) -> None:
    # Only here, as there may be no GTK for the other scenarios.
    from nativane.gtk import Gtk

    log = Log(ui)
    host = ui.native_host().id("host").content(Gtk.DrawingArea())
    buttons = [
        button(ui, log, "replace", lambda: host.content(Gtk.Entry())),
        button(ui, log, "focus", host.focus),
        button(ui, log, "remove", host.remove_content),
    ]
    ui.window().id("main").child(
        ui.column().child(host).children(buttons).child(log.label())
    )


def post(ui: Ui) -> None:
    log = Log(ui)
    done = ui.state("")

    def append(part: str) -> None:
        done.update(lambda text: text + part)

    def work() -> None:
        for part in ["one ", "two"]:
            ui.post(append, part)

    start = button(ui, log, "start", lambda: threading.Thread(target=work).start())
    ui.window().id("main").child(
        ui.column()
        .child(start)
        .child(ui.label().id("done").text(done))
        .child(log.label())
    )
