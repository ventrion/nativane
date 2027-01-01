"""The Python code of the skill for coding agents (``skills/nativane``): ``cargo
xtask gen`` copies what stands between the markers into its reference. Here each
part runs."""

from __future__ import annotations

import io
import threading
import unittest
from collections.abc import Callable, Iterator, Sequence
from contextlib import redirect_stdout
from dataclasses import dataclass, replace
from pathlib import Path

import support

from nativane import (
    Align,
    AlignSelf,
    App,
    Button,
    Checkbox,
    Child,
    Column,
    Error,
    Grid,
    Image,
    InterfaceError,
    Justify,
    List,
    MenuItem,
    MenuRole,
    ProgressBar,
    RadioGroup,
    Row,
    Select,
    Separator,
    Signal,
    Slider,
    SortOrder,
    State,
    Table,
    Tabs,
    TextAlign,
    TextArea,
    TextInput,
    TextStyle,
    Toggle,
    Ui,
    Window,
)
from nativane._library import library

HAS_GTK = hasattr(library._load()[0], "nva_gtk_native_host_set_content")


def settings_window(ui: Ui) -> Window:
    # snippet: Window
    window = ui.window().id("settings").title("Settings").width(320)
    is_asked = ui.state(False)

    # With this handler the window stays open until `close` is called.
    def ask() -> None:
        if is_asked.get():
            window.close()
        is_asked.set(True)

    window.child(
        ui.column()
        .padding(16)
        .child(ui.label().text("Close the window again to leave.").visible(is_asked))
    )
    # `on_closed` runs when the window is closed. The application ends with its
    # last window.
    window.on_close_requested(ask).on_closed(lambda: print("closed"))
    # end: Window
    return window


def column(ui: Ui) -> Column:
    # snippet: Column
    name = ui.text_input()
    column = (
        ui.column()
        .padding(16)
        .gap(8)
        .align(Align.STRETCH)
        .justify(Justify.CENTER)
        # The text of the Label is the name of the field, also for screen readers.
        .child(ui.label().text("Name").names(name))
        .child(name)
        # One node can leave the `align` of its container.
        .child(ui.button().text("Save").align_self(AlignSelf.END))
    )
    # end: Column
    return column


def row(ui: Ui) -> Row:
    # snippet: Row
    row = (
        ui.row()
        .gap(8)
        .align(Align.CENTER)
        .child(ui.text_input().accessible_label("Search").grow(1))
        .child(ui.button().text("Find"))
    )
    # end: Row
    return row


def grid(ui: Ui) -> Grid:
    # snippet: Grid
    news = ui.state(False)
    # Cells are filled row by row. The column of the fields has `grow` and takes
    # the rest of the width, that of the labels is as wide as the widest.
    name, city = ui.text_input(), ui.text_input()
    form = (
        ui.grid()
        .columns(2)
        .gap(8)
        .padding(16)
        .align(Align.CENTER)
        .child(ui.label().text("Name").names(name))
        .child(name.grow(1))
        .child(ui.label().text("City").names(city))
        .child(city.grow(1))
        # Takes both columns of a row of its own, and makes neither wider.
        .child(
            ui.checkbox()
            .text("Send me news")
            .checked(news)
            .on_change(news.set)
            .column_span(2)
        )
    )
    # end: Grid
    return form


def scroll_view(ui: Ui) -> Column:
    # snippet: ScrollView
    lines = ui.column()
    # Lower than its content, it scrolls. With `grow` it takes the room there is.
    log = ui.scroll_view().id("log").height(200).child(lines)

    def add_line() -> None:
        line = ui.label().text("One more")
        lines.child(line)
        # Shows the new line, also if the user has scrolled up.
        line.scroll_into_view()

    add = ui.button().text("Add a line").on_click(add_line)
    column = ui.column().align(Align.STRETCH).child(log).child(add)
    # end: ScrollView
    return column


