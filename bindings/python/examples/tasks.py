"""A list of tasks: add one with Enter, tick it off, remove it, count the open
ones, and show only those."""

# snippet: tasks
from nativane import Align, App, Row, State, Ui

# Whether each task is done, by its number.
Tasks = dict[int, bool]


def build(ui: Ui) -> None:
    made = ui.state(0)
    tasks: State[Tasks] = ui.state({})
    draft = ui.state("")
    is_open_only = ui.state(False)

    column = ui.column().id("list").gap(4).align(Align.STRETCH)
    text_input = (
        ui.text_input()
        .id("new")
        .accessible_label("New task")
        .placeholder("What is to do?")
        .grow(1)
        .value(draft)
        .on_change(draft.set)
        .focus()
    )

    # The same for Enter in the input and for the button.
    def add() -> None:
        title = draft.get().strip()
        if not title:
            return
        number = made.get() + 1
        made.set(number)
        tasks.update(lambda all_tasks: {**all_tasks, number: False})
        column.child(row(ui, number, title, tasks, is_open_only))
        draft.set("")
        text_input.focus()

    text_input.on_submit(add)

    open_count = tasks.map(lambda all_tasks: list(all_tasks.values()).count(False))

    ui.window().id("main").title("Tasks").width(360).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(
            ui.row()
            .gap(8)
            .child(text_input)
            .child(
                ui.button()
                .id("add")
                .text("Add")
                .enabled(draft.map(lambda text: text.strip() != ""))
                .on_click(add)
            )
        )
        .child(column)
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(
                ui.label()
                .id("count")
                .grow(1)
                .text(open_count.map(lambda count: f"{count} open"))
            )
            .child(
                ui.checkbox()
                .id("open-only")
                .text("Open only")
                .on_change(is_open_only.set)
            )
        )
    )


# snippet: row
# One row of the list. A function of its own, so that the handlers see this
# `number`. What removes the row takes its data out of the state too.
def row(
    ui: Ui, number: int, title: str, tasks: State[Tasks], is_open_only: State[bool]
) -> Row:
    node = ui.row().id(f"task-{number}").gap(8).align(Align.CENTER)

    def tick(is_done: bool) -> None:
        tasks.update(lambda all_tasks: {**all_tasks, number: is_done})

    def remove() -> None:
        tasks.update(
            lambda all_tasks: {n: d for n, d in all_tasks.items() if n != number}
        )
        node.destroy()

    return (
        node.visible(
            is_open_only.combine(
                tasks,
                lambda open_only, all_tasks: not (open_only and all_tasks.get(number)),
            )
        )
        .child(ui.checkbox().id(f"done-{number}").text(title).grow(1).on_change(tick))
        .child(ui.button().id(f"remove-{number}").text("Remove").on_click(remove))
    )


# end: row


if __name__ == "__main__":
    App("dev.nativane.Tasks").run(build)
# end: tasks
