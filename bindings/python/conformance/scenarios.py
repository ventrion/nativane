"""Signals, child operations and windows. What each has to do says
`scenarios.rs` of the program in Rust."""

import os
from collections.abc import Callable
from dataclasses import dataclass, replace

from log import Log

from nativane import Align, Button, Label, Menu, Row, Signal, State, Ui, Window


@dataclass(frozen=True)
class File:
    name: str
    size: int


def button(ui: Ui, log: Log, id: str, action: Callable[[], object]) -> Button:
    """A button with its id as text. It writes its click to the log and then does
    `action`."""

    def click() -> None:
        log.event(id, "click")
        action()

    return ui.button().id(id).text(id).on_click(click)


def signals(ui: Ui) -> None:
    log = Log(ui)
    count = ui.state(0)
    name = ui.state("Ada")
    code = ui.state("AB")
    is_on = ui.state(False)

    counted = count.map(lambda n: f"{n} clicks")
    summary = name.combine(count, lambda name, n: f"{name}: {n}")
    shown = ui.label().id("counted").text(counted)
    bound = (
        ui.column()
        .id("bound")
        .gap(count.map(float))
        .padding(count)
        .width(count.map(lambda n: 200 + n))
        .align(is_on.map(lambda on: Align.CENTER if on else Align.START))
    )

    @ui.text_input().id("name").value(name).on_change
    def by_name(text: str) -> None:
        log.event_with("name", "change", text)
        name.set(text)

    @ui.text_input().id("code").value(code).on_change
    def by_code(text: str) -> None:
        log.event_with("code", "change", text)
        code.set(text.upper())

    @ui.checkbox().id("on").text("On").checked(is_on).on_change
    def on(value: bool) -> None:
        log.event_with("on", "change", value)
        is_on.set(value)

    more = button(ui, log, "more", lambda: count.update(lambda n: n + 1))
    reset = button(ui, log, "reset", lambda: count.set(0))
    fix = button(ui, log, "fix", lambda: shown.text("fixed"))
    copy = ui.label().id("copy")
    take = button(ui, log, "take", lambda: copy.text(name.get()))

    ui.window().id("main").child(
        ui.column()
        .child(shown)
        .child(ui.label().id("summary").text(summary))
        .child(bound)
        .children([by_name, by_code, on])
        .child(ui.label().id("hint").text("On").visible(is_on))
        .child(ui.button().id("off").text("Off").enabled(is_on.map(lambda on: not on)))
        .children([more, reset, fix, take])
        .child(copy)
        .child(log.label())
    )


def children(ui: Ui) -> None:
    log = Log(ui)

    def item(id: str) -> Label:
        return ui.label().id(id).text(id)

    a, b, c, d, e = (item(id) for id in "abcde")
    list_ = ui.column().id("list").children([a, b]).child(c)
    other = ui.row().id("other").children([e])
    buttons = [
        button(ui, log, "insert", lambda: list_.insert(1, d)),
        button(ui, log, "move", lambda: other.child(a)),
        button(ui, log, "last", lambda: list_.child(d)),
        button(ui, log, "detach", c.detach),
        button(ui, log, "attach", lambda: other.insert(0, c)),
        button(ui, log, "destroy", b.destroy),
        button(ui, log, "clear", list_.clear),
    ]
    own = button(ui, log, "own", lambda: own.destroy())
    ui.window().id("main").child(
        ui.column()
        .child(list_)
        .child(other)
        .children(buttons)
        .child(own)
        .child(log.label())
    )


def windows(ui: Ui) -> None:
    log = Log(ui)
    second: State[Window | None] = ui.state(None)

    def open_second() -> None:
        window = ui.window().id("second").title("Second")
        window.on_close_requested(lambda: log.event("second", "close_requested"))
        window.on_closed(lambda: log.event("second", "closed"))
        window.child(ui.label().id("inside").text("Inside"))
        second.set(window)

    def close_second() -> None:
        window = second.get()
        if window is not None:
            window.close()

    main = ui.window().id("main").title("Main")
    input = ui.text_input().id("input").accessible_label("Input")
    buttons = [
        button(ui, log, "open", open_second),
        button(ui, log, "shut", close_second),
        button(ui, log, "focus", input.focus),
        button(ui, log, "end", main.close),
    ]
    main.on_close_requested(lambda: log.event("main", "close_requested"))
    main.child(ui.column().children(buttons).child(input).child(log.label()))


