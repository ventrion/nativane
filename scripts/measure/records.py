"""How long a Table with 100,000 records takes in Python without a screen, for section
11 of docs/proposals/m4-controls.md: what `records.rs` next to it measures in Rust.
Prints one line for each, the median and the longest of several runs, first alone and
then next to a thread that computes all the time.

    cargo build --release -p nativane-ffi --no-default-features \
        --features "headless test-support"
    NATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.so uv run --no-project \
        --python 3.14 python scripts/measure/records.py
"""

import os
import sys
import threading
from collections.abc import Callable, Iterator
from dataclasses import dataclass, replace
from time import perf_counter
from typing import Any

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../bindings/python")
sys.path[:0] = [os.path.join(ROOT, "src"), os.path.join(ROOT, "tests")]

from support import perform, run  # noqa: E402

from nativane import App, Records, Table, Texts, Ui  # noqa: E402

COUNT = 100_000
RUNS = 15


@dataclass(frozen=True, slots=True)
class File:
    path: str
    name: str
    size: int


def file(n: int) -> File:
    # Out of order.
    size = n * 7_919 % 100_003
    return File(f"src/folder/file-{n}.rs", f"file-{n}.rs", size)


def show(ui: Ui, files: Records[File]) -> Table:
    chosen = ui.state([])
    table = ui.table().multiple(True).height(500)
    ui.window().child(
        table.child(ui.table_column().text("Name").grow(1))
        .child(ui.table_column().text("Size").width(90))
        .records(files, lambda file: [file.name, f"{file.size} kB"])
        .on_change(chosen.set)
    )
    return table


def tell(what: str, times: list[float]) -> None:
    times.sort()
    middle, longest = times[len(times) // 2] * 1e3, times[-1] * 1e3
    print(f"{what:<44} {middle:>9.3f} ms {longest:>9.3f} ms", flush=True)


def measure(
    what: str, act: Callable[[int], Any], prepare: Callable[[], Any] = lambda: None
) -> Iterator[None]:
    """`act` and all that follows from it, until the turn is over and the next one runs
    this again. `prepare` is not counted. What `act` returns begins the count."""
    times = []
    for n in range(RUNS):
        prepare()
        yield
        yield
        start = perf_counter()
        start = act(n) or start
        yield
        times.append(perf_counter() - start)
    tell(what, times)


def opening(all_files: list[File]) -> None:
    times = []
    for _ in range(RUNS):
        start = perf_counter()

        def build(ui: Ui) -> None:
            show(ui, ui.records(all_files, key=lambda file: file.path))
            # The first turn shows it and the second has what follows from that.
            ui.post(ui.post, end, ui)

        def end(ui: Ui) -> None:
            times.append(perf_counter() - start)
            ui.quit()

        App("dev.nativane.Measure").run(build)
    tell("open a window with 100,000 records", times)


def interface(ui: Ui) -> Iterator[None]:
    files = ui.records(map(file, range(COUNT)), key=lambda file: file.path)
    table = show(ui, files)
    yield

    def resize(n: int) -> None:
        files.update("src/folder/file-3.rs", lambda file: replace(file, size=n))

    def by_size(_: int = 0) -> None:
        files.sort(key=lambda file: file.size)

    def by_name(_: int = 0) -> None:
        files.sort(key=lambda file: file.name)

    def row(place: int) -> None:
        table.scroll_to(files.map(lambda files: files[place].path).get())

    def select(count: int) -> float:
        """Without the time that it takes to name them to the library, which the user
        does with one key."""
        keys = files.map(lambda files: [file.path for file in files[:count]]).get()
        perform(table, "select " + " ".join(keys))
        return perf_counter()

    def select_all(_: int = 0) -> float:
        return select(COUNT + RUNS)

    def select_one(_: int = 0) -> float:
        return select(1)

    yield from measure("change one record in view", resize)
    yield from measure(
        "insert a record at the front", lambda n: files.insert(0, file(COUNT + n))
    )
    yield from measure("sort by a number", by_size, by_name)
    yield from measure("sort by a text", by_name, by_size)
    yield from measure("scroll by three rows", lambda n: row(30 + n * 3))
    yield from measure("scroll to another place", lambda n: row(500 + n * 5_000))
    yield from measure("select all, after one", select_all, select_one)
    yield from measure("select one, after all", select_one, select_all)
    select_all()
    yield
    yield from measure("sort by a number, all selected", by_size, by_name)
    yield from measure("sort by a text, all selected", by_name, by_size)


def compute(is_over: threading.Event) -> None:
    n = 0
    while not is_over.is_set():
        for _ in range(10_000):
            n = n * 7 % 1_000_003


def main() -> None:
    all_files = [file(n) for n in range(COUNT)]
    for is_alone in (True, False):
        is_over = threading.Event()
        if not is_alone:
            print("next to a thread that computes")
            threading.Thread(target=compute, args=[is_over]).start()
        print(f"{'':<44} {'median':>12} {'longest':>12}")
        try:
            opening(all_files)
            run(interface)
        finally:
            is_over.set()


if __name__ == "__main__":
    main()
