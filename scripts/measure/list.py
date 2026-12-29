"""How long a List with 100,000 records takes after a jump in Python without a screen,
for section 11 of docs/proposals/m4-controls.md: what `list.rs` next to it measures in
Rust, with the same rows of a check box, a Label and a Button, which are four nodes
with their Row.

    cargo build --release -p nativane-ffi --no-default-features \
        --features "headless test-support"
    NATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.so uv run --no-project \
        --python 3.14 python scripts/measure/list.py
"""

import os
import sys
from collections.abc import Iterator
from dataclasses import dataclass, replace
from time import perf_counter

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../bindings/python")
sys.path[:0] = [os.path.join(ROOT, "src"), os.path.join(ROOT, "tests")]

from support import run  # noqa: E402

from nativane import Align, Child, Signal, Ui  # noqa: E402

COUNT = 100_000
HEIGHT = 24
RUNS = 15


@dataclass(frozen=True, slots=True)
class Task:
    key: str
    title: str
    done: bool


def task(n: int) -> Task:
    return Task(str(n), f"Task number {n}", n % 3 == 0)


def measure(in_view: int) -> None:
    built = 0

    def interface(ui: Ui) -> Iterator[None]:
        tasks = ui.records(map(task, range(COUNT)), key=lambda task: task.key)

        def row(item: Signal[Task]) -> Child:
            nonlocal built
            built += 1

            def toggle(done: bool) -> None:
                tasks.update(item.get().key, lambda task: replace(task, done=done))

            done = (
                ui.checkbox()
                .text(item.map(lambda task: task.title))
                .checked(item.map(lambda task: task.done))
                .on_change(toggle)
                .grow(1)
            )
            return (
                ui.row()
                .gap(8)
                .align(Align.CENTER)
                .child(done)
                .child(ui.label().text("Today"))
                .child(ui.button().text("Delete").on_click(lambda: None))
            )

        list_ = ui.list().grow(1).row_height(HEIGHT)
        list_.records(tasks, row)
        (
            ui.window()
            .width(800)
            .height(in_view * HEIGHT)
            .child(ui.column().align(Align.STRETCH).child(list_))
        )

        def settle() -> Iterator[None]:
            """Turns until one builds nothing."""
            before = -1
            while before != built:
                before = built
                yield
                yield

        yield from settle()
        list_.scroll_to("50000")
        yield from settle()

        all_times, longest_turns, most, rows = [], [], 0, 0
        for n in range(RUNS):
            first, turns, longest = built, 0, 0.0
            start = last = end = perf_counter()
            list_.scroll_to(str((n * 7_919 + 3_000) % 90_000))
            quiet = 0
            # Two turns without a row, as one only shows where the view is.
            while quiet < 2:
                before = built
                yield
                now = perf_counter()
                if built == before:
                    quiet += 1
                else:
                    quiet, turns, end = 0, turns + 1, now
                    longest = max(longest, now - last)
                last = now
            all_times.append(end - start)
            longest_turns.append(longest)
            most, rows = max(most, turns), max(rows, built - first)

        all_times.sort()
        longest_turns.sort()
        middle = RUNS // 2
        print(
            f"{in_view} in view, a jump: at most {rows} rows in {most} turns, the "
            f"longest {longest_turns[middle] * 1e3:.1f} (at most "
            f"{longest_turns[-1] * 1e3:.1f}), all {all_times[middle] * 1e3:.1f} (at "
            f"most {all_times[-1] * 1e3:.1f}) ms"
        )

    run(interface)


def main() -> None:
    for in_view in (15, 40):
        measure(in_view)


if __name__ == "__main__":
    main()
