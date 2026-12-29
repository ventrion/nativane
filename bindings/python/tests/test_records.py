"""Records and the Table that shows them. The tests of the binding for Rust are the
model: `crates/nativane/tests/records.rs`."""

from __future__ import annotations

import ctypes
import gc
import random
import threading
import unittest
import weakref
from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass, replace
from functools import partial
from typing import Any

from support import perform, rows, run, until

from nativane import (
    App,
    Error,
    InterfaceError,
    Records,
    Signal,
    State,
    Table,
    Texts,
    Ui,
)
from nativane._callbacks import held, read_texts


@dataclass(frozen=True)
class File:
    name: str
    size: int


def by_name(file: File) -> str:
    return file.name


def by_size(file: File) -> int:
    return file.size


def resized(file: File, size: int) -> File:
    return File(file.name, size)


class Scene:
    """An application with a Table of files, `a` to `d`."""

    def __init__(self, ui: Ui) -> None:
        self.ui = ui
        # The names for which texts were made since the last look.
        self.asked: list[str] = []
        self.files = ui.records([File(n, 4 - i) for i, n in enumerate("abcd")], by_name)
        self.table = self.shows(self.files, self.texts, 2)

    def shows(
        self, records: Records[Any], row: Callable[[Any], Texts], columns: int
    ) -> Table:
        """A Table in a window of its own."""
        table = self.ui.table().multiple(True).records(records, row)
        table.children(self.ui.table_column() for _ in range(columns))
        self.ui.window().child(table)
        return table

    def texts(self, file: File) -> list[str]:
        self.asked.append(file.name)
        return [file.name, str(file.size)]

    def shown(self, table: Table | None = None) -> str:
        """What a Table shows, such as `a4 b3`, with a `*` for what is selected."""
        _, _, all_rows = rows(table or self.table).partition(" in view")
        shown = []
        for row in all_rows.split(", ")[1:]:
            key, _, cells = row.partition("=")
            shown.append("*" * key.startswith("*") + cells.replace("|", ""))
        return " ".join(shown)


class Test(unittest.TestCase):
    def setUp(self) -> None:
        self.errors: list[Error] = []

    def run_scene(self, steps: Callable[[Scene], Iterator[None]]) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            scene = Scene(ui)
            yield
            # What is in view is known with the first layout.
            yield
            scene.asked.clear()
            yield from steps(scene)

        run(interface, self.errors.append)

    def expect(
        self, scene: Scene, expected: str, table: Table | None = None
    ) -> Iterator[None]:
        """Compares what a Table shows, in a later turn if it is not there yet."""
        yield from until(lambda: scene.shown(table) == expected)
        self.assertEqual(scene.shown(table), expected)

    def told(self) -> list[str]:
        """The errors since the last look, without their places."""
        told = [f"{e.receiver}.{e.method}: {e.message}" for e in self.errors]
        for error in self.errors:
            self.assertEqual(error.filename, __file__)
        self.errors.clear()
        return told


