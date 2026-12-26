//! What the handlers of a scenario have been told, for the check to see.

use std::fmt::Display;

use nativane::{Label, State, Ui};

/// The handlers of a scenario write each event into it, and the check reads it
/// through the inspection: it is the text of an invisible Label, which takes no
/// part in the layout. [`Driver`](crate::Driver) compares it after each action,
/// so a handler that does not run, or runs once too often, is a difference.
#[derive(Clone, Copy)]
pub struct Log {
    ui: Ui,
    lines: State<String>,
}

impl Log {
    /// The id of the Label.
    pub(crate) const ID: &str = "log";

    /// An empty log.
    pub fn new(ui: Ui) -> Log {
        let lines = ui.state(String::new());
        Log { ui, lines }
    }

    /// The Label. It has to be somewhere in a window.
    pub fn label(&self) -> Label {
        self.ui.label().id(Log::ID).visible(false).text(self.lines)
    }

    /// Says that the handler of `event` at the node `id` runs. Both are written
    /// as in the spec: `save.click`.
    pub fn event(&self, id: &str, event: &str) {
        self.write(format!("{id}.{event}"));
    }

    /// The same for an event that carries a value: `name.change: Ada`.
    pub fn event_with(&self, id: &str, event: &str, value: impl Display) {
        self.write(format!("{id}.{event}: {value}"));
    }

    fn write(&self, line: String) {
        self.lines.update(|lines| {
            lines.push_str(&line);
            lines.push('\n');
        });
    }
}
