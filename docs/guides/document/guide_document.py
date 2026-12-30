"""The program of the guide "A document": a small text editor."""

from collections.abc import Callable
from pathlib import Path

from nativane import Align, App, MenuItem, MenuRole, Ui


# snippet: document
class Document:
    """What the application knows, and what it can do with it."""

    def __init__(self, ui: Ui) -> None:
        self.ui = ui
        self.window = ui.window().id("main").width(480).height(320)
        self.text = ui.state("")
        # The path of the file, or empty before there is one.
        self.path = ui.state("")
        self.is_changed = ui.state(False)

    # end: document

    # snippet: leave
    def leave(self, then: Callable[[], object]) -> None:
        """Asks what to do with changes, if there are any, and then goes on."""
        if not self.is_changed.get():
            then()
            return
        (
            self.ui.message()
            .id("unsaved")
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm(lambda: self.save(then))
            .reject("Don't save")
            .on_reject(then)
            .cancel("Cancel")
            .open(self.window)
        )

    def clear(self) -> None:
        self.show("", "")

    # end: leave

    # snippet: save
    def save(self, then: Callable[[], object] = lambda: None) -> None:
        if self.path.get():
            self.write(self.path.get(), then)
            return
        (
            self.ui.save_dialog()
            .id("save-dialog")
            .file_name("note.txt")
            .extensions(["txt"])
            .on_confirm(lambda path: self.write(path, then))
            .open(self.window)
        )

    def write(self, path: str, then: Callable[[], object]) -> None:
        try:
            # Not the line ends of the platform, but those of the text.
            Path(path).write_text(self.text.get(), encoding="utf-8", newline="")
        except OSError as error:
            self.tell("Cannot save the file", str(error))
            return
        self.path.set(path)
        self.is_changed.set(False)
        then()

    # end: save

    # snippet: open
    def open(self) -> None:
        (
            self.ui.open_dialog()
            .id("open-dialog")
            .extensions(["txt"])
            .on_confirm(lambda paths: self.read(paths[0]))
            .open(self.window)
        )

    def read(self, path: str) -> None:
        try:
            text = Path(path).read_text(encoding="utf-8")
        except (OSError, UnicodeError) as error:
            self.tell("Cannot open the file", str(error))
            return
        self.show(text, path)

    def show(self, text: str, path: str) -> None:
        self.text.set(text)
        self.path.set(path)
        self.is_changed.set(False)

    def tell(self, title: str, text: str) -> None:
        self.ui.message().id("error").title(title).text(text).open(self.window)

    # end: open


def build(ui: Ui) -> None:
    doc = Document(ui)

    # snippet: window
    def change(text: str) -> None:
        doc.text.set(text)
        doc.is_changed.set(True)

    text = (
        ui.text_area()
        .id("text")
        .accessible_label("Text")
        .grow(1)
        .value(doc.text)
        .on_change(change)
        .focus()
    )

    def title(path: str, is_changed: bool) -> str:
        mark = " (changed)" if is_changed else ""
        return (Path(path).name or "Untitled") + mark

    content = ui.column().padding(8).align(Align.STRETCH).child(text)
    doc.window.title(doc.path.combine(doc.is_changed, title)).child(content)
    # end: window

    # snippet: menu
    def item(id: str, text: str, keys: str, then: Callable[[], object]) -> MenuItem:
        return ui.menu_item().id(id).text(text).shortcut(keys).on_click(then)

    doc.window.child(
        ui.menu()
        .text("File")
        .child(item("menu-new", "New", "Ctrl+N", lambda: doc.leave(doc.clear)))
        .child(item("menu-open", "Open…", "Ctrl+O", lambda: doc.leave(doc.open)))
        .child(item("menu-save", "Save", "Ctrl+S", doc.save))
        .child(ui.separator())
        .child(ui.menu_item().id("menu-quit").role(MenuRole.QUIT))
    )
    # end: menu

    # snippet: close
    # The button of the window and "Quit" both ask here.
    doc.window.on_close_requested(lambda: doc.leave(doc.window.close))
    # end: close


if __name__ == "__main__":
    App("dev.nativane.GuideDocument").run(build)
