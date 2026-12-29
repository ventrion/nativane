"""The rows of a List, which a function builds from the records. The tests of the
binding for Rust are the model: `crates/nativane/tests/list.rs`."""

from __future__ import annotations

import contextlib
import gc
import io
import threading
import unittest
import weakref
from collections.abc import Callable, Iterator
from dataclasses import dataclass, replace
from typing import Any

from support import click_child, perform, rows, run, until

from nativane import (
    App,
    Child,
    Error,
    List,
    Message,
    Records,
    Signal,
    State,
    Ui,
    Window,
)
from nativane._callbacks import held


@dataclass(frozen=True)
class Task:
    key: str
    title: str


def key_of(task: Task) -> str:
    return task.key


def title_of(task: Task) -> str:
    return task.title


def tasks_up_to(count: int) -> list[Task]:
    return [Task(str(n), f"t{n}") for n in range(count)]


def shown(list_: List) -> str:
    """The texts of the rows in view, such as `a b`, with `?` for an empty one."""
    _, _, all_rows = rows(list_).partition(" in view")
    return " ".join(row.partition("=")[2] or "?" for row in all_rows.split(", ")[1:])


class Scene:
    def __init__(self, ui: Ui, count: int) -> None:
        self.ui = ui
        # The titles for which rows were built since the last look.
        self.built: list[str] = []
        self.tasks: Records[Task] = ui.records(tasks_up_to(count), key_of)
        self.list = ui.list().row_height(20).height(100)
        self.column = ui.column().child(self.list)
        self.window: Window = ui.window().child(self.column)

    def titles(self, task: Signal[Task]) -> Child:
        self.built.append(task.get().title)
        return self.ui.label().text(task.map(title_of))


class Test(unittest.TestCase):
    def setUp(self) -> None:
        self.errors: list[Error] = []
        gc.collect()
        self.held = held()

    def tearDown(self) -> None:
        # Nothing stays of an application that has ended.
        self.assertEqual(held(), self.held)

    def run_list(self, count: int, steps: Callable[[Scene], Iterator[None]]) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            scene = Scene(ui, count)
            yield
            yield from steps(scene)

        run(interface, self.errors.append)

    def expect(self, scene: Scene, expected: str) -> Iterator[None]:
        yield from until(lambda: shown(scene.list) == expected)
        self.assertEqual(shown(scene.list), expected)

    def told(self) -> list[str]:
        """The errors since the last look, without their places."""
        told = [f"{e.receiver}.{e.method}: {e.message}" for e in self.errors]
        for error in self.errors:
            self.assertEqual(error.filename, __file__)
        self.errors.clear()
        return told


