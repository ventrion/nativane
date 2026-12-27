"""Work on other threads."""

from __future__ import annotations

import sys
import threading
import time
import unittest
import weakref
from collections.abc import Callable, Iterator
from types import FrameType

from support import ID, described, output_of, perform, run, start

from nativane import App, Child, Error, InterfaceError, RunError, Signal, State, Ui
from nativane._callbacks import is_in_callback


def on_another_thread(function: Callable[[], object]) -> None:
    thread = threading.Thread(target=function)
    thread.start()
    thread.join()


class Post(unittest.TestCase):
    def test_functions_run_in_their_order_with_their_arguments(self) -> None:
        done: list[tuple[str, int, int]] = []
        main = threading.get_ident()

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()

            def work() -> None:
                for part in range(100):
                    ui.post(
                        lambda n: done.append(("a", n, threading.get_ident())), part
                    )

            on_another_thread(work)
            ui.post(done.append, ("b", 0, main))
            self.assertEqual(done, [])
            yield
            yield

        run(interface)
        expected = [("a", part, main) for part in range(100)]
        self.assertEqual(done, [*expected, ("b", 0, main)])

    def test_threads_run_while_the_application_waits(self) -> None:
        def build(ui: Ui) -> None:
            ui.window()
            answers = iter(range(1000))

            def work() -> None:
                # Each step needs both threads, and nothing else wakes the loop.
                for _ in range(100):
                    arrived = threading.Event()
                    ui.post(arrived.set)
                    if not arrived.wait(30):
                        return
                    next(answers)
                ui.quit()

            threading.Thread(target=work, daemon=True).start()

        App(ID).run(build)

    def test_quit_takes_effect_while_threads_post_without_a_pause(self) -> None:
        # In a program of its own, which is ended if it does not end by itself.
        # That takes a fraction of a second, so the limit of `output_of` is for a
        # machine of any speed.
        program = """
import threading
from nativane import App

def build(ui):
    ui.window().on_closed(lambda: print("closed"))
    is_flooded, ran = threading.Event(), []
    def part():
        ran.append(None)
        if len(ran) == 10_000:
            is_flooded.set()
    def work():
        while ui.post(part):
            pass
    def stop():
        is_flooded.wait()
        ui.quit()
    for target in (work, work, work, work, stop):
        threading.Thread(target=target).start()

App("dev.nativane.Test").run(build)
"""
        status, out, err = output_of(start(program, "-W", "error"))
        self.assertEqual((status, out, err), (0, "closed\n", ""))

    def test_what_is_posted_meanwhile_has_a_turn_of_its_own(self) -> None:
        # So `quit` and events get theirs, however much there is to run.
        runs: list[None] = []

        def build(ui: Ui) -> None:
            ui.window()

            def again() -> None:
                if not runs:
                    ui.quit()
                runs.append(None)
                if len(runs) < 1000:
                    ui.post(again)

            ui.post(again)

        App(ID).run(build)
        self.assertEqual(len(runs), 1)

    def test_quit_overtakes_what_was_posted_before_it(self) -> None:
        for calls in (lambda quit_: quit_(), on_another_thread):
            ran: list[str] = []

            def build(
                ui: Ui,
                calls: Callable[[Callable[[], object]], object] = calls,
                ran: list[str] = ran,
            ) -> None:
                ui.window().on_closed(lambda: ran.append("closed"))

                def first() -> None:
                    ran.append("first")
                    calls(ui.quit)
                    ran.append("to its end")

                # They have time in the same turn.
                ui.post(first)
                ui.post(ran.append, "second")

            App(ID).run(build)
            self.assertEqual(ran, ["first", "to its end", "closed"])

    def test_what_was_typed_before_quit_is_there_at_the_end(self) -> None:
        for calls in (lambda quit_: quit_(), on_another_thread):
            saved: list[str] = []

            def interface(
                ui: Ui,
                calls: Callable[[Callable[[], object]], object] = calls,
                saved: list[str] = saved,
            ) -> Iterator[None]:
                text = ui.state("")
                field = ui.text_input().value(text).on_change(text.set)
                window = ui.window().child(field)
                window.on_closed(lambda: saved.append(text.get()))
                yield
                perform(field, "type typed")
                calls(ui.quit)
                yield

            run(interface)
            self.assertEqual(saved, ["typed"])

    def test_a_posted_quit_comes_after_what_was_posted_before(self) -> None:
        ran: list[str] = []

        def build(ui: Ui) -> None:
            ui.window().on_closed(lambda: ran.append("closed"))
            for part in ("first", "second"):
                ui.post(ran.append, part)
            ui.post(ui.quit)

        App(ID).run(build)
        self.assertEqual(ran, ["first", "second", "closed"])

    def test_a_turn_leaves_what_it_has_no_time_for_to_the_next(self) -> None:
        shown: list[tuple[int, str]] = []

        def interface(ui: Ui) -> Iterator[None]:
            count = ui.state(0)
            label = ui.label().text(count.map(str))
            ui.window().child(label)

            def slow(part: int) -> None:
                shown.append((part, described(label)))
                count.set(part)
                end = time.perf_counter() + 0.01
                while time.perf_counter() < end:
                    pass

            yield
            for part in (1, 2, 3):
                ui.post(slow, part)
            for _ in range(4):
                yield

        run(interface)
        # The window has changed after each of them.
        expected = [(n + 1, f'Label text=String("{n}")') for n in range(3)]
        self.assertEqual(shown, expected)

    def test_what_waits_at_the_end_is_dropped_and_released(self) -> None:
        ran: list[None] = []
        kept: list[weakref.ref[object]] = []

        class Late:
            def __call__(self) -> None:
                ran.append(None)

        def build(ui: Ui) -> None:
            def closed() -> None:
                # The next turn, for which this is, does not come.
                late = Late()
                kept.append(weakref.ref(late))
                self.assertTrue(ui.post(late))

            ui.window().on_closed(closed)
            ui.quit()

        App(ID).run(build)
        self.assertEqual(ran, [])
        self.assertIsNone(kept[0]())

    def test_a_run_that_is_kept_from_its_start_is_asked_for_again(self) -> None:
        # As a handler for a signal does that raises just as the library calls the
        # task, which no signal can be made to do at will: a trace function does.
        program = """
import sys
from nativane import App

def interrupt(frame, event, argument):
    if frame.f_code.co_name.endswith("run_task"):
        raise ValueError("as from a handler for a signal")

def build(ui):
    ui.window().on_closed(lambda: print("closed"))
    def first():
        sys.settrace(interrupt)
        ui.post(second)
    def second():
        print("second")
        ui.quit()
    ui.post(first)

App("dev.nativane.Test").run(build)
"""
        status, out, err = output_of(start(program))
        self.assertEqual((status, out), (0, "second\nclosed\n"), err)
        self.assertIn("as from a handler for a signal", err)

    def test_an_exception_in_one_function_does_not_lose_the_others(self) -> None:
        errors: list[Error] = []
        ran: list[int] = []

        def interface(ui: Ui) -> Iterator[None]:
            ui.window()

            def fail() -> None:
                raise ValueError("no")

            for number in (1, 2):
                ui.post(fail)
                ui.post(ran.append, number)
            yield
            yield

        run(interface, errors.append)
        self.assertEqual((ran, len(errors)), ([1, 2], 2))

    def test_after_the_end_it_says_so(self) -> None:
        kept: list[Ui] = []

        class Work:
            def __call__(self) -> None:
                raise AssertionError("it runs")

        work = [Work()]
        gone = weakref.ref(work[0])

        def build(ui: Ui) -> None:
            kept.append(ui)
            window = ui.window()
            ui.post(window.close)
            ui.post(ui.post, ui.post, work[0])

        App(ID).run(build)
        ui = kept[0]
        self.assertFalse(ui.post(work[0]))
        on_another_thread(lambda: self.assertFalse(ui.post(work[0])))
        ui.quit()
        self.assertIsNone(ui.application)
        work.clear()
        self.assertIsNone(gone())

    def test_the_library_runs_no_python_on_the_thread_that_posts(self) -> None:
        # Not even while the application ends, when Python does not know it yet.
        # Python up to 3.12 may end a daemon thread in there, which aborts.
        said: list[bool] = []
        inside: list[str] = []

        def watch(frame: FrameType, event: str, _argument: object) -> None:
            if event == "call" and is_in_callback(frame):
                inside.append(frame.f_code.co_name)

        def work(ui: Ui) -> None:
            sys.setprofile(watch)
            said.append(ui.post(print))

        class Last:
            def __init__(self, ui: Ui) -> None:
                self.ui = ui

            def __call__(self) -> None:
                pass

            def __del__(self) -> None:
                on_another_thread(lambda: work(self.ui))

        def build(ui: Ui) -> None:
            ui.window()
            # In no window, so it stays until the end.
            ui.button().on_click(Last(ui))
            ui.quit()

        App(ID).run(build)
        self.assertEqual((said, inside), ([False], []))


