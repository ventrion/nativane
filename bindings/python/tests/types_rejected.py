"""What a type checker must refuse, for `scripts/binding-tests.sh`. Nothing runs
this. Each wrong line says which error it gives; both checkers fail if it gives
another one or none."""

from nativane import Align, App, Child, Insets, Justify, Length, Signal, State, Ui


def names(ui: Ui) -> None:
    ui.buton()  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.button().txt("Save")  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().on_click(print)  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().focus()  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().child(ui.label())  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.window().children([])  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.window().scroll_into_view()  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.window().detach()  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.button().text = "Save"  # type: ignore[assignment, method-assign] # pyright: ignore[reportAttributeAccessIssue]


def values(ui: Ui) -> None:
    label = ui.label()
    label.text(5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    label.text(None)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    label.text(ui.state(5))  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    label.visible(1)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    label.grow("1")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    label.width("auto")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.row().gap(Length.AUTO)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.row().padding((1, 2, 3, 4))  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.row().padding(Insets(1, 2))  # type: ignore[call-arg] # pyright: ignore[reportCallIssue]
    ui.row().align(Justify.END)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.select().options("A4")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.select().options([1])  # type: ignore[list-item] # pyright: ignore[reportArgumentType]
    ui.select().options(ui.state("A4"))  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.row().align("center")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]


def children(ui: Ui) -> None:
    row = ui.row()
    row.child(ui.window())  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    row.child("text")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    row.children([ui.window()])  # type: ignore[list-item] # pyright: ignore[reportArgumentType]
    row.insert(ui.label(), 0)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]


def handlers(ui: Ui) -> None:
    def takes_text(text: str) -> None: ...

    def takes_nothing() -> None: ...

    ui.button().on_click(takes_text)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.button().on_click(takes_nothing())  # type: ignore[func-returns-value, arg-type] # pyright: ignore[reportArgumentType]
    ui.text_input().on_change(takes_nothing)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.checkbox().on_change(takes_text)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.post(takes_text)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.post(takes_text, 5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]


def signals(ui: Ui) -> None:
    count = ui.state(0)
    count.set("1")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    count.update(str)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    count.map(lambda n: n.upper())  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    count.map(str).set("1")  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().text(count.map(lambda n: n + 1))  # type: ignore[arg-type, return-value] # pyright: ignore[reportArgumentType]
    notes = ui.state(["a"])
    # `append` changes the list in place and returns None.
    notes.update(lambda notes: notes.append("b"))  # type: ignore[arg-type, return-value] # pyright: ignore[reportArgumentType]
    if count:  # pyright: ignore[reportGeneralTypeIssues]
        pass


def start() -> None:
    App(5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    App("dev.nativane.Test").run(lambda: None)  # type: ignore[arg-type, misc] # pyright: ignore[reportArgumentType]


def accepted(ui: Ui, title: str | Signal[str], part: Child) -> None:
    """And what looks similar, but is right."""
    count = ui.state(0)
    size: State[float | Length] = ui.state(Length.AUTO)
    size.set(5)
    ui.label().text(title).width(count).height(size).grow(count)
    ui.column().padding(count).padding(count.map(lambda n: Insets(n, n, n, n)))
    ui.select().options(["A4"]).options(("A4", "A5")).options([])
    ui.select().options(ui.state(["A4"])).options(count.map(lambda n: ("A4",) * n))
    ui.row().children([ui.label(), ui.button(), part]).child(part)
    ui.row().align(count.map(lambda n: Align.END if n else Align.START))
    ui.post(count.set, 5)
    ui.button().on_click(part.destroy).on_click(lambda: count.set(1)).focus()