class Changes(Test):
    def test_every_change_reaches_the_table(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            yield from self.expect(scene, "a4 b3 c2 d1")
            files.put(File("e", 9))
            yield
            yield from self.expect(scene, "a4 b3 c2 d1 e9")
            files.put(File("b", 7))
            yield
            yield from self.expect(scene, "a4 b7 c2 d1 e9")
            files.insert(0, File("z", 5))
            files.insert(6, File("y", 5))
            yield
            yield from self.expect(scene, "z5 a4 b7 c2 d1 e9 y5")
            self.assertTrue(files.remove("b"))
            yield
            yield from self.expect(scene, "z5 a4 c2 d1 e9 y5")
            files.sort(key=by_size)
            yield
            yield from self.expect(scene, "d1 c2 a4 z5 y5 e9")
            files.sort(key=by_size, reverse=True)
            yield
            # Equal ones keep their order.
            yield from self.expect(scene, "e9 z5 y5 a4 c2 d1")
            # Each is still found by its key.
            for name in "dcazye":
                bigger = files.update(name, lambda f: replace(f, size=f.size + 10))
                self.assertTrue(bigger)
                file = files.get(name)
                assert file is not None
                self.assertEqual(file.name, name)
            yield
            yield from self.expect(scene, "e19 z15 y15 a14 c12 d11")
            files.set(iter([File("x", 1), File("a", 2)]))
            yield
            yield from self.expect(scene, "x1 a2")
            self.assertEqual(files.get("a"), File("a", 2))
            self.assertIsNone(files.get("b"))
            listed = files.all()
            self.assertEqual(listed, [File("x", 1), File("a", 2)])
            listed.clear()
            self.assertEqual(len(files.all()), 2)

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_one_change_asks_for_one_row_and_none_for_nothing(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            files.update("c", lambda file: replace(file, size=5))
            files.put(File("d", 5))
            yield
            yield from self.expect(scene, "a4 b3 c5 d5")
            self.assertEqual("".join(scene.asked), "cd")
            scene.asked.clear()

            def never(file: File) -> File:
                raise AssertionError

            self.assertFalse(files.update("missing", never))
            self.assertFalse(files.remove("missing"))
            # They are in this order.
            files.sort(key=by_name)
            yield
            self.assertEqual(scene.asked, [])

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_a_signal_follows_the_records(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files, runs = scene.files, []

            def sizes_of(files: Sequence[File]) -> list[int]:
                runs.append(len(files))
                self.assertEqual(files[0], next(iter(files)))
                self.assertEqual(files[1:], list(files)[1:])
                return [file.size for file in files]

            sizes = files.map(sizes_of)
            self.assertEqual(sizes.get(), [4, 3, 2, 1])
            files.sort(key=by_size)
            files.update("a", lambda file: replace(file, size=0))
            self.assertEqual(sizes.get(), [1, 2, 3, 0])
            self.assertEqual(len(runs), 2)
            label = scene.ui.label().text(files.map(lambda files: f"{len(files)}"))
            files.put(File("e", 1))
            self.assertIsNotNone(label.node_id)
            everything: Signal[list[File]] = files.map(list)
            self.assertEqual(everything.get()[-1], File("e", 1))
            yield

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_several_tables_until_they_get_others_or_go(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            second = scene.shows(files, lambda file: [file.name.upper()], 1)
            yield
            yield
            yield from self.expect(scene, "A B C D", second)
            files.remove("a")
            yield
            yield from self.expect(scene, "B C D", second)
            yield from self.expect(scene, "b3 c2 d1")

            others = scene.ui.records([1, 2], str)
            scene.table.records(others, lambda n: (f"{n}", "!"))
            yield
            yield from self.expect(scene, "1! 2!")
            # Neither changes what the other one has.
            files.set([])
            yield
            yield from self.expect(scene, "1! 2!")
            yield from self.expect(scene, "", second)
            others.put(3)
            yield
            yield from self.expect(scene, "1! 2! 3!")
            second.destroy()
            files.put(File("e", 1))
            yield

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_a_change_may_change_the_records_itself(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files

            def change(file: File) -> File:
                files.remove("a")
                files.insert(0, File("z", 0))
                files.insert(0, File("y", 0))
                return replace(file, size=8)

            self.assertTrue(files.update("b", change))
            yield
            yield from self.expect(scene, "y0 z0 b8 c2 d1")

            def remove(file: File) -> File:
                files.remove(file.name)
                return replace(file, size=8)

            # It was there.
            self.assertTrue(files.update("c", remove))
            yield
            yield from self.expect(scene, "y0 z0 b8 d1")

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_a_record_that_goes_may_change_the_records(self) -> None:
        class Item:
            """Runs `then` when nothing holds it any more."""

            def __init__(self, key: str) -> None:
                self.key = key
                self.then: Callable[[], object] | None = None

            def __del__(self) -> None:
                if self.then is not None:
                    self.then()

        def steps(scene: Scene) -> Iterator[None]:
            items = scene.ui.records(map(Item, "abcd"), lambda item: item.key)
            table = scene.shows(items, lambda item: [item.key], 1)
            keys = items.map(lambda items: "".join(item.key for item in items))

            def when_gone(key: str, then: Callable[[], object]) -> None:
                item = items.get(key)
                assert item is not None
                item.then = then

            def check(expected: str) -> Iterator[None]:
                yield from self.expect(scene, " ".join(expected), table)
                self.assertEqual(keys.get(), expected)
                for key in expected:
                    item = items.get(key)
                    assert item is not None
                    self.assertEqual(item.key, key)

            yield
            yield
            when_gone("a", lambda: items.remove("b"))
            items.remove("a")
            yield
            yield from check("cd")
            when_gone("d", lambda: items.remove("c"))
            items.put(Item("d"))
            yield
            yield from check("d")
            when_gone("d", lambda: items.insert(0, Item("e")))
            self.assertTrue(items.update("d", lambda item: Item("d")))
            yield
            yield from check("ed")
            when_gone("e", lambda: items.remove("y"))
            items.set([Item("x"), Item("y"), Item("z")])
            yield
            yield from check("xz")

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_the_selection_goes_with_the_record(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            chosen: State[Texts] = scene.ui.state(["b"])
            submitted: list[object] = []
            scene.table.selection(chosen).on_change(chosen.set)
            scene.table.on_submit(lambda: submitted.append(chosen.get()))
            scene.files.sort(key=by_size)
            yield
            yield from self.expect(scene, "d1 c2 *b3 a4")
            # Without a rest between the change and the user.
            scene.files.put(File("ä", 9))
            yield
            perform(scene.table, "select a d")
            yield
            self.assertEqual(chosen.get(), ["d", "a"])
            perform(scene.table, "submit")
            yield
            chosen.set(["ä", "gone"])
            yield
            yield
            self.assertEqual(submitted, [["d", "a"]])
            yield from self.expect(scene, "d1 c2 b3 a4 *ä9")

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_keys_with_a_nul_are_found(self) -> None:
        # The functions for tests that act as the user cannot name one.
        keys = [b"a\0b", b"a", b"", "ä\0".encode()]
        for given in (keys, keys[1:3], []):
            pointers = (ctypes.c_char_p * len(given))(*given)
            starts = ctypes.cast(pointers, ctypes.POINTER(ctypes.c_void_p))
            lengths = (ctypes.c_size_t * len(given))(*map(len, given))
            self.assertEqual(read_texts(starts, lengths, len(given)), given)

    def test_a_new_record_is_scrolled_to(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            scene.files.set(File(str(n), n) for n in range(200))
            scene.files.put(File("last", 0))
            scene.table.scroll_to("last")
            yield from until(lambda: scene.shown().endswith("last0"))
            self.assertTrue(scene.shown().endswith("last0"), rows(scene.table))

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_any_changes_give_what_a_plain_list_gives(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files, choice = scene.files, random.Random(7)
            plain: list[File] = []
            files.set([])
            for turn in range(400):
                key, size = str(choice.randrange(8)), choice.randrange(4)
                names = [file.name for file in plain]
                place = names.index(key) if key in names else None
                match choice.randrange(7):
                    case 0 | 1:
                        files.put(File(key, size))
                        at = len(plain) if place is None else place
                        plain[at : at + 1] = [File(key, size)]
                    case 2:
                        index = choice.randrange(len(plain) + 1)
                        files.insert(index, File(key, size))
                        if place is None:
                            plain.insert(index, File(key, size))
                    case 3:
                        bigger = files.update(key, partial(resized, size=size))
                        self.assertEqual(bigger, place is not None)
                        if place is not None:
                            plain[place] = File(key, size)
                    case 4:
                        self.assertEqual(files.remove(key), place is not None)
                        if place is not None:
                            del plain[place]
                    case 5:
                        is_reverse = choice.randrange(2) == 0
                        files.sort(key=by_size, reverse=is_reverse)
                        plain.sort(key=by_size, reverse=is_reverse)
                    case 6:
                        yield
                if turn % 3 == 0:
                    for key in map(str, range(8)):
                        found = [file for file in plain if file.name == key]
                        self.assertEqual(files.get(key), found[0] if found else None)
                self.assertEqual(files.map(list).get(), plain)
            yield
            yield
            expected = " ".join(f"{file.name}{file.size}" for file in plain)
            yield from self.expect(scene, expected)

        self.run_scene(steps)
        # Those that were there.
        self.assertEqual({error.method for error in self.errors}, {"insert"})


class Mistakes(Test):
    def test_a_wrong_call_is_an_error_and_changes_nothing(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files, wrong = scene.files, File("x", 1)
            files.insert(0, File("b", 1))
            files.insert(5, File("e", 1))
            files.insert(-1, File("e", 1))
            files.set([wrong, File("y", 1), File("x", 2)])
            self.assertTrue(files.update("a", lambda file: replace(file, name="b")))
            files.put(File("", 1))
            files.insert(0, File("", 1))
            files.set([wrong, File("", 1)])
            files.put(File(5, 1))  # type: ignore[arg-type]
            files.put(File("\ud800", 1))
            files.set(5)  # type: ignore[arg-type]
            files.set("ab")  # type: ignore[arg-type]
            files.update("a", lambda file: None)  # type: ignore[arg-type, return-value]
            for records in (scene.ui.records([1, 1], str), scene.ui.records("a", str)):
                self.assertEqual(records.map(len).get(), 0)
            yield
            yield from self.expect(scene, "a4 b3 c2 d1")
            self.assertEqual(scene.asked, [])

        self.run_scene(steps)
        self.assertEqual(
            self.told(),
            [
                'Records.insert: two records have the key "b"',
                "Records.insert: there is no record 5, counted from 0, among 4",
                "Records.insert: takes a position counted from 0, not -1",
                'Records.set: two records have the key "x"',
                'Records.update: the key of a record cannot change from "a" to "b", '
                "put another record in",
                "Records.put: the key of a record cannot be empty",
                "Records.insert: the key of a record cannot be empty",
                "Records.set: the key of a record cannot be empty",
                "Records.put: the key of a record has to be a str, not 5",
                "Records.put: the key of a record has to be a str without halves of "
                "surrogate pairs such as '\\ud800' at 0, not '\\ud800'",
                "Records.set: takes several records, in a list for example, not 5",
                "Records.set: takes several records, in a list for example, not 'ab'",
                "Records.update: the function has returned None, not the new record",
                'Ui.records: two records have the key "1"',
                "Ui.records: takes several records, in a list for example, not 'a'",
            ],
        )

    def test_what_only_computes_changes_nothing(self) -> None:
        refused = (
            "nothing can be changed while a signal, a text of a row or an order is "
            "computed"
        )

        def steps(scene: Scene) -> Iterator[None]:
            files, state = scene.files, scene.ui.state(0)

            def order(file: File) -> int:
                # Reading is allowed.
                if files.get("b") is file:
                    self.assertFalse(files.remove("a"))
                    state.set(1)
                return file.size

            files.sort(key=order)
            yield
            yield from self.expect(scene, "d1 c2 b3 a4")
            yield
            self.assertEqual(state.get(), 0)
            self.assertEqual(
                self.told(), [f"Records.remove: {refused}", f"State.set: {refused}"]
            )

            def row(file: File) -> list[str]:
                files.set([])
                return [file.name, ""]

            scene.table.records(files, row)
            yield
            yield from self.expect(scene, "d c b a")
            yield
            self.assertEqual(self.told(), [f"Records.set: {refused}"] * 4)

            def count(all_files: Sequence[File]) -> int:
                files.sort(key=by_name)
                return len(all_files)

            self.assertEqual(files.map(count).get(), 4)

            def key(n: int) -> str:
                files.set([])
                return str(n)

            self.assertEqual(scene.ui.records([1], key).get("1"), 1)
            yield
            yield
            self.assertEqual(
                self.told(), [f"Records.sort: {refused}", f"Records.set: {refused}"]
            )

        self.run_scene(steps)

    def test_a_record_that_was_replaced_meanwhile(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files

            def while_changed(change: Callable[[], object]) -> Callable[[File], File]:
                def update(file: File) -> File:
                    change()
                    return replace(file, size=file.size + 1)

                return update

            def change_again() -> None:
                files.update("a", lambda file: replace(file, size=99))

            files.update("a", while_changed(change_again))
            files.update("b", while_changed(lambda: files.put(File("b", 98))))
            every = [File("a", 99), File("b", 98), File("c", 97), File("d", 1)]
            files.update("c", while_changed(lambda: files.set(every)))

            def put_another() -> None:
                files.remove("d")
                files.put(File("d", 96))

            files.update("d", while_changed(put_another))
            yield
            yield from self.expect(scene, "a99 b98 c97 d96")
            self.assertEqual(
                self.told(),
                [
                    f'Records.update: the record "{key}" was replaced while `update` '
                    "changed it: make all of the change in one `update`"
                    for key in "abcd"
                ],
            )

            # What moves a record or changes another one replaces nothing.
            def change_others() -> None:
                files.put(File("b", 1))
                files.sort(key=by_size)

            files.update("a", while_changed(change_others))
            yield
            yield from self.expect(scene, "b1 d96 c97 a100")

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_a_row_that_fails_stays_empty(self) -> None:
        answers: dict[str, Any] = {}

        def row(file: File) -> list[str]:
            answer = answers.get(file.name, [file.name, "!"])
            if isinstance(answer, Exception):
                raise answer
            return answer  # type: ignore[no-any-return]

        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            scene.table.records(files, row)
            yield
            yield from self.expect(scene, "a! b! c! d!")
            for number, answer in enumerate(
                [ValueError("no"), ["b"], ["b", "!", "!"], "b!", None, ["b", 5]]
            ):
                answers["b"] = answer
                files.put(File("b", number))
                yield
                yield from self.expect(scene, "a!  c! d!")
                yield
            # One that fails leaves all empty that are asked for with it.
            scene.table.records(files, row)
            yield
            yield
            yield from self.expect(scene, "   ")
            answers.clear()
            files.sort(key=by_size)
            yield
            yield from self.expect(scene, "d! c! a! b!")

        self.run_scene(steps)
        cause = self.errors[0].__cause__
        self.assertIsInstance(cause, ValueError)
        wrong = "Table.records: the function has to return"
        a_list = f"{wrong} a list of str, not"
        each = f"{wrong} a text for each column, of which there are 2, not"
        self.assertEqual(
            self.told(),
            [
                "Table.records: the function has raised ValueError: no",
                f'{each} 1 as for the record "b"',
                f'{each} 3 as for the record "b"',
                f"{a_list} 'b!', as for the record \"b\"",
                f'{a_list} None, as for the record "b"',
                f"{wrong} a list, each a str, which number 1, counted from 0, is not, "
                "not ['b', 5], as for the record \"b\"",
                f"{wrong} a list, each a str, which number 1, counted from 0, is not, "
                "not ['b', 5], as for the record \"b\"",
            ],
        )

    def test_what_a_function_raises_leaves_the_method(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files

            def fail(_: object) -> Any:
                raise ZeroDivisionError

            for call in (
                lambda: files.update("a", fail),
                lambda: files.sort(key=fail),
                lambda: scene.ui.records([1], fail),
                lambda: files.map(fail),
                lambda: files.set(fail(n) for n in "ab"),
            ):
                with self.assertRaises(ZeroDivisionError):
                    call()
            with self.assertRaises(AttributeError):
                files.put(5)  # type: ignore[arg-type]
            # And nothing is left over from it.
            files.update("a", lambda file: replace(file, size=9))
            files.put(File("a", 8))
            self.assertEqual(files.get("a"), File("a", 8))
            with self.assertRaises(TypeError):
                files.sort(key=lambda file: file)  # type: ignore[arg-type, return-value]
            with self.assertRaisesRegex(TypeError, "neither true nor false"):
                bool(files)
            yield
            yield from self.expect(scene, "a8 b3 c2 d1")

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_the_exit_of_a_program_in_a_row(self) -> None:
        def leave(_: int) -> list[str]:
            raise SystemExit(3)

        def build(ui: Ui) -> None:
            table = ui.table().child(ui.table_column())
            ui.window().child(table.records(ui.records([1], str), leave))

        with self.assertRaises(SystemExit) as raised:
            App("dev.nativane.Test").run(build)
        self.assertEqual(raised.exception.code, 3)

    def test_records_of_another_application(self) -> None:
        kept: list[Records[int]] = []

        def build(ui: Ui) -> None:
            kept.append(ui.records([1, 2], str))
            table = ui.table().child(ui.table_column())
            table.records(kept[0], lambda n: [str(n)])
            ui.window().child(table)
            ui.quit()

        App("dev.nativane.Test").run(build)
        # After the end they can be read, and no longer be changed.
        records = kept[0]
        self.assertEqual((records.get("2"), repr(records)), (2, "<Records 2>"))
        self.assertEqual(records.all(), [1, 2])
        with self.assertRaises(InterfaceError) as raised:
            App("dev.nativane.Test").run(build)
        (error,) = raised.exception.exceptions
        self.assertIn("belong to different applications", str(error))


class Threads(Test):
    def test_another_thread_is_told_to_post(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files

            def work() -> None:
                files.put(File("e", 1))
                files.insert(0, File("e", 1))
                files.set([])
                files.sort(key=by_size)
                self.assertFalse(files.remove("a"))
                self.assertFalse(files.update("a", lambda file: file))
                self.assertIsNone(files.get("a"))
                self.assertEqual(files.all(), [])
                files.map(len)
                scene.ui.records([1], str)
                scene.table.records(files, scene.texts)
                scene.table.scroll_to("a")
                scene.ui.post(files.put, File("f", 1))

            thread = threading.Thread(target=work)
            thread.start()
            thread.join()
            yield
            yield
            yield from self.expect(scene, "a4 b3 c2 d1 f1")

        self.run_scene(steps)
        self.assertEqual(len(self.errors), 12)
        for told in self.told():
            self.assertIn("the application belongs to another thread", told)


class Thing:
    def __init__(self) -> None:
        self.others: list[object] = [self]


class Lifetime(Test):
    def setUp(self) -> None:
        super().setUp()
        gc.collect()
        self.held = held()

    def tearDown(self) -> None:
        self.assertEqual(held(), self.held)

    def test_records_that_go_are_freed_at_once(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            class Item:
                def __init__(self, key: str) -> None:
                    self.key = key

            items = [Item(key) for key in "abc"]
            gone = [weakref.ref(item) for item in items]
            records = scene.ui.records(items, lambda item: item.key)
            items.clear()
            table = scene.shows(records, lambda item: [item.key], 1)
            yield
            yield
            records.remove("a")
            records.update("b", lambda item: Item("b"))
            self.assertEqual([item() is None for item in gone], [True, True, False])
            records.set([])
            self.assertIsNone(gone[2]())
            self.assertIsNotNone(table.node_id)

        gc.disable()
        self.addCleanup(gc.enable)
        self.run_scene(steps)

    def test_a_table_keeps_its_records_and_function_until_it_goes(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            def make(ends: Callable[[Table], object]) -> weakref.ref[Thing]:
                thing = Thing()
                thing.others.clear()
                records = scene.ui.records([1], str)

                def row(n: int) -> list[str]:
                    # Holds the records, their function and the Table.
                    return [str((records.get("1"), thing and n, table.node_id))]

                table = scene.shows(records, row, 1)
                ends(table)
                return weakref.ref(thing)

            others = scene.ui.records([2], str)
            stays = make(lambda table: None)
            goes = make(Table.destroy)
            replaced = make(lambda table: table.records(others, lambda n: [str(n)]))
            yield
            gc.collect()
            yield
            self.assertIsNotNone(stays())
            self.assertIsNone(goes())
            self.assertIsNone(replaced())

        self.run_scene(steps)
        self.assertEqual(self.told(), [])

    def test_a_cycle_with_records_is_collected(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            before = held()

            def make() -> weakref.ref[Thing]:
                # The records hold a thing that holds them.
                thing = Thing()
                thing.others.append(scene.ui.records([thing], lambda _: "a"))
                # And one that holds a signal of theirs.
                other = Thing()
                records = scene.ui.records([1], lambda _: "a")
                other.others += [records, records.map(len)]
                return weakref.ref(thing)

            gone = make()
            self.assertEqual(held(), before + 1)
            thread = threading.Thread(target=gc.collect)
            thread.start()
            thread.join()
            yield
            yield
            self.assertIsNone(gone())
            self.assertEqual(held(), before)

        self.run_scene(steps)


if __name__ == "__main__":
    unittest.main()