def tabs(ui: Ui) -> Tabs:
    # snippet: Tabs
    server = ui.column().padding(16).gap(8)
    general = ui.column().padding(16).child(ui.checkbox().text("Start at login"))
    page = ui.state("general")
    settings = (
        ui.tabs()
        .id("settings")
        # Which page is shown. Without a `value` it is the first, and the user
        # chooses: an application needs this only to know or to change the page.
        .value(page)
        .on_change(page.set)
        .child(ui.tab().text("General").key("general").child(general))
        .child(ui.tab().text("Server").key("server").child(server))
    )
    # Shows the other page. What is on the first one stays as it is.
    page.set("server")
    # end: Tabs
    return settings


def tab(ui: Ui) -> Tabs:
    # snippet: Tab
    unread = ui.state(3)
    # The `key` stays the same while the text changes. Without one, the text is the key.
    inbox = ui.tab().key("inbox").text(unread.map(lambda unread: f"Inbox ({unread})"))
    inbox.child(ui.scroll_view().child(ui.column()))
    sent = ui.tab().text("Sent").child(ui.column())
    mail = ui.tabs().value("Sent").child(inbox).child(sent)
    # end: Tab
    return mail


def label(ui: Ui) -> Column:
    # snippet: Label
    # The heading of a page, for the eyes and for screen readers.
    title = ui.label().text("Downloads").style(TextStyle.TITLE)
    files = ui.state(3)
    status = ui.label().id("status").text(files.map(lambda files: f"{files} files"))
    # end: Label
    return ui.column().child(title).child(status)


def button(ui: Ui) -> Button:
    # snippet: Button
    saved = ui.state(0)
    save = (
        ui.button()
        .id("save")
        .text("Save")
        .enabled(saved.map(lambda saved: saved < 3))
        .on_click(lambda: saved.update(lambda saved: saved + 1))
    )
    # end: Button
    return save


def text_input(ui: Ui) -> TextInput:
    # snippet: TextInput
    name = ui.state("")
    entered = ui.state("")
    text_input = (
        ui.text_input()
        .id("name")
        .accessible_label("Name")
        .placeholder("Your name")
        .value(name)
        # The state takes over what the user types. Without this, no edit stays.
        .on_change(name.set)
        # Enter.
        .on_submit(lambda: entered.set(name.get()))
    )
    # end: TextInput
    return text_input


def text_area(ui: Ui) -> TextArea:
    # snippet: TextArea
    notes = ui.state("Milk\nBread")
    text_area = (
        ui.text_area()
        .id("notes")
        .accessible_label("Notes")
        # Four lines high without this.
        .grow(1)
        .value(notes)
        .on_change(notes.set)
    )
    # end: TextArea
    return text_area


def checkbox(ui: Ui) -> Checkbox:
    # snippet: Checkbox
    is_accepted = ui.state(False)
    terms = (
        ui.checkbox()
        .id("terms")
        .text("I accept the terms")
        .checked(is_accepted)
        .on_change(is_accepted.set)
    )
    # end: Checkbox
    return terms


def slider(ui: Ui) -> Slider:
    # snippet: Slider
    volume = ui.state(30.0)
    slider = (
        ui.slider()
        .id("volume")
        .accessible_label("Volume")
        .step(5)
        .value(volume)
        .on_change(volume.set)
    )
    # end: Slider
    return slider


def progress_bar(ui: Ui) -> ProgressBar:
    # snippet: ProgressBar
    done = ui.state(3.0)
    progress = (
        ui.progress_bar().id("upload").accessible_label("Upload").maximum(8).value(done)
    )
    # end: ProgressBar
    return progress


def image(ui: Ui) -> Image:
    # snippet: Image
    file = Path(__file__).with_name("logo.png").read_bytes()
    logo = (
        ui.image().id("logo").accessible_label("Logo of Example").data(file).width(120)
    )
    # end: Image
    return logo


