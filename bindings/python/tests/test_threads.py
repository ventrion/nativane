"""Work on other threads."""

from __future__ import annotations

import threading
import unittest
import weakref
from collections.abc import Callable, Iterator

from support import ID, described, run

from nativane import App, Error, InterfaceError, RunError, Ui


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


if __name__ == "__main__":
    unittest.main()
