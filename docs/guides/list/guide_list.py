"""The program of the guide "A list with controls in its rows": a shopping list."""

from dataclasses import dataclass, replace

from nativane import Align, App, Records, Row, Signal, Ui


# snippet: record
@dataclass(frozen=True)
class Item:
    key: str
    name: str
    is_bought: bool = False


def item(number: int, name: str) -> Item:
    return Item(str(number), name)


# end: record


def build(ui: Ui) -> None:
    # snippet: records
    first = [item(1, "Bread"), item(2, "Milk"), item(3, "Apples")]
    items = ui.records(first, key=lambda item: item.key)
    left = items.map(lambda all: f"{sum(not i.is_bought for i in all)} to buy")
    # end: records

    # snippet: list
    # The key of the row whose name field gets the focus when it is built.
    wanted: list[str] = []
    shopping = ui.list().id("items").accessible_label("Shopping list").grow(1)
    shopping.records(items, lambda record: row(ui, items, record, wanted))
    # end: list

    # snippet: add
    made = ui.state(3)

    def add_item() -> None:
        number = made.get() + 1
        made.set(number)
        # First say who gets the focus, then add the record and show its row.
        wanted[:] = [str(number)]
        items.put(item(number, ""))
        shopping.scroll_to(str(number))

    add = ui.button().id("add").text("Add item").on_click(add_item)
    # end: add

    # snippet: window
    ui.window().id("main").title("Shopping").width(360).height(320).child(
        ui.column()
        .padding(12)
        .gap(8)
        .align(Align.STRETCH)
        .child(shopping)
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(ui.label().id("left").text(left).grow(1))
            .child(add)
        )
    )
    # end: window


# snippet: row
def row(ui: Ui, items: Records[Item], record: Signal[Item], wanted: list[str]) -> Row:
    """Builds the row of one record. It runs when the row comes into view."""
    # The key of a record never changes, so it can be read once.
    key = record.get().key

    def check(is_bought: bool) -> None:
        items.update(key, lambda item: replace(item, is_bought=is_bought))

    def rename(name: str) -> None:
        items.update(key, lambda item: replace(item, name=name))

    bought = (
        ui.checkbox()
        .id(f"bought-{key}")
        .accessible_label("Bought")
        .checked(record.map(lambda item: item.is_bought))
        .on_change(check)
    )
    name = (
        ui.text_input()
        .id(f"name-{key}")
        .accessible_label("Name")
        .grow(1)
        .value(record.map(lambda item: item.name))
        .on_change(rename)
    )
    # snippet: focus
    if wanted == [key]:
        wanted.clear()
        name.focus()
    # end: focus
    remove = (
        ui.button()
        .id(f"remove-{key}")
        .text("Remove")
        .on_click(lambda: items.remove(key))
    )
    return ui.row().gap(8).align(Align.CENTER).child(bought).child(name).child(remove)


# end: row


if __name__ == "__main__":
    App("dev.nativane.GuideList").run(build)