def toggle(ui: Ui) -> Toggle:
    # snippet: Toggle
    is_dark = ui.state(False)
    dark = (
        ui.toggle().id("dark").text("Dark mode").checked(is_dark).on_change(is_dark.set)
    )
    # end: Toggle
    return dark


def dialog(ui: Ui, window: Window) -> Button:
    # snippet: Dialog
    name = ui.state("notes.txt")

    def rename() -> None:
        text = ui.state(name.get())
        dialog = ui.dialog().title("Rename")

        def confirm() -> None:
            name.set(text.get())
            dialog.close()

        cancel = ui.button().text("Cancel").on_click(dialog.close)
        # Enter presses it, also in the text input.
        ok = ui.button().text("Rename").primary(True).on_click(confirm)
        dialog.child(
            ui.column()
            .padding(16)
            .gap(12)
            .align(Align.STRETCH)
            .child(
                ui.text_input().accessible_label("Name").value(text).on_change(text.set)
            )
            .child(ui.row().gap(8).justify(Justify.END).children([cancel, ok]))
        )
        # Returns at once. Until the dialog is closed, the user cannot operate `window`.
        dialog.open(window)

    button = ui.button().id("rename").text("Rename").on_click(rename)
    # end: Dialog
    return button


def message(ui: Ui, window: Window) -> None:
    def save() -> None:
        print("saved")

    # snippet: Message
    def save_and_close() -> None:
        save()
        window.close()

    def ask() -> None:
        (
            ui.message()
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm(save_and_close)
            .reject("Don't save")
            .on_reject(window.close)
            # Without a handler, all stays as it is.
            .cancel("Cancel")
            # Returns at once: what follows the answer is in the handlers.
            .open(window)
        )

    window.on_close_requested(ask)
    # end: Message


def open_dialog(ui: Ui, window: Window) -> Button:
    def load(path: str) -> None:
        print(path)

    # snippet: OpenDialog
    def load_all(paths: list[str]) -> None:
        for path in paths:
            load(path)

    def open_files() -> None:
        (
            ui.open_dialog()
            .extensions(["txt", "md"])
            .multiple(True)
            # Runs only if the user has chosen something, so `paths` has at least one.
            .on_confirm(load_all)
            # Returns at once: the platform shows its dialog after this turn.
            .open(window)
        )

    button = ui.button().id("open").text("Open…").on_click(open_files)
    # end: OpenDialog
    return button


def save_dialog(ui: Ui, window: Window) -> None:
    def save(path: str) -> None:
        print(path)

    # snippet: SaveDialog
    def save_to(path: str) -> None:
        # The platform has asked already whether to replace a file.
        save(path)
        window.close()

    def save_as() -> None:
        (
            ui.save_dialog()
            .file_name("notes.txt")
            .extensions(["txt"])
            .on_confirm(save_to)
            # Without a handler for `cancel`, all stays as it is.
            .open(window)
        )

    def ask() -> None:
        (
            ui.message()
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save…")
            .on_confirm(save_as)
            .reject("Don't save")
            .on_reject(window.close)
            .cancel("Cancel")
            .open(window)
        )

    window.on_close_requested(ask)
    # end: SaveDialog


def menus(ui: Ui, window: Window, is_changed: State[bool]) -> None:
    def save() -> None:
        is_changed.set(False)

    # snippet: Menu
    (
        window.child(
            ui.menu()
            .text("File")
            .child(
                ui.menu_item()
                .text("Save")
                .shortcut("Ctrl+S")
                .enabled(is_changed)
                .on_click(save)
            )
            .child(ui.separator())
            # Asks each window to close, as its button does.
            .child(ui.menu_item().role(MenuRole.QUIT))
        ).child(
            ui.menu()
            .text("Edit")
            .child(ui.menu_item().role(MenuRole.UNDO))
            .child(ui.menu_item().role(MenuRole.REDO))
            .child(ui.separator())
            .child(ui.menu_item().role(MenuRole.CUT))
            .child(ui.menu_item().role(MenuRole.COPY))
            .child(ui.menu_item().role(MenuRole.PASTE))
        )
    )
    # end: Menu


