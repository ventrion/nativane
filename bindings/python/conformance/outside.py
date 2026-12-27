"""What comes from outside the binding: widgets of the platform, and work from
another thread. What each has to do says `platform.rs` of the program in Rust."""

# pyright: basic, reportAttributeAccessIssue=false
# There are no types for GTK.

import threading
import time
from collections import deque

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


def flood(ui: Ui) -> None:
    log = Log(ui)
    done = ui.state(0)
    waiting: deque[None] = deque()
    ran = 0

    def work() -> None:
        end = time.perf_counter() + 0.0001
        while time.perf_counter() < end:
            pass

    def add() -> None:
        work()
        done.update(lambda number: number + 1)

    def some() -> None:
        for _ in range(500):
            ui.post(add)

    def piece() -> None:
        nonlocal ran
        work()
        waiting.pop()
        ran += 1
        if ran == 1_000:
            ui.quit()

    def post() -> None:
        while True:
            if len(waiting) >= 20_000:
                time.sleep(0)
                continue
            waiting.append(None)
            if not ui.post(piece):
                return

    def start() -> None:
        for _ in range(4):
            threading.Thread(target=post, daemon=True).start()
        while len(waiting) < 1_100:
            time.sleep(0)

    buttons = [button(ui, log, "some", some), button(ui, log, "start", start)]
    ui.window().id("main").child(
        ui.column()
        .children(buttons)
        .child(ui.label().id("done").text(done.map(str)))
        .child(log.label())
    )
