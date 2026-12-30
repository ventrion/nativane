"""The program of the guide "Many records": the stock of a warehouse."""

from collections.abc import Callable
from dataclasses import dataclass, replace

from nativane import Align, App, Records, SortOrder, State, TableColumn, TextAlign, Ui


# snippet: record
@dataclass(frozen=True)
class Item:
    key: str
    name: str
    count: int


def stock() -> list[Item]:
    """10,000 items with made-up names and counts."""
    kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"]
    return [Item(str(n), f"{kinds[n % 5]} {n:05}", n * 37 % 500) for n in range(10_000)]


# end: record


def build(ui: Ui) -> None:
    # snippet: table
    items = ui.records(stock(), key=lambda item: item.key)
    by_name = ui.table_column().id("by-name").text("Name").grow(1)
    by_count = (
        ui.table_column()
        .id("by-count")
        .text("Count")
        .width(90)
        .text_align(TextAlign.END)
    )
    table = (
        ui.table()
        .id("stock")
        .accessible_label("Stock")
        .multiple(True)
        .grow(1)
        .child(by_name)
        .child(by_count)
        .records(items, lambda item: [item.name, str(item.count)])
    )
    # end: table

    # snippet: sort
    sort_by(items, by_name, by_count, lambda item: item.name)
    sort_by(items, by_count, by_name, lambda item: item.count)
    # end: sort

    # snippet: selection
    chosen: State[list[str]] = ui.state([])
    table.selection(chosen).on_change(chosen.set)

    def add_100() -> None:
        for key in chosen.get():
            items.update(key, lambda item: replace(item, count=item.count + 100))

    restock = (
        ui.button()
        .id("restock")
        .text("Add 100")
        .enabled(chosen.map(lambda keys: len(keys) > 0))
        .on_click(add_100)
    )
    marked = (
        ui.label()
        .id("chosen")
        .grow(1)
        .text(chosen.map(lambda keys: f"{len(keys)} chosen"))
    )
    # end: selection

    # snippet: all
    total = items.map(
        lambda items: f"{len(items)} items, {sum(i.count for i in items)} pieces"
    )
    ends = ui.state("")

    def report_ends() -> None:
        everything = items.all()
        if everything:
            ends.set(f"From {everything[0].name} to {everything[-1].name}")

    report = ui.button().id("report").text("Report").on_click(report_ends)
    # end: all

    # snippet: window
    buttons = (
        ui.row().gap(8).align(Align.CENTER).child(restock).child(marked).child(report)
    )
    ui.window().id("main").title("Stock").width(420).height(420).child(
        ui.column()
        .padding(12)
        .gap(8)
        .align(Align.STRETCH)
        .child(table)
        .child(buttons)
        .child(ui.label().id("total").text(total))
        .child(ui.label().id("ends").text(ends))
    )
    # end: window


# snippet: sort-by
def sort_by(
    items: Records[Item],
    column: TableColumn,
    other: TableColumn,
    order: Callable[[Item], str | int],
) -> None:
    """A click on the header of `column` sorts the records and moves the arrow."""

    def sort() -> None:
        items.sort(key=order)
        column.sort(SortOrder.ASCENDING)
        other.sort(SortOrder.NONE)

    column.on_click(sort)


# end: sort-by


if __name__ == "__main__":
    App("dev.nativane.GuideRecords").run(build)