def menu_item(ui: Ui) -> MenuItem:
    # snippet: MenuItem
    wraps = ui.state(True)
    item = (
        ui.menu_item()
        .text("Wrap lines")
        .checked(wraps)
        # `checked` shows a mark and nothing else: the handler changes it.
        .on_click(lambda: wraps.update(lambda on: not on))
    )
    # end: MenuItem
    return item


def select(ui: Ui) -> Select:
    # snippet: Select
    paper = ui.state("A4")
    format = (
        ui.select()
        .id("format")
        .accessible_label("Paper")
        .options(["A4", "Letter", "Legal"])
        .value(paper)
        .on_change(paper.set)
    )
    # end: Select
    return format


def radio_group(ui: Ui) -> RadioGroup:
    # snippet: RadioGroup
    sides = ui.state("One")
    printed = (
        ui.radio_group()
        .id("sides")
        .accessible_label("Sides")
        .options(["One", "Both"])
        .value(sides)
        .on_change(sides.set)
    )
    # end: RadioGroup
    return printed


@dataclass(frozen=True)
class File:
    path: str
    name: str
    size: int


def read_folder() -> list[File]:
    return [File("src/main.rs", "main.rs", 12), File("src/lib.rs", "lib.rs", 4)]


opened: list[Sequence[str]] = []


def open_all(paths: Sequence[str]) -> None:
    opened.append(paths)


def table(ui: Ui) -> Table:
    # snippet: Table
    # Each has a key, a text that no other one has.
    files = ui.records(read_folder(), key=lambda file: file.path)
    # The keys of the selected records.
    chosen: State[list[str]] = ui.state([])
    table = (
        ui.table()
        .id("files")
        .accessible_label("Files")
        .multiple(True)
        .child(ui.table_column().text("Name").grow(1))
        .child(ui.table_column().text("Size").width(90))
        .records(files, lambda file: [file.name, f"{file.size} kB"])
        .on_change(chosen.set)
        # Enter, or a double click.
        .on_submit(lambda: open_all(chosen.get()))
    )
    count = files.map(lambda files: f"{len(files)} files")
    # Changes one row, and looks at nothing else.
    files.update("src/main.rs", lambda file: replace(file, size=13))

    # A right click selects the row first, so it is among the chosen ones.
    def delete() -> None:
        for key in chosen.get():
            files.remove(key)

    table.context_menu(ui.menu().child(ui.menu_item().text("Delete").on_click(delete)))
    # end: Table
    ui.label().text(count)
    return table


@dataclass(frozen=True)
class Task:
    key: str
    title: str
    is_done: bool = False


def read_tasks() -> list[Task]:
    return [Task("1", "Buy milk"), Task("2", "Call Ada")]


def task_list(ui: Ui) -> List:
    # snippet: List
    tasks = ui.records(read_tasks(), key=lambda task: task.key)

    # Builds the row of one record, whose signal it gets. `ui.state` is an error in
    # there: what has to last belongs into the record.
    def row(task: Signal[Task]) -> Checkbox:
        return (
            ui.checkbox()
            .text(task.map(lambda task: task.title))
            .checked(task.map(lambda task: task.is_done))
            .on_change(lambda on: tasks.put(replace(task.get(), is_done=on)))
        )

    rows = ui.list().id("tasks").accessible_label("Tasks").grow(1).records(tasks, row)
    # end: List
    return rows