class TheWrongThread(unittest.TestCase):
    def test_an_application_does_not_run_on_a_daemon_thread(self) -> None:
        said: list[str] = []

        def work() -> None:
            try:
                App(ID).run(lambda ui: ui.window())
            except RunError as error:
                said.append(str(error))

        thread = threading.Thread(target=work, daemon=True)
        thread.start()
        thread.join()
        self.assertRegex(said[0], "cannot run on a daemon thread")

    def test_a_call_is_an_error_that_names_the_way(self) -> None:
        errors: list[tuple[str, int]] = []

        def handle(error: Error) -> None:
            errors.append((str(error).split(": ", 1)[1], threading.get_ident()))

        def interface(ui: Ui) -> Iterator[None]:
            count = ui.state(1)
            label = ui.label().text("before")
            ui.window().child(label)

            def work() -> None:
                label.text("after")
                count.set(2)
                self.assertEqual(count.get(), 1)
                ui.label().text("nothing")

            on_another_thread(work)
            yield
            yield
            self.assertEqual(described(label), 'Label text=String("before")')
            self.assertEqual(count.get(), 1)

        # The first run is refused, since the errors came while it was built.
        with self.assertRaises(InterfaceError) as raised:
            run(interface, handle)
        self.assertEqual(len(raised.exception.exceptions), 4)

        def later(ui: Ui) -> Iterator[None]:
            steps = interface(ui)
            ui.window()
            yield
            yield from steps

        run(later, handle)
        message = (
            "the application belongs to another thread: hand a function that does this "
            "to `ui.post`"
        )
        methods = ["Label.text", "State.set", "State.get", "Ui.label"]
        main = threading.get_ident()
        self.assertEqual(errors, [(f"{name}: {message}", main) for name in methods])

    def test_nothing_of_the_application_runs_there(self) -> None:
        errors: list[str] = []
        ran: list[str] = []
        kept: list[Signal[object]] = []

        class Value:
            def __eq__(self, other: object) -> bool:
                ran.append("==")
                return True

            def __repr__(self) -> str:
                ran.append("repr")
                return "Value"

        def function(*_values: object) -> str:
            ran.append("function")
            return ""

        def children() -> Iterator[Child]:
            ran.append("children")
            yield from ()

        def interface(ui: Ui) -> Iterator[None]:
            count: State[object] = ui.state(Value())
            derived = count.map(lambda value: value)
            label, column = ui.label().text("before"), ui.column()
            ui.window().child(column.child(label))
            yield

            def work() -> None:
                kept.append(count.map(function))
                kept.append(count.combine(derived, function))
                count.update(function)
                count.set(Value())
                derived.get()
                repr(count)
                label.text(Value())  # type: ignore[arg-type]
                label.text(derived)  # type: ignore[arg-type]
                column.child(Value())  # type: ignore[arg-type]
                column.children(children())
                column.insert(0, Value())  # type: ignore[arg-type]
                ui.state(Value())

            on_another_thread(work)
            yield
            yield
            # There is no value, also not later, and no further error.
            for signal in kept:
                label.text(signal.map(function))
                with self.assertRaisesRegex(Error, "there is no value"):
                    signal.get()
            yield
            self.assertEqual(described(label), 'Label text=String("before")')

        run(interface, lambda error: errors.append(str(error).split(": ")[1]))
        self.assertEqual(ran, [])
        expected = "Signal.map Signal.combine State.update State.set Signal.get "
        expected += "Label.text Label.text Column.child Column.children Column.insert "
        self.assertEqual(errors, [*expected.split(), "Ui.state"])


if __name__ == "__main__":
    unittest.main()
