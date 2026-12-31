"""What a type checker must refuse, for `scripts/binding-tests.sh`. Nothing runs
this. Each wrong line says which error it gives; both checkers fail if it gives
another one or none."""

from nativane_canvas import Color, Pen, canvas
from nativane_extension_test import stepper

from nativane import (
    Align,
    App,
    Child,
    Insets,
    Justify,
    Length,
    Records,
    Signal,
    State,
    Texts,
    Ui,
)


def colours() -> None:
    # One of the application's own is made with `Color.own`.
    Color(0x1C71D8, 0x78AEED)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]


def names(ui: Ui) -> None:
    ui.buton()  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.button().txt("Save")  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().on_click(print)  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().focus()  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().child(ui.label())  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.window().children([])  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.window().scroll_into_view()  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.window().context_menu(ui.menu())  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.label().context_menu(ui.label())  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.label().names(ui.window())  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.label().names("city")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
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
    ui.copy_text(5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.paste_text(ui.state(0).set)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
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


def follow(ui: Ui) -> None:
    count = ui.state(0)
    host = ui.native_host()
    host.follow(5, print)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    host.follow(count, str.upper)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    host.follow(count, print())  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.label().follow(count, print)  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]


def records(ui: Ui) -> None:
    words = ui.records(["a", "b"], str)
    ui.records([1], lambda n: n)  # type: ignore[arg-type, return-value] # pyright: ignore[reportArgumentType]
    ui.records(5, str)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    words.put(5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    words.all().append(5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    words.get(5)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    words.get("a").upper()  # type: ignore[union-attr] # pyright: ignore[reportOptionalMemberAccess]
    words.update("a", len)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    words.sort(str.lower)  # type: ignore[call-arg] # pyright: ignore[reportCallIssue]
    words.sort(key=lambda word: object())  # type: ignore[arg-type, return-value] # pyright: ignore[reportArgumentType]
    words.map(lambda words: words.append("c"))  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.table().records(["a"], str)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.table().records(words, str)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.table().records(words, lambda word: [len(word)])  # type: ignore[list-item] # pyright: ignore[reportArgumentType]
    ui.column().records(words, lambda word: [word])  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    ui.table().scroll_to(0)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]


def rows_of_a_list(ui: Ui) -> None:
    words = ui.records(["a", "b"], str)

    def of_numbers(number: Signal[int]) -> Child:
        return ui.label().text(number.map(str))

    def of_values(word: str) -> Child:
        return ui.label().text(word)

    def of_nothing(word: Signal[str]) -> None:
        ui.label().text(word)

    ui.list().records(words, of_numbers)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.list().records(words, of_values)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.list().records(words, of_nothing)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.list().records(words, lambda word: word.get())  # type: ignore[arg-type, return-value] # pyright: ignore[reportArgumentType]
    ui.list().records(words, lambda word: ui.window())  # type: ignore[arg-type, return-value] # pyright: ignore[reportArgumentType]
    ui.list().records(words, lambda word: ui.label().text(word.map(len)))  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.list().records(["a"], of_values)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    ui.list().scroll_to(0)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]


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

    shown: list[int] = []
    ui.native_host().follow(count, shown.append).follow(count.map(str), print).focus()

    words: Records[str] = ui.records([], key=lambda word: word)
    chosen: State[Texts] = ui.state([])
    words.sort(key=lambda word: (len(word), word), reverse=True)
    ui.label().text(words.map(lambda words: f"{len(words)}, first {words[0]}"))
    ui.table().records(words, lambda word: [word, word.upper()]).scroll_to("a")
    ui.table().records(words, lambda word: (word,)).selection(chosen)
    ui.table().on_change(chosen.set)

    def row(word: Signal[str]) -> Child:
        return ui.label().text(word)

    ui.list().records(words, row).scroll_to("a").row_height(30)
    ui.list().records(words, lambda word: ui.button().text(word.map(str.upper)))


def extensions(ui: Ui) -> None:
    number = stepper(ui)
    number.amount("1")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    number.amount(ui.state("1"))  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    number.on_change(str.upper)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    number.content(0)  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    number.kind_name("Rating")  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]
    number.width(1).txt("")  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]


def canvases(ui: Ui) -> None:
    def draw(pen: Pen, level: float) -> None:
        pen.fill(Color.own(0, 0xFFFFFF), 0.5).circle(pen.width, pen.height, level)
        pen.fill("red")  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
        pen.stroke(Color.TEXT)  # type: ignore[call-arg] # pyright: ignore[reportCallIssue]
        pen.fill(Color.TEXT).rect((0, 0, 1, 1))  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
        pen.width = 1  # type: ignore[misc] # pyright: ignore[reportAttributeAccessIssue]

    def of_text(pen: Pen, text: str) -> None:
        pen.text(0, 0, text)  # type: ignore[attr-defined] # pyright: ignore[reportAttributeAccessIssue]

    level = ui.state(0.5)
    canvas(ui, level, draw).value("a").on_change(print).width(1)
    canvas(ui, level, of_text)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
    canvas(ui, level, lambda pen: None)  # type: ignore[arg-type,misc] # pyright: ignore[reportArgumentType]
    canvas(ui, 0.5, draw)  # type: ignore[arg-type] # pyright: ignore[reportArgumentType]
