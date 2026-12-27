import bisect
import itertools
import re
import threading
import time
from dataclasses import dataclass, replace

from nativane import Align, App, Row, State, Ui

AMOUNT = re.compile(r"([0-9]+)(?:\.([0-9]{1,2}))?")


@dataclass(frozen=True)
class Expense:
    what: str
    cents: int
    shared: bool


def parse_cents(text: str) -> int | None:
    match = AMOUNT.fullmatch(text.strip())
    if match is None:
        return None
    whole, fraction = match.group(1), match.group(2) or ""
    cents = int(whole) * 100 + int(fraction.ljust(2, "0"))
    return cents if cents > 0 else None


def money(cents: int) -> str:
    return f"{cents // 100}.{cents % 100:02d}"


def dollars_text(state: int | str | None, cents: int) -> str:
    if state == "fetching":
        return "Fetching the rate ..."
    if state is None:
        return ""
    # The rate is in hundredths; half a cent rounds up.
    return f"{money((cents * state + 50) // 100)} USD"


def build(ui: Ui) -> None:
    what = ui.state("")
    amount = ui.state("")
    expenses: State[dict[int, Expense]] = ui.state({})
    people = ui.state(2)
    undo_count = ui.state(0)
    armed = ui.state(False)
    rate: State[int | None] = ui.state(None)
    fetching = ui.state(False)

    numbers = itertools.count(1)
    shown: list[int] = []
    deleted: list[tuple[int, Expense, Row]] = []

    total = expenses.map(lambda d: sum(e.cents for e in d.values()))
    shared_total = expenses.map(lambda d: sum(e.cents for e in d.values() if e.shared))
    count = expenses.map(len)
    # Half a cent rounds up: floor(shared / people + 1/2).
    each = shared_total.combine(people, lambda s, p: (2 * s + p) // (2 * p))
    can_add = what.combine(
        amount, lambda w, a: w.strip() != "" and parse_cents(a) is not None
    )
    dollars = fetching.combine(rate, lambda f, r: "fetching" if f else r).combine(
        total, dollars_text
    )

    rows = ui.column().id("list").gap(4).align(Align.STRETCH)
    window = ui.window().id("main").title("Trip expenses")

    def make_row(number: int, entry: Expense) -> Row:
        row = ui.row().id(f"row-{number}").gap(8).align(Align.CENTER)

        def set_shared(checked: bool) -> None:
            expenses.update(
                lambda d: {**d, number: replace(d[number], shared=checked)}
            )

        def delete() -> None:
            current = expenses.get()[number]
            expenses.update(lambda d: {k: v for k, v in d.items() if k != number})
            shown.remove(number)
            deleted.append((number, current, row))
            row.detach()
            undo_count.update(lambda c: c + 1)
            armed.set(False)

        return (
            row.child(
                ui.label()
                .id(f"text-{number}")
                .grow(1)
                .text(f"{entry.what}: {money(entry.cents)}")
            )
            .child(
                ui.checkbox()
                .id(f"shared-{number}")
                .text("Shared")
                .checked(entry.shared)
                .on_change(set_shared)
            )
            .child(
                ui.button().id(f"delete-{number}").text("Delete").on_click(delete)
            )
        )

    def add() -> None:
        cents = parse_cents(amount.get())
        name = what.get().strip()
        if name == "" or cents is None:
            return
        number = next(numbers)
        entry = Expense(name, cents, True)
        expenses.update(lambda d: {**d, number: entry})
        shown.append(number)
        rows.child(make_row(number, entry))
        what.set("")
        amount.set("")
        armed.set(False)
        what_input.focus()

    def undo() -> None:
        if not deleted:
            return
        number, entry, row = deleted.pop()
        index = bisect.bisect(shown, number)
        shown.insert(index, number)
        rows.insert(index, row)
        expenses.update(lambda d: {**d, number: entry})
        undo_count.update(lambda c: c - 1)
        armed.set(False)

    def change_people(delta: int) -> None:
        people.update(lambda p: min(9, max(1, p + delta)))

    def fetch_rate() -> None:
        time.sleep(2)
        ui.post(deliver_rate, 110)

    def deliver_rate(hundredths: int) -> None:
        rate.set(hundredths)
        fetching.set(False)

    def convert() -> None:
        fetching.set(True)
        threading.Thread(target=fetch_rate, daemon=True).start()

    def on_close_requested() -> None:
        if not expenses.get() or armed.get():
            window.close()
        else:
            armed.set(True)

    what_input = (
        ui.text_input()
        .id("what")
        .accessible_label("What was paid")
        .grow(1)
        .value(what)
        .on_change(what.set)
        .on_submit(add)
    )
    amount_input = (
        ui.text_input()
        .id("amount")
        .accessible_label("Amount")
        .grow(1)
        .value(amount)
        .on_change(amount.set)
        .on_submit(add)
    )
    people_label = ui.label().id("people").text(people.map(lambda p: f"People: {p}"))

    window.on_close_requested(on_close_requested).child(
        ui.column()
        .padding(16)
        .gap(10)
        .align(Align.STRETCH)
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(what_input)
            .child(amount_input)
            .child(
                ui.button().id("add").text("Add").enabled(can_add).on_click(add)
            )
        )
        .child(rows)
        .child(ui.label().id("total").text(total.map(lambda c: f"Total: {money(c)}")))
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(
                ui.button()
                .id("fewer")
                .text("Fewer")
                .enabled(people.map(lambda p: p > 1))
                .on_click(lambda: change_people(-1))
            )
            .child(people_label)
            .child(
                ui.button()
                .id("more")
                .text("More")
                .enabled(people.map(lambda p: p < 9))
                .on_click(lambda: change_people(1))
            )
        )
        .child(
            ui.label().id("each").text(each.map(lambda c: f"Each pays: {money(c)}"))
        )
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(
                ui.button()
                .id("convert")
                .text("In dollars")
                .enabled(fetching.map(lambda f: not f))
                .on_click(convert)
            )
            .child(ui.label().id("dollars").grow(1).text(dollars))
        )
        .child(
            ui.button()
            .id("undo")
            .text("Undo delete")
            .enabled(undo_count.map(lambda c: c > 0))
            .on_click(undo)
        )
        .child(
            ui.label()
            .id("warning")
            .visible(armed)
            .text(
                count.map(
                    lambda n: f"Close again to discard {n} expense"
                    + ("" if n == 1 else "s")
                )
            )
        )
        .child(ui.button().id("quit").text("Quit").on_click(ui.quit))
    )


if __name__ == "__main__":
    App("org.example.TripExpenses").run(build)
