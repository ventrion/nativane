"""Who keeps what alive. The garbage collector is switched off in most of these
tests, so what goes, goes because nothing refers to it any more."""

from __future__ import annotations

import gc
import sys
import threading
import unittest
import weakref
from collections.abc import Iterator
from typing import Any

from support import HAS_APPKIT, ID, output_of, perform, run, start

from nativane import App, Child, Signal, Ui
from nativane._abi import ERROR_HANDLE, OK
from nativane._callbacks import held
from nativane._library import library


class Thing:
    """Something that a function of the application holds."""

    def touch(self, *_values: object) -> str:
        return ""


class WithoutCollector(unittest.TestCase):
    def setUp(self) -> None:
        gc.collect()
        gc.disable()
        self.addCleanup(gc.enable)
        self.held = held()

    def tearDown(self) -> None:
        self.assertEqual(held(), self.held)

    def test_the_end_of_the_application_releases_everything(self) -> None:
        things: list[weakref.ref[object]] = []

        def interface(ui: Ui) -> Iterator[None]:
            thing = Thing()
            things.extend([weakref.ref(thing), weakref.ref(ui)])
            count = ui.state(0)
            derived = count.map(thing.touch)
            things.extend(weakref.ref(signal) for signal in (count, derived))
            button = ui.button()
            # Each holds the interface, and so itself.
            button.on_click(lambda: thing.touch(button, ui, count, derived))
            button.text(derived)
            window = ui.window().child(button)
            window.on_closed(lambda: thing.touch(window))
            # Never put into anything.
            ui.label().text(count.combine(derived, thing.touch))
            yield
            perform(button, "click")
            yield
            ui.post(thing.touch, ui)

        run(interface, lambda error: things.append(weakref.ref(error)))
        self.assertEqual([thing() for thing in things], [None] * 4)

    def test_an_interface_that_fails_is_released(self) -> None:
        things: list[weakref.ref[object]] = []

        def build(ui: Ui) -> None:
            thing = Thing()
            things.append(weakref.ref(thing))
            ui.window().child(ui.button().on_click(lambda: thing.touch(ui)))
            raise ValueError

        try:
            App(ID).run(build)
        except ValueError:
            pass
        self.assertIsNone(things[0]())

    def test_what_is_replaced_or_destroyed_is_released(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            column = ui.column()
            ui.window().child(column)
            thing = Thing()
            gone = weakref.ref(thing)
            count = ui.state(0)
            label = ui.label().text(count.map(thing.touch))
            column.child(label)
            del thing
            yield
            self.assertIsNotNone(gone())
            # The signal goes with the property that was bound to it.
            label.text("a value")
            yield
            self.assertIsNone(gone())

            thing = Thing()
            gone = weakref.ref(thing)
            button = ui.button().on_click(thing.touch)
            del thing
            button.on_click(print)
            self.assertIsNone(gone())

            thing = Thing()
            gone = weakref.ref(thing)
            button.on_click(thing.touch)
            del thing
            button.destroy()
            yield
            self.assertIsNone(gone())
            # A call that is refused releases what it was given.
            thing = Thing()
            gone = weakref.ref(thing)
            button.on_click(thing.touch)
            del thing
            yield
            self.assertIsNone(gone())

        # The last call is an error, which nobody is to see.
        run(interface, lambda error: None)

    def test_rows_that_come_and_go_leave_nothing(self) -> None:
        rounds, rows = 60, 20
        blocks: list[int] = []
        held_after: list[int] = []
        signals: list[int | None] = []

        def interface(ui: Ui) -> Iterator[None]:
            selected = ui.state(0)
            column = ui.column()
            ui.window().child(column)

            def row(number: int) -> Child:
                is_open = ui.state(False)
                is_selected = selected.map(lambda n: n == number)
                both = is_selected.combine(is_open, lambda a, b: a and b)
                signals.extend(s.signal_id for s in (is_open, is_selected, both))
                button = ui.button().text(both.map(str))
                button.on_click(lambda: is_open.set(button.node_id is not None))
                return (
                    ui.row()
                    .child(button)
                    .child(ui.checkbox().checked(is_open).on_change(is_open.set))
                )

            for _ in range(rounds):
                column.children(row(number) for number in range(rows))
                selected.update(lambda n: n + 1)
                yield
                column.clear()
                yield
                blocks.append(sys.getallocatedblocks())
                held_after.append(held())
                # The library has none of them any more, states included.
                self.assertEqual(len(signals), 3 * rows)
                for signal in signals:
                    self.assertEqual(library.nva_signal_refresh(signal), ERROR_HANDLE)
                signals.clear()

        run(interface)
        self.assertEqual(set(held_after[1:]), {held_after[1]})
        # 1200 rows made and gone. Python itself keeps a few blocks in reserve.
        middle = rounds // 2
        self.assertLess(blocks[-1] - blocks[middle], 50, blocks)

    def test_the_last_user_of_a_signal_may_be_another_thread(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            thing = Thing()
            gone = weakref.ref(thing)
            kept: list[Signal[Any]] = [ui.state(0).map(thing.touch), ui.state(0)]
            signals = [signal.signal_id for signal in kept]
            del thing
            for signal in signals:
                self.assertEqual(library.nva_signal_refresh(signal), OK)
            thread = threading.Thread(target=kept.clear)
            thread.start()
            thread.join()
            yield
            yield
            self.assertIsNone(gone())
            for signal in signals:
                self.assertEqual(library.nva_signal_refresh(signal), ERROR_HANDLE)

        run(interface)


class WithCollector(unittest.TestCase):
    def test_a_cycle_with_a_signal_is_collected(self) -> None:
        # The collector may run on any thread; here it is another one.
        def interface(ui: Ui) -> Iterator[None]:
            ui.window()
            yield
            before = held()
            cycle: list[object] = [ui.state(0).map(str)]
            cycle.append(cycle)
            self.assertEqual(held(), before + 1)
            del cycle
            thread = threading.Thread(target=gc.collect)
            thread.start()
            thread.join()
            yield
            yield
            self.assertEqual(held(), before)

        run(interface)


class AtTheEndOfTheProgram(unittest.TestCase):
    def check(self, program: str, status: int = 0) -> None:
        ended, _out, err = output_of(start(program, "-W", "error"))
        self.assertEqual((ended, err), (status, ""))

    def test_signals_that_are_left(self) -> None:
        self.check(
            """
from nativane import App
kept = []
def build(ui):
    count = ui.state(0)
    kept.extend([ui, count, count.map(str), ui.window()])
    kept.append(kept)
    ui.quit()
App("dev.nativane.Test").run(build)
"""
        )

    def test_the_program_ends_in_the_middle(self) -> None:
        self.check(
            """
import os, sys
from nativane import App
def build(ui):
    global count, derived
    count = ui.state(0)
    derived = count.map(str)
    ui.window().child(ui.label().text(derived))
    sys.exit(3)
App("dev.nativane.Test").run(build)
""",
            3,
        )

    def test_a_thread_that_does_not_look_whether_it_has_ended(self) -> None:
        # Python up to 3.12 ends such a thread as soon as it runs code of Python,
        # and aborts if that is inside the library.
        self.check(
            """
import sys, threading
from nativane import App
ended, at_work = threading.Event(), threading.Semaphore(0)
def build(ui):
    done, button = ui.state(0), ui.button()
    ui.window().child(button)
    ui.quit()
    def download():
        ended.wait()
        at_work.release()
        while True:
            ui.post(done.set, 1)
            done.map(str)
            button.on_click(print).text(done)
    for _ in range(4):
        threading.Thread(target=download, daemon=True).start()
App("dev.nativane.Test").run(build)
sys.stderr = None  # For the errors, which are not what this is about.
ended.set()
for _ in range(4):
    at_work.acquire()
"""
        )

    @unittest.skipIf(HAS_APPKIT, "AppKit has only the main thread")
    def test_an_application_on_a_thread(self) -> None:
        self.check(
            """
import threading
from nativane import App
uis = []
built = threading.Event()
def build(ui):
    uis.append(ui)
    ui.window().child(ui.label().text(ui.state(0).map(str)))
    ui.post(built.set)
thread = threading.Thread(target=App("dev.nativane.Test").run, args=[build])
thread.start()
built.wait()
uis[0].quit()
# Python waits for the thread.
"""
        )


if __name__ == "__main__":
    unittest.main()