def sorted_table(ui: Ui) -> Table:
    # snippet: TableColumn
    files = ui.records(read_folder(), key=lambda file: file.path)
    name = ui.table_column().id("name").text("Name").grow(1)
    size = ui.table_column().id("size").text("Size").width(90)
    size.text_align(TextAlign.END)

    # The application sorts, and says where the arrow is.
    def sort_by_name() -> None:
        files.sort(key=lambda file: file.name)
        name.sort(SortOrder.ASCENDING)
        size.sort(SortOrder.NONE)

    def sort_by_size() -> None:
        files.sort(key=lambda file: file.size, reverse=True)
        size.sort(SortOrder.DESCENDING)
        name.sort(SortOrder.NONE)

    name.on_click(sort_by_name)
    size.on_click(sort_by_size)
    # end: TableColumn
    table = ui.table().accessible_label("Sorted files").child(name).child(size)
    return table.records(files, lambda file: [file.name, f"{file.size} kB"])


def separator(ui: Ui) -> Separator:
    # snippet: Separator
    line = ui.separator().id("line")
    # end: Separator
    return line


def states(ui: Ui) -> Column:
    # snippet: states
    name = ui.state("")
    is_accepted = ui.state(False)

    # Derived signals are computed, not set. `map` has one input, `combine` two.
    greeting = name.map(lambda name: f"Hello, {name}")
    is_complete = name.combine(
        is_accepted, lambda name, is_accepted: name != "" and is_accepted
    )

    text_input = ui.text_input().accessible_label("Name").value(name)
    text_input.on_change(name.set)
    terms = ui.checkbox().text("I accept the terms").checked(is_accepted)
    terms.on_change(is_accepted.set)

    def clear() -> None:
        name.set("")
        # `update` makes the new value of the present one.
        is_accepted.update(lambda _: False)

    greet = (
        ui.button()
        .text("Greet")
        .enabled(is_complete)
        .on_click(lambda: print("complete:", is_complete.get(), name.get()))
    )
    column = (
        ui.column()
        .child(text_input)
        .child(terms)
        .child(ui.label().text(greeting))
        .child(ui.button().text("Clear").on_click(clear))
        .child(greet)
    )
    # end: states
    return column


def children(ui: Ui) -> Column:
    # snippet: children
    list_ = ui.column().gap(4)
    first = ui.label().text("First")
    second = ui.label().text("Second")
    list_.children([first, second])
    list_.insert(0, ui.label().text("Before the first"))
    # Takes a node out. It keeps its state and can be a child again.
    second.detach()
    list_.child(second)
    # Destroys a node: using it again is an error.
    first.destroy()
    # Destroys all children.
    list_.clear()
    # end: children
    return list_