def records(ui: Ui) -> None:
    """A Table of records, with the name as the key. A click on a header sorts, the
    buttons change the records, and a Label counts them."""
    log = Log(ui)
    files = ui.records(
        [File("b", 2), File("a", 3), File("c", 1)], key=lambda file: file.name
    )
    chosen: State[list[str]] = ui.state([])

    def sort_by_name() -> None:
        log.event("name", "click")
        files.sort(key=lambda file: file.name)

    def sort_by_size() -> None:
        log.event("size", "click")
        files.sort(key=lambda file: file.size)

    def choose(keys: list[str]) -> None:
        log.event_with("files", "change", keys)
        chosen.set(keys)

    table = (
        ui.table()
        .id("files")
        .accessible_label("Files")
        .multiple(True)
        .height(200)
        .width(300)
        .child(ui.table_column().id("name").text("Name").grow(1).on_click(sort_by_name))
        .child(
            ui.table_column().id("size").text("Size").width(90).on_click(sort_by_size)
        )
        .records(files, lambda file: [file.name, f"{file.size} kB"])
        .selection(chosen)
        .on_change(choose)
        .on_submit(lambda: log.event("files", "submit"))
    )
    count = files.map(lambda files: f"{len(files)} files")
    buttons = [
        button(
            ui,
            log,
            "change",
            lambda: files.update("b", lambda file: replace(file, size=5)),
        ),
        button(ui, log, "add", lambda: files.put(File("d", 0))),
        button(ui, log, "remove", lambda: files.remove("a")),
    ]
    ui.window().child(
        ui.column()
        .child(table)
        .child(ui.label().id("count").text(count))
        .children(buttons)
        .child(log.label())
    )


def list_(ui: Ui) -> None:
    """A List of records, with the name as the key. The row of each has two Labels and
    a Button that doubles the size; further buttons change the records, and a Label
    counts them."""
    log = Log(ui)
    files = ui.records(
        [File("b", 2), File("a", 3), File("c", 1)], key=lambda file: file.name
    )

    def row(file: Signal[File]) -> Row:
        name = file.get().name
        double = f"double-{name}"

        def click() -> None:
            log.event(double, "click")
            files.update(
                file.get().name, lambda file: replace(file, size=2 * file.size)
            )

        return (
            ui.row()
            .child(ui.label().id(f"name-{name}").text(file.map(lambda file: file.name)))
            .child(
                ui.label()
                .id(f"size-{name}")
                .text(file.map(lambda file: f"{file.size} kB"))
            )
            .child(ui.button().id(double).text("Double").on_click(click))
        )

    list_ = (
        ui.list()
        .id("files")
        .accessible_label("Files")
        .row_height(30)
        .height(200)
        .width(300)
        .records(files, row)
    )
    count = files.map(lambda files: f"{len(files)} files")
    buttons = [
        button(ui, log, "sort", lambda: files.sort(key=lambda file: file.name)),
        button(ui, log, "add", lambda: files.put(File("d", 0))),
        button(ui, log, "remove", lambda: files.remove("a")),
    ]
    ui.window().child(
        ui.column()
        .child(list_)
        .child(ui.label().id("count").text(count))
        .children(buttons)
        .child(log.label())
    )


def scrolling(ui: Ui) -> None:
    log = Log(ui)
    lines = [ui.label().id(f"line{index}").height(50) for index in range(20)]
    buttons = [
        button(ui, log, "end", lines[-1].scroll_into_view),
        button(ui, log, "start", lines[0].scroll_into_view),
    ]
    view = ui.scroll_view().id("view").height(100).child(ui.column().children(lines))
    ui.window().id("main").child(
        ui.column().children(buttons).child(view).child(log.label())
    )


def context_menu(ui: Ui) -> None:
    log = Log(ui)

    def menu(id: str) -> Menu:
        item = ui.menu_item().id(id).text(id).on_click(lambda: log.event(id, "click"))
        return ui.menu().child(item)

    label = ui.label().id("label").text("Label").context_menu(menu("old"))
    buttons = [
        button(ui, log, "replace", lambda: label.context_menu(menu("new"))),
        button(ui, log, "remove", label.remove_context_menu),
    ]
    ui.window().id("main").child(
        ui.column().child(label).children(buttons).child(log.label())
    )


def clipboard(ui: Ui) -> None:
    log = Log(ui)
    text = ui.state("")
    is_both = ui.state(False)
    found = ui.state("")

    def change(value: str) -> None:
        text.set(value)
        log.event("text", "change")

    def change_both(checked: bool) -> None:
        is_both.set(checked)
        log.event("both", "change")

    def paste() -> None:
        ui.paste_text(lambda text: found.update(lambda all: f"{all}[{text}]"))

    def copy() -> None:
        ui.copy_text(text.get())
        if is_both.get():
            paste()

    field = ui.text_area().id("text").accessible_label("Text")
    both = ui.checkbox().id("both").text("Both")
    ui.window().id("main").title("Main").child(
        ui.column()
        .child(field.value(text).on_change(change))
        .child(both.checked(is_both).on_change(change_both))
        .children([button(ui, log, "copy", copy), button(ui, log, "paste", paste)])
        .child(ui.label().id("found").text(found))
        .child(log.label())
    )


def quit(ui: Ui) -> None:
    log = Log(ui)

    def open_second() -> None:
        window = ui.window().id("second").title("Second")
        window.on_close_requested(lambda: log.event("second", "close_requested"))

    def quit_first() -> None:
        # It must not run any more.
        ui.post(os._exit, 3)
        ui.quit()

    buttons = [
        button(ui, log, "open", open_second),
        button(ui, log, "quit", quit_first),
    ]
    ui.window().id("main").title("Main").child(
        ui.column().children(buttons).child(log.label())
    )