class Rows(Test):
    def test_rows_follow_their_records(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            tasks = scene.tasks
            first: list[Signal[Task]] = []

            def row(task: Signal[Task]) -> Child:
                if task.get().key == "0":
                    first.append(task)
                return scene.titles(task)

            scene.list.records(tasks, row)
            yield from self.expect(scene, "t0 t1 t2")
            scene.built.clear()
            tasks.update("1", lambda task: replace(task, title="one"))
            yield from self.expect(scene, "t0 one t2")
            tasks.put(Task("2", "two"))
            yield from self.expect(scene, "t0 one two")
            self.assertEqual(scene.built, [])
            tasks.insert(0, Task("n", "new"))
            yield from self.expect(scene, "new t0 one two")
            tasks.sort(key=title_of)
            yield from self.expect(scene, "new one t0 two")
            # A row stays with its record.
            self.assertEqual(scene.built, ["new"])
            self.assertTrue(tasks.remove("0"))
            yield from self.expect(scene, "new one two")
            # What has held on to the signal of a row keeps its last value.
            self.assertEqual(first[0].get(), Task("0", "t0"))
            tasks.set([Task("x", "ex"), Task("n", "old")])
            yield from self.expect(scene, "ex old")

        self.run_list(3, steps)
        self.assertEqual(self.told(), [])

    def test_an_object_that_was_changed_in_place_counts_as_changed(self) -> None:
        class Item:
            title = "before"

            def __eq__(self, other: object) -> bool:
                return isinstance(other, Item)

            __hash__ = None  # type: ignore[assignment]

        item = Item()

        def steps(scene: Scene) -> Iterator[None]:
            items = scene.ui.records([item], lambda _: "a")
            scene.list.records(
                items,
                lambda item: scene.ui.label().text(item.map(lambda i: i.title)),
            )
            yield from self.expect(scene, "before")
            item.title = "after"
            items.put(item)
            yield from self.expect(scene, "after")

        self.run_list(0, steps)
        self.assertEqual(self.told(), [])

    def test_a_row_may_be_any_node_and_reads_its_record(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            tasks, ui = scene.tasks, scene.ui
            toggled: list[str] = []

            def row(task: Signal[Task]) -> Child:
                if task.get().key == "1":
                    return ui.label().text(task.map(title_of))

                def toggle(_: bool) -> None:
                    toggled.append(task.get().title)
                    tasks.update(
                        task.get().key,
                        lambda task: replace(task, title=f"{task.title}!"),
                    )

                return ui.checkbox().text(task.map(title_of)).on_change(toggle)

            scene.list.records(tasks, row)
            yield from self.expect(scene, "t0 t1")
            click_child(scene.list, 0, "toggle")
            yield from self.expect(scene, "t0! t1")
            self.assertEqual(toggled, ["t0"])
            # Other rows in the place of these, which scroll to a record.
            scene.list.records(tasks, scene.titles).scroll_to("1")
            yield from self.expect(scene, "t0! t1")

        self.run_list(2, steps)
        self.assertEqual(self.told(), [])


class Lifetime(Test):
    def test_what_a_row_makes_goes_with_it(self) -> None:
        class Token:
            def use(self) -> bool:
                return True

        tokens: weakref.WeakSet[Token] = weakref.WeakSet()
        built = [0]
        functions: list[weakref.ref[object]] = []

        def token() -> Token:
            made = Token()
            tokens.add(made)
            return made

        def steps(scene: Scene) -> Iterator[None]:
            ui, tasks, list_ = scene.ui, scene.tasks, scene.list
            list_.row_height(2).height(400)

            def make() -> None:
                mine = token()

                def row(task: Signal[Task]) -> Child:
                    built[0] += 1
                    mine.use()
                    # Held by a signal of the row, by a handler, and by a signal
                    # that is made for the row and bound to nothing.
                    one, two, three = token(), token(), token()
                    title = task.map(lambda task: (one.use(), task.title)[1])
                    task.map(lambda task: (two.use(), task.key)[1])
                    return (
                        ui.button()
                        .text(title)
                        .on_click(lambda: (three.use(), task.get()))
                    )

                functions.append(weakref.ref(row))
                list_.records(tasks, row)

            make()
            next_ = 0
            while built[0] < 3_000:
                # Another part of the list each time. A turn builds some rows only.
                # Drawing a new button takes macOS 26 some milliseconds, so there are not
                # more.
                next_ = (next_ + 997) % 100_000
                self.assertNotEqual(next_, 0)
                list_.scroll_to(str(next_))
                yield
            # The one of the function, and two for each row that is there: about 200
            # in view and as many on each side. No cycle waits for the collector.
            yield from until(lambda: len(tokens) > 1)
            self.assertGreater(len(tokens), 1)
            self.assertLessEqual(len(tokens), 2_001)
            list_.records(tasks, scene.titles)
            yield from until(lambda: not tokens)
            self.assertEqual(len(tokens), 0)
            self.assertIsNone(functions[0]())
            make()
            yield from until(lambda: len(tokens) > 1)
            self.assertGreater(len(tokens), 1)
            list_.destroy()
            yield from until(lambda: not tokens)
            self.assertEqual(len(tokens), 0)
            self.assertIsNone(functions[1]())

        gc.disable()
        self.addCleanup(gc.enable)
        self.run_list(100_000, steps)
        self.assertEqual(self.told(), [])

    def test_a_row_that_holds_the_records_and_the_list_goes_with_the_app(self) -> None:
        kept: list[weakref.ref[object]] = []

        def steps(scene: Scene) -> Iterator[None]:
            tasks, list_ = scene.tasks, scene.list

            def row(task: Signal[Task]) -> Child:
                self.assertIsNotNone((tasks, list_))
                return scene.titles(task)

            kept.append(weakref.ref(row))
            list_.records(tasks, row)
            yield from self.expect(scene, "t0")

        self.run_list(1, steps)
        gc.collect()
        self.assertIsNone(kept[0]())


def of(error: Error) -> str:
    return f"{error.receiver}.{error.method}"


class TheHandler(Test):
    """When the handler for errors runs: never while a signal or a row is made, so
    that it can set states and open a Message whatever the error is."""

    def handled(
        self, fail: Callable[[Scene], None], count: int = 1
    ) -> tuple[list[str], str]:
        """Runs `fail` in an application whose handler sets a state and opens a
        Message, which is then answered. Returns what the handler was told, and what
        was printed."""
        told: list[str] = []
        scenes: list[Scene] = []
        log: list[State[str]] = []
        asked: list[Message] = []
        answered: list[bool] = []

        def handle(error: Error) -> None:
            told.append(of(error))
            ui = scenes[0].ui
            log[0].set(log[0].get() + of(error) + " ")
            if not asked:
                message = ui.message().title(str(error)).confirm("OK")
                asked.append(message.on_confirm(lambda: answered.append(True)))
                message.open(scenes[0].window)

        def interface(ui: Ui) -> Iterator[None]:
            scene = Scene(ui, count)
            scenes.append(scene)
            log.append(ui.state(""))
            scene.column.child(ui.label().text(log[0]))
            yield
            fail(scene)
            yield from until(lambda: bool(told))
            for _ in range(3):
                yield
            self.assertEqual(log[0].get(), "".join(f"{one} " for one in told))
            perform(asked[0], "answer confirm")
            yield
            self.assertEqual(answered, [True])

        with contextlib.redirect_stderr(io.StringIO()) as printed:
            run(interface, handle)
        return told, printed.getvalue()

    def test_of_a_row_function_that_raises(self) -> None:
        def fail(scene: Scene) -> None:
            def row(task: Signal[Task]) -> Child:
                raise ValueError("no row")

            scene.list.records(scene.tasks, row)

        self.assertEqual(self.handled(fail), (["List.records"], ""))

    def test_of_wrong_calls_and_an_exception_in_a_row_in_their_order(self) -> None:
        def fail(scene: Scene) -> None:
            count = scene.ui.state(0)

            def row(task: Signal[Task]) -> Child:
                count.set(1)
                scene.ui.row().gap(-1)
                raise ValueError("no row")

            scene.list.records(scene.tasks, row)

        self.assertEqual(
            self.handled(fail), (["State.set", "Row.gap", "List.records"], "")
        )

    def test_of_the_texts_of_a_table(self) -> None:
        def fail(scene: Scene) -> None:
            table = scene.ui.table().height(100)
            table.child(scene.ui.table_column().text("Title"))
            scene.column.child(table)
            table.records(scene.tasks, lambda task: [str(1 // 0)])

        self.assertEqual(self.handled(fail), (["Table.records"], ""))

    def test_of_a_value_that_a_property_does_not_take(self) -> None:
        def fail(scene: Scene) -> None:
            gap = scene.ui.state(1)
            scene.column.child(scene.ui.row().gap(gap))
            gap.set(-1)

        self.assertEqual(self.handled(fail), (["Row.gap"], ""))

    def test_of_a_computed_signal(self) -> None:
        def fail(scene: Scene) -> None:
            count = scene.ui.state(1)
            scene.column.child(scene.ui.label().text(count.map(lambda n: str(1 // n))))
            count.set(0)

        self.assertEqual(self.handled(fail), (["Signal.map"], ""))

    def test_of_too_many_rows_for_their_height(self) -> None:
        def fail(scene: Scene) -> None:
            scene.tasks.set(tasks_up_to(100_000))
            scene.list.records(scene.tasks, scene.titles)
            scene.ui.post(scene.list.row_height, 1000)

        told, printed = self.handled(fail)
        self.assertEqual((len(told), printed), (1, ""))

    def test_errors_keep_their_order(self) -> None:
        def fail(scene: Scene) -> None:
            count = scene.ui.state(0)

            def inverse(n: int) -> str:
                count.set(1)
                return "once"

            def both() -> None:
                count.map(inverse)
                scene.ui.row().gap(-1)

            button = scene.ui.button().on_click(both)
            scene.column.child(button)
            scene.ui.post(perform, button, "click")

        self.assertEqual(self.handled(fail), (["State.set", "Row.gap"], ""))

    def test_what_it_computes_itself_is_printed_and_does_not_call_it_again(
        self,
    ) -> None:
        told: list[str] = []
        scenes: list[Scene] = []
        counts: list[State[int]] = []

        def key(task: Task) -> str:
            counts[0].set(1)
            return task.key

        def handle(error: Error) -> None:
            told.append(of(error))
            scenes[0].tasks.sort(key=key)
            counts[0].map(lambda n: str(scenes[0].ui.row().gap(-1)))

        def interface(ui: Ui) -> Iterator[None]:
            scenes.append(Scene(ui, 1))
            counts.append(ui.state(0))
            yield
            ui.row().gap(-2)
            for _ in range(5):
                yield

        with contextlib.redirect_stderr(io.StringIO()) as printed:
            run(interface, handle)
        self.assertEqual(told, ["Row.gap"])
        self.assertIn("State.set", printed.getvalue())
        self.assertIn('property "gap" takes numbers >= 0, not -1', printed.getvalue())

    def test_an_error_of_the_last_turn_is_printed(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            scene = Scene(ui, 1)
            yield

            def row(task: Signal[Task]) -> Child:
                ui.quit()
                raise ValueError("too late")

            scene.list.records(scene.tasks, row)
            while True:
                yield

        told: list[Error] = []
        with contextlib.redirect_stderr(io.StringIO()) as printed:
            run(interface, told.append)
        self.assertEqual(told, [])
        self.assertIn("ValueError: too late", printed.getvalue())


class Errors(Test):
    def test_a_row_function_may_destroy_its_list(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            def row(task: Signal[Task]) -> Child:
                label = scene.titles(task)
                scene.list.destroy()
                return label

            scene.list.records(scene.tasks, row)
            yield from until(lambda: bool(self.errors))
            yield
            self.assertEqual(scene.built, ["t0"])

        self.run_list(3, steps)
        self.assertEqual(self.told(), ["List.records: the node was destroyed"])

    def test_records_are_not_given_from_a_row_of_the_list(self) -> None:
        class Token:
            pass

        made: weakref.WeakSet[Token] = weakref.WeakSet()

        def steps(scene: Scene) -> Iterator[None]:
            def row(task: Signal[Task]) -> Child:
                token = Token()
                made.add(token)

                def other(one: Signal[Task]) -> Child:
                    return scene.ui.label().text(repr(token))

                scene.list.records(scene.tasks, other)
                return scene.titles(task)

            scene.list.records(scene.tasks, row)
            yield from self.expect(scene, "t0")
            yield from until(lambda: bool(self.errors))
            (told,) = self.told()
            self.assertEqual(told.partition(":")[0], "List.records")
            gc.collect()
            # The function that was refused is gone.
            self.assertEqual(len(made), 0)

        self.run_list(1, steps)
        self.assertEqual(self.told(), [])

    def test_a_row_that_changes_something_is_refused(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            tasks, ui = scene.tasks, scene.ui
            count = ui.state(0)

            def row(task: Signal[Task]) -> Child:
                ui.state(1)
                count.set(2)
                tasks.remove("0")
                return scene.titles(task)

            scene.list.records(tasks, row)
            yield from self.expect(scene, "t0")
            # They come when the row is done.
            yield from until(lambda: len(self.errors) >= 3)
            told = self.told()
            self.assertEqual(
                [error.partition(":")[0] for error in told],
                ["Ui.state", "State.set", "Records.remove"],
            )
            self.assertEqual(count.get(), 0)
            self.assertIsNotNone(tasks.get("0"))

        self.run_list(1, steps)
        self.assertEqual(self.told(), [])

    def test_a_row_function_that_raises_leaves_the_row_empty(self) -> None:
        class Token:
            pass

        made: weakref.WeakSet[Token] = weakref.WeakSet()
        # What goes, goes at once, and not when the collector comes.
        gc.disable()
        self.addCleanup(gc.enable)

        def steps(scene: Scene) -> Iterator[None]:
            def row(task: Signal[Task]) -> Child:
                if task.get().key == "1":
                    token = Token()
                    made.add(token)
                    button = scene.ui.button().on_click(lambda: repr(token))
                    raise ValueError(f"no row for {button.node_id is not None}")
                return scene.titles(task)

            scene.list.records(scene.tasks, row)
            yield from self.expect(scene, "t0 ? t2")
            yield from until(lambda: bool(self.errors))
            (error,) = self.errors
            self.assertIsInstance(error.__cause__, ValueError)
            self.assertEqual(
                self.told(),
                ["List.records: the function has raised ValueError: no row for True"],
            )
            # What the function has made is gone, once nothing has the traceback.
            del error
            self.assertEqual(len(made), 0)
            # The List lives on.
            scene.tasks.put(Task("3", "t3"))
            yield from self.expect(scene, "t0 ? t2 t3")
            scene.tasks.update("1", lambda task: replace(task, title="one"))
            yield
            yield from self.expect(scene, "t0 ? t2 t3")

        self.run_list(3, steps)
        self.assertEqual(self.told(), [])

    def test_a_row_that_is_of_no_use_stays_empty(self) -> None:
        foreign: list[Child] = []

        def build(ui: Ui) -> None:
            foreign.append(ui.label())
            ui.window()
            ui.quit()

        App("dev.nativane.Test").run(build)

        def steps(scene: Scene) -> Iterator[None]:
            ui, tasks, list_ = scene.ui, scene.tasks, scene.list
            wrong: list[tuple[Any, str]] = [
                (lambda _: None, "the function has to return a node, not None"),
                (lambda _: "t0", "the function has to return a node, not 't0'"),
                (lambda _: foreign[0], "belong to different applications"),
                (lambda a, b: ui.label(), "takes a function with one parameter"),
            ]
            for function, message in wrong:
                list_.records(tasks, function)
                yield from self.expect(scene, "? ?")
                yield from until(lambda: len(self.errors) >= 2)
                told = self.told()
                self.assertEqual(len(told), 2)
                for error in told:
                    self.assertTrue(error.startswith("List.records: "), error)
                    self.assertIn(message, error)
            # A node that has a parent leaves it, as everywhere.
            moved = ui.label().text("moved")
            ui.window().child(moved)
            list_.records(tasks, lambda _: moved)
            yield from self.expect(scene, "? moved")

        self.run_list(2, steps)
        self.assertEqual(self.told(), [])

    def test_wrong_calls_are_errors_and_change_nothing(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            tasks, list_ = scene.tasks, scene.list
            list_.records(tasks, scene.titles)
            list_.records([1], scene.titles)  # type: ignore[arg-type]
            list_.records(tasks, "title")  # type: ignore[arg-type]
            list_.scroll_to(1)  # type: ignore[arg-type]
            told = self.told()
            self.assertEqual(len(told), 3)
            self.assertIn("List.records: takes records", told[0])
            self.assertIn("List.records: takes a function, not 'title'", told[1])
            self.assertIn("List.scroll_to: takes a key", told[2])
            yield from self.expect(scene, "t0")

        self.run_list(1, steps)

    def test_another_thread_is_told_to_post(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            scene.list.records(scene.tasks, scene.titles)

            def elsewhere() -> None:
                scene.list.records(scene.tasks, scene.titles)
                scene.list.scroll_to("0")

            thread = threading.Thread(target=elsewhere)
            thread.start()
            thread.join()
            yield from self.expect(scene, "t0")
            yield from until(lambda: len(self.errors) >= 2)

        self.run_list(1, steps)
        told = self.told()
        self.assertEqual(len(told), 2)
        for error in told:
            self.assertIn("the application belongs to another thread", error)

    def test_the_end_of_the_program_comes_out_of_run(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            def row(task: Signal[Task]) -> Child:
                raise SystemExit(3)

            scene.list.records(scene.tasks, row)
            # The application ends on its own.
            while True:
                yield

        with self.assertRaises(SystemExit) as raised:
            self.run_list(1, steps)
        self.assertEqual(raised.exception.code, 3)


if __name__ == "__main__":
    unittest.main()
