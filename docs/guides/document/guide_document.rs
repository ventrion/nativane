//! The program of the guide "A document": a small text editor.

use nativane::{Align, App, MenuRole, RunError, State, Ui, Window};

// snippet: document
/// What the application knows. `Copy`, so every handler can have it.
#[derive(Clone, Copy)]
struct Document {
    ui: Ui,
    window: Window,
    text: State<String>,
    /// The path of the file, or empty before there is one.
    path: State<String>,
    is_changed: State<bool>,
}
// end: document

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideDocument").run(build)
}

fn build(ui: Ui) {
    let doc = Document {
        ui,
        window: ui.window().id("main").width(480).height(320),
        text: ui.state(String::new()),
        path: ui.state(String::new()),
        is_changed: ui.state(false),
    };

    // snippet: window
    let text = ui
        .text_area()
        .id("text")
        .accessible_label("Text")
        .grow(1)
        .value(doc.text)
        .on_change(move |text| {
            doc.text.set(text);
            doc.is_changed.set(true);
        })
        .focus();
    let title = doc.path.combine(&doc.is_changed, |path, is_changed| {
        let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let name = if name.is_empty() { "Untitled" } else { name };
        let mark = if *is_changed { " (changed)" } else { "" };
        format!("{name}{mark}")
    });
    let content = ui.column().padding(8).align(Align::Stretch).child(text);
    doc.window.title(title).child(content);
    // end: window

    // snippet: menu
    let item = |id, text, keys| ui.menu_item().id(id).text(text).shortcut(keys);
    let menu = ui
        .menu()
        .text("File")
        .child(item("menu-new", "New", "Ctrl+N").on_click(move || doc.leave(Document::clear)))
        .child(item("menu-open", "Open…", "Ctrl+O").on_click(move || doc.leave(Document::open)))
        .child(item("menu-save", "Save", "Ctrl+S").on_click(move || doc.save(|_| {})))
        .child(ui.separator())
        .child(ui.menu_item().id("menu-quit").role(MenuRole::Quit));
    doc.window.child(menu);
    // end: menu

    // snippet: close
    // The button of the window and "Quit" both ask here.
    doc.window
        .on_close_requested(move || doc.leave(Document::close));
    // end: close
}

impl Document {
    // snippet: leave
    /// Asks what to do with changes, if there are any, and then goes on.
    fn leave(self, then: fn(Document)) {
        if !self.is_changed.get() {
            return then(self);
        }
        self.ui
            .message()
            .id("unsaved")
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm(move || self.save(then))
            .reject("Don't save")
            .on_reject(move || then(self))
            .cancel("Cancel")
            .open(self.window);
    }

    fn close(self) {
        self.window.close();
    }

    fn clear(self) {
        self.show(String::new(), String::new());
    }
    // end: leave

    // snippet: save
    fn save(self, then: fn(Document)) {
        let path = self.path.get();
        if !path.is_empty() {
            return self.write(path, then);
        }
        self.ui
            .save_dialog()
            .id("save-dialog")
            .file_name("note.txt")
            .extensions(["txt"])
            .on_confirm(move |path| self.write(path, then))
            .open(self.window);
    }

    fn write(self, path: String, then: fn(Document)) {
        match std::fs::write(&path, self.text.get()) {
            Ok(()) => {
                self.path.set(path);
                self.is_changed.set(false);
                then(self);
            }
            Err(error) => self.tell("Cannot save the file", &error.to_string()),
        }
    }
    // end: save

    // snippet: open
    fn open(self) {
        self.ui
            .open_dialog()
            .id("open-dialog")
            .extensions(["txt"])
            .on_confirm(move |paths| paths.into_iter().for_each(|path| self.read(path)))
            .open(self.window);
    }

    fn read(self, path: String) {
        match std::fs::read_to_string(&path) {
            Ok(text) => self.show(text, path),
            Err(error) => self.tell("Cannot open the file", &error.to_string()),
        }
    }

    fn show(self, text: String, path: String) {
        self.text.set(text);
        self.path.set(path);
        self.is_changed.set(false);
    }

    fn tell(self, title: &str, text: &str) {
        let message = self.ui.message().id("error").title(title).text(text);
        message.open(self.window);
    }
    // end: open
}