class Reference(unittest.TestCase):
    def test_every_kind_of_node_runs(self) -> None:
        examples: list[Callable[[Ui], Child]] = [
            column,
            grid,
            scroll_view,
            tabs,
            tab,
            row,
            label,
            button,
            text_input,
            text_area,
            checkbox,
            toggle,
            slider,
            progress_bar,
            image,
            select,
            radio_group,
            table,
            sorted_table,
            task_list,
            separator,
            states,
            children,
        ]

        def interface(ui: Ui) -> Iterator[None]:
            settings_window(ui)
            column_ = ui.column()
            window = ui.window().child(column_)
            column_.child(dialog(ui, window))
            message(ui, window)
            column_.child(open_dialog(ui, window))
            save_dialog(ui, window)
            menus(ui, window, ui.state(True))
            window.child(ui.menu().child(menu_item(ui)))
            for example in examples:
                column_.child(example(ui))
            yield

        errors: list[Error] = []
        support.run(interface, errors.append)
        self.assertEqual(errors, [])

    def test_a_table_of_files(self) -> None:
        """The example of the proposal, as it stands there."""

        def interface(ui: Ui) -> Iterator[None]:
            # fmt: off
            # snippet: records
            files = ui.records(read_folder(), key=lambda file: file.path)
            chosen: State[list[str]] = ui.state([])

            table = (
                ui.table().grow(1)
                .child(ui.table_column().text("Name").grow(1)
                       .on_click(lambda: files.sort(key=lambda file: file.name)))
                .child(ui.table_column().text("Size").width(90).text_align(TextAlign.END)
                       .on_click(lambda: files.sort(key=lambda file: file.size)))
                .records(files, lambda file: [file.name, f"{file.size} kB"])
                .on_change(chosen.set)
                .on_submit(lambda: open_all(chosen.get()))
            )

            # It follows the selection and the records.
            size = files.selected(chosen).map(lambda found: sum(f.size for f in found))
            status = ui.label().text(size.map(lambda size: f"{size} kB selected"))

            files.update("src/main.rs", lambda file: replace(file, size=14))
            # end: records
            # fmt: on
            ui.window().child(ui.column().child(table).child(status))
            yield
            yield
            main, lib = "src/main.rs=main.rs|14 kB", "src/lib.rs=lib.rs|4 kB"
            yield from support.until(
                lambda: support.rows(table).endswith(f"{main}, {lib}")
            )
            self.assertTrue(support.rows(table).endswith(f"{main}, {lib}"))
            support.perform(table, "select src/main.rs")
            yield
            # The header of the column "Name".
            support.click_child(table, 0)
            yield
            yield from support.until(
                lambda: support.rows(table).endswith(f"{lib}, *{main}")
            )
            self.assertTrue(support.rows(table).endswith(f"{lib}, *{main}"))
            self.assertIn("14 kB selected", support.described(status))
            opened.clear()
            support.perform(table, "submit")
            yield
            self.assertEqual(opened, [["src/main.rs"]])

        support.run(interface)

    def test_a_list_of_tasks(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            # snippet: list-records
            tasks = ui.records(read_tasks(), key=lambda task: task.key)
            open_ = tasks.map(
                lambda tasks: f"{sum(not task.is_done for task in tasks)} open"
            )

            # The row is built once. What may change is bound to the signal of the
            # record.
            def row(task: Signal[Task]) -> Row:
                def check(is_done: bool) -> None:
                    tasks.update(
                        task.get().key, lambda task: replace(task, is_done=is_done)
                    )

                return (
                    ui.row()
                    .child(
                        ui.checkbox()
                        .text(task.map(lambda task: task.title))
                        .checked(task.map(lambda task: task.is_done))
                        .on_change(check)
                    )
                    .child(
                        ui.button()
                        .text("Remove")
                        .on_click(lambda: tasks.remove(task.get().key))
                    )
                )

            rows = ui.list().row_height(30).height(200).records(tasks, row)

            tasks.put(Task("3", "Water the plants"))
            tasks.sort(key=lambda task: task.title)
            rows.scroll_to("3")
            # end: list-records
            ui.window().child(ui.column().child(rows).child(ui.label().text(open_)))
            yield
            yield from support.until(lambda: support.has_child(rows, 2))
            self.assertTrue(support.has_child(rows, 2))
            self.assertEqual(open_.get(), "3 open")

        support.run(interface)

    def test_the_window_stays_open_the_first_time(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            window = settings_window(ui)
            yield
            support.perform(window, "close")
            yield
            self.assertIn("Close the window", support.described(window))
            output = io.StringIO()
            with redirect_stdout(output):
                support.perform(window, "close")
                yield
                yield
            self.assertEqual(output.getvalue(), "closed\n")

        support.run(interface)

    def test_a_thread_brings_its_result_into_the_interface(self) -> None:
        results: list[str] = []

        def build(ui: Ui) -> None:
            # snippet: threads
            status = ui.state("Loading ...")
            ui.label().text(status)

            def download() -> None:
                # `post` runs the function on the thread of the application. It
                # returns False once that has ended: then stop working.
                ui.post(status.set, "Done")

            threading.Thread(target=download).start()
            # end: threads

            def seen(text: str) -> str:
                results.append(text)
                if text == "Done":
                    ui.quit()
                return text

            ui.window().child(ui.label().text(status.map(seen)))

        App("dev.nativane.Reference").run(build)
        self.assertEqual(results[-1], "Done")

    def test_wrong_calls_are_raised_together_or_go_to_the_handler(self) -> None:
        # snippet: errors
        # Two wrong calls: the use of a destroyed node, and a value out of range.
        def build(ui: Ui) -> None:
            gone = ui.label()
            gone.destroy()
            gone.text("too late")
            ui.window().child(ui.column().gap(-1))

        app = App("dev.nativane.Notes")
        # Gets the errors that arise after the interface was built.
        app.on_error(lambda error: print(error))
        try:
            app.run(build)
        except InterfaceError as wrong:
            # All wrong calls of the build function: nothing was shown.
            for error in wrong.exceptions:
                print(error)
        # end: errors
        with self.assertRaises(InterfaceError) as raised:
            app.run(build)
        self.assertEqual(len(raised.exception.exceptions), 2)

    def test_a_link_is_copied_and_pasted(self) -> None:
        found: list[str] = []

        def build(ui: Ui) -> None:
            # snippet: clipboard
            def copy_link() -> None:
                ui.copy_text("https://nativane.dev")

            address = ui.state("")

            def paste_address() -> None:
                # `take` runs later, once.
                ui.paste_text(take)

            def take(text: str) -> None:
                # Empty without a text, or if the user refuses.
                if text:
                    address.set(text)

            copy = ui.button().text("Copy link").on_click(copy_link)
            paste = ui.button().text("Paste address").on_click(paste_address)
            # end: clipboard
            ui.window().child(ui.row().children([copy, paste]))
            buttons = [copy, paste]

            def go_on() -> None:
                if buttons:
                    # Refused until the button is shown.
                    try:
                        support.perform(buttons[0], "click")
                        del buttons[0]
                    except AssertionError:
                        pass
                elif address.get():
                    found.append(address.get())
                    ui.quit()
                    return
                ui.post(go_on)

            ui.post(go_on)

        App("dev.nativane.Reference").run(build)
        self.assertEqual(found, ["https://nativane.dev"])

    def test_quitting_closes_every_window(self) -> None:
        closed: list[str] = []

        def build(ui: Ui) -> None:
            # snippet: quit
            quit_ = ui.button().text("Quit").on_click(ui.quit)
            # end: quit
            ui.window().on_closed(lambda: closed.append("first")).child(quit_)
            ui.window().on_closed(lambda: closed.append("second"))

            def click() -> None:
                # Refused until the button is shown.
                try:
                    support.perform(quit_, "click")
                except AssertionError:
                    ui.post(click)

            ui.post(click)

        # It returns only because the click has ended the application.
        App("dev.nativane.Reference").run(build)
        self.assertEqual(closed, ["first", "second"])


@unittest.skipUnless(HAS_GTK, "the library has no GTK")
class PlatformWidget(unittest.TestCase):
    def test_a_widget_of_gtk_is_shown(self) -> None:
        def volume(ui: Ui) -> Column:
            # snippet: NativeHost
            # The GTK of this module, in the version that Nativane uses.
            from nativane.gtk import Gtk

            volume = ui.state(50.0)
            scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
            # What happens in the widget comes into the interface through a state.
            scale.connect("value-changed", lambda scale: volume.set(scale.get_value()))
            # A widget asks for little space, so say what it gets.
            host = (
                ui.native_host()
                .id("volume")
                .accessible_label("Volume")
                .width(200)
                .content(scale)
                # And the state into the widget.
                .follow(volume, scale.set_value)
            )
            # end: NativeHost
            label = ui.label().text(volume.map(lambda volume: f"{volume:.0f} %"))
            return ui.column().child(host).child(label)

        def interface(ui: Ui) -> Iterator[None]:
            ui.window().child(volume(ui))
            yield

        errors: list[Error] = []
        support.run(interface, errors.append)
        self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()
