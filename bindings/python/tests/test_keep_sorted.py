"""A click on a header sorts records, and they stay sorted. The tests of the binding
for Rust are the model: crates/nativane/tests/keep_sorted.rs."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Iterator
from dataclasses import dataclass, replace

from support import click_child, described, rows, run, until

from nativane import Error, Records, Table, TableColumn, Ui


@dataclass(frozen=True)
class File:
    name: str
    size: float


def by_name(file: File) -> str:
    return file.name


def by_size(file: File) -> float:
    return file.size


class Scene:
    """A Table with a column for the name and one for the size, of `c2 a1 d1 b2`."""

    def __init__(self, ui: Ui) -> None:
        self.ui = ui
        all_of = [File("c", 2), File("a", 1), File("d", 1), File("b", 2)]
        self.files: Records[File] = ui.records(all_of, key=by_name)
        self.name = ui.table_column().text("Name")
        self.size = ui.table_column().text("Size")
        self.table = self.shows(self.name, self.size)

    def shows(self, *columns: TableColumn) -> Table:
        # As high as all rows: what a Table shows is what is in view.
        table = self.ui.table().multiple(True).height(400)
        texts = len(columns)
        table.records(self.files, lambda file: [file.name, f"{file.size:g}"][:texts])
        table.children(columns)
        self.ui.window().child(table)
        return table

    def keep(self) -> None:
        self.files.keep_sorted(self.name, key=by_name)
        self.files.keep_sorted(self.size, key=by_size)

    def shown(self, table: Table | None = None) -> str:
        """What a Table shows, such as `a1 b2`, with a `*` for what is selected."""
        _, _, all_rows = rows(table or self.table).partition(" in view")
        shown = []
        for row in all_rows.split(", ")[1:]:
            key, _, cells = row.partition("=")
            shown.append("*" * key.startswith("*") + cells.replace("|", ""))
        return " ".join(shown)

    def click(self, column: int, table: Table | None = None) -> None:
        """A click on the header of a column, by its place."""
        click_child(table or self.table, column)

    def arrows(self) -> str:
        """Those of the two columns, `^` for ascending, `v` for descending."""
        all_of = [described(column) for column in (self.name, self.size)]
        return "".join(
            "^" if "(Ascending)" in one else "v" if "(Descending)" in one else "-"
            for one in all_of
        )


class KeepSortedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.errors: list[str] = []

    def in_app(self, steps: Callable[[Scene], Iterator[None]]) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            scene = Scene(ui)
            yield
            yield from steps(scene)

        def log(error: Error) -> None:
            self.errors.append(f"{error.receiver}.{error.method}: {error.message}")

        run(interface, log)

    def test_the_first_column_sorts_and_a_click_changes_it(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            scene.keep()
            yield
            seen = [(scene.shown(), scene.arrows())]
            for column in (0, 0, 1, 1, 0):
                scene.click(column)
                yield
                seen.append((scene.shown(), scene.arrows()))
            self.assertEqual(
                seen,
                [
                    ("a1 b2 c2 d1", "^-"),
                    ("d1 c2 b2 a1", "v-"),
                    ("a1 b2 c2 d1", "^-"),
                    # Those of one size keep their order, also when reversed.
                    ("a1 d1 b2 c2", "-^"),
                    ("b2 c2 a1 d1", "-v"),
                    ("a1 b2 c2 d1", "^-"),
                ],
            )

        self.in_app(steps)
        self.assertEqual(self.errors, [])

    def expect(
        self, scene: Scene, expected: str, table: Table | None = None
    ) -> Iterator[None]:
        """Waits for what a Table shows: what is in view is known after a layout."""
        yield from until(lambda: scene.shown(table) == expected)
        self.assertEqual(scene.shown(table), expected)

    def test_the_applications_own_click_still_runs(self) -> None:
        for is_set_before in (True, False):
            seen: list[str] = []

            def steps(
                scene: Scene, before: bool = is_set_before, into: list[str] = seen
            ) -> Iterator[None]:
                def hear() -> None:
                    into.append("".join(file.name for file in scene.files.all()))

                if before:
                    scene.size.on_click(hear)
                    scene.keep()
                else:
                    scene.keep()
                    scene.size.on_click(hear)
                yield
                scene.click(1)
                yield
                scene.click(1)
                yield

            self.in_app(steps)
            # It sees the new order.
            self.assertEqual(seen, ["adbc", "bcad"], is_set_before)
        self.assertEqual(self.errors, [])

    def test_a_new_or_changed_record_goes_to_its_place(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            scene.keep()
            yield
            scene.click(1)
            scene.table.selection(["a"])
            yield
            yield from self.expect(scene, "*a1 d1 b2 c2")

            # After those that are equal to it.
            files.put(File("e", 1))
            yield from self.expect(scene, "*a1 d1 e1 b2 c2")
            # Before those equal to it, when it moves down.
            files.update("a", lambda file: replace(file, size=2))
            yield from self.expect(scene, "d1 e1 *a2 b2 c2")
            # And after them, when it moves up.
            files.put(File("c", 1))
            yield from self.expect(scene, "d1 e1 c1 *a2 b2")
            # One that may stay does.
            files.put(File("e", 2))
            files.update("e", lambda file: replace(file, size=1))
            yield from self.expect(scene, "d1 c1 e1 *a2 b2")
            files.remove("d")
            yield from self.expect(scene, "c1 e1 *a2 b2")
            files.set([File("y", 3), File("x", 1), File("z", 1)])
            yield from self.expect(scene, "x1 z1 y3")
            # The order is theirs: nothing else gives them another.
            files.sort(key=by_name)
            files.insert(0, File("w", 9))
            yield
            self.assertEqual(scene.shown(), "x1 z1 y3")

        self.in_app(steps)
        message = (
            "these records are kept sorted: put gives a record its place, and a "
            "click on a column sorts them"
        )
        self.assertEqual(
            self.errors, [f"Records.sort: {message}", f"Records.insert: {message}"]
        )

    def test_other_tables_and_columns(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            other = scene.ui.table_column().text("Name")
            second = scene.shows(other)
            scene.keep()
            files.keep_sorted(other, key=by_name)
            # A window that is made now has its controls a turn later.
            yield
            yield
            scene.click(0, second)
            scene.click(0, second)
            yield
            yield from self.expect(scene, "d1 c2 b2 a1")
            yield from self.expect(scene, "d c b a", second)
            self.assertEqual(scene.arrows(), "--")
            # Named again, a column has the new order, and keeps its direction.
            files.keep_sorted(other, key=by_size)
            yield
            yield from self.expect(scene, "c2 b2 d1 a1")
            # A column sorts the records that named it last.
            others = scene.ui.records([File("y", 1), File("x", 2)], key=by_name)
            others.keep_sorted(scene.name, key=by_name)
            yield
            self.assertEqual(scene.arrows(), "^-")
            scene.click(0)
            yield
            self.assertEqual([file.name for file in others.all()], ["y", "x"])
            yield from self.expect(scene, "c2 b2 d1 a1")
            # Without its column the order stays.
            second.destroy()
            files.put(File("aa", 7))
            yield
            yield from self.expect(scene, "aa7 c2 b2 d1 a1")
            files.keep_sorted(other, key=by_name)
            yield
            yield from self.expect(scene, "aa7 c2 b2 d1 a1")

        self.in_app(steps)
        self.assertEqual(len(self.errors), 1, self.errors)
        self.assertTrue(self.errors[0].startswith("Records.keep_sorted: "))

    def test_keys_that_cannot_be_compared(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            # A NaN is neither smaller nor larger.
            files.put(File("n", float("nan")))
            scene.keep()
            yield
            scene.click(1)
            files.put(File("e", 3))
            files.put(File("n", 0))
            files.put(File("n", float("nan")))
            yield
            scene.click(1)
            yield
            self.assertEqual(sorted(f.name for f in files.all()), list("abcden"))
            # A key that cannot be compared leaves the method, and nothing changes.
            before = files.all()
            for change in (
                lambda: files.put(File("f", None)),  # type: ignore[arg-type]
                lambda: files.keep_sorted(scene.size, key=lambda file: None),  # type: ignore[arg-type, return-value]
            ):
                with self.assertRaises(TypeError):
                    change()  # type: ignore[no-untyped-call]
                self.assertEqual(files.all(), before)

        self.in_app(steps)
        self.assertEqual(self.errors, [])

    def test_a_click_whose_order_fails_changes_nothing(self) -> None:
        heard: list[int] = []

        def steps(scene: Scene) -> Iterator[None]:
            fails = [False]

            def size(file: File) -> float:
                if fails[0]:
                    raise ValueError("no size")
                return file.size

            scene.files.keep_sorted(scene.name, key=by_name)
            scene.files.keep_sorted(scene.size, key=size)
            scene.size.on_click(lambda: heard.append(1))
            yield
            fails[0] = True
            scene.click(1)
            yield
            self.assertEqual((scene.shown(), scene.arrows()), ("a1 b2 c2 d1", "^-"))

        self.in_app(steps)
        self.assertEqual(heard, [1])
        self.assertEqual(len(self.errors), 1, self.errors)
        self.assertTrue(self.errors[0].startswith("Records.keep_sorted: "))

    def test_a_wrong_call_is_an_error(self) -> None:
        def steps(scene: Scene) -> Iterator[None]:
            files = scene.files
            files.keep_sorted(scene.table, key=by_name)  # type: ignore[arg-type]
            files.keep_sorted(scene.name, key=3)  # type: ignore[arg-type]

            def keeps(file: File) -> str:
                files.keep_sorted(scene.size, key=by_size)
                return file.name

            files.keep_sorted(scene.name, key=keeps)
            yield
            files.sort(key=by_name)

        self.in_app(steps)
        methods = [error.partition(":")[0] for error in self.errors]
        self.assertEqual(set(methods[:-1]), {"Records.keep_sorted"}, self.errors)
        self.assertEqual(methods[-1], "Records.sort")


if __name__ == "__main__":
    unittest.main()
