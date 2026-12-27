//! The collection of errors.

use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;

use nativane::{App, RunError, State, Ui};
use nativane_conformance::Log;

use crate::scenarios::button;

/// An interface with mistakes, each in a line of its own and in this order: the
/// program must end with a failure and print all of them, and the error of the
/// function that builds the interface.
pub(crate) fn errors(ui: Ui) -> Result<(), Box<dyn Error + Send + Sync>> {
    let window = ui.window();
    let column = ui.column();
    window.child(column);
    let gone = ui.button();
    gone.destroy();
    let count = ui.state(0);
    let other = ui.state(0);

    ui.checkbox().width(-4);
    ui.text_input().height(-3);
    ui.label().min_width(-2);
    ui.row().gap(-8);
    column.padding(-1);
    gone.text("too late");
    window.child(ui.label());
    // A closure that computes must not set a state.
    let _unused = count.map(move |&n| {
        other.set(1);
        n
    });
    Err("the application's own error".into())
}

/// An interface without a window, which would never end.
pub(crate) fn no_window(ui: Ui) {
    ui.label().text("Alone");
}

/// Mistakes made while the application runs: they reach the error handler, and
/// the application goes on. The handler adds each error as a line to the text
/// of the label `errors`.
pub(crate) fn later_errors(app: App) -> Result<(), RunError> {
    // The handler is set before the interface is built.
    let shared = Rc::new(Cell::new(None::<(State<String>, nativane::Column)>));
    let slot = Rc::clone(&shared);
    let app = app.on_error(move |error| {
        let Some((errors, column)) = slot.get() else {
            return;
        };
        errors.update(|all| all.push_str(&format!("{error}\n")));
        // A mistake of the handler itself is printed, and not given to it.
        if error.to_string().contains("width") {
            column.padding(-1);
        }
    });
    app.run(move |ui| {
        let log = Log::new(ui);
        let errors = ui.state(String::new());
        let is_wrong = ui.state(false);
        let column = ui.column();
        shared.set(Some((errors, column)));

        let gone = ui.button();
        gone.destroy();
        // The mistake of a later value of a signal.
        let row = ui
            .row()
            .gap(is_wrong.map(|&wrong| if wrong { -1.0 } else { 2.0 }));
        let status = ui.label().id("status").text("started");
        let buttons = [
            button(ui, log, "wrong", move || {
                column.gap(-1);
            }),
            button(ui, log, "gone", move || {
                gone.text("x");
            }),
            button(ui, log, "signal", move || is_wrong.set(true)),
            // The error handler makes a mistake when it gets this one.
            button(ui, log, "inner", move || {
                status.width(-1);
            }),
            button(ui, log, "more", move || {
                status.text("still here");
            }),
        ];
        ui.window().id("main").child(
            column
                .children(buttons)
                .child(row)
                .child(status)
                .child(ui.label().id("errors").text(errors))
                .child(log.label()),
        );
    })
}

// `failing_handler`, for a language in which a handler can fail, by raising or
// panicking: the handler of the button `fail` writes "before" to the label
// `did`, and then fails with the message "the handler fails". The error handler
// adds the error to the label `errors`, as in `later_errors`, and the button
// `more` sets the text of the label `status` to "still here". The log gets
// `fail.click` and `more.click`.
