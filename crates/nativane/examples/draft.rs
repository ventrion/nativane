//! A first try at the window of `tasks`, with the mistakes that are easy to
//! make. The skill for coding agents shows what `nativane issues` says about
//! it, so it stays as it is: a text input without a name, rows whose buttons
//! share one id, and a label that is too low for its text.

use nativane::{Align, App, RunError, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Draft").run(build)
}

fn build(ui: Ui) {
    let row = |title: &str| {
        ui.row()
            .gap(8)
            .align(Align::Center)
            .child(ui.checkbox().text(title).grow(1))
            .child(ui.button().id("remove").text("Remove"))
    };

    ui.window().id("main").title("Tasks").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(
                ui.label()
                    .id("hint")
                    .height(20)
                    .text("Type a task and press Enter. Tick it off when you have done it."),
            )
            .child(ui.text_input().id("new"))
            .child(row("Buy milk"))
            .child(row("Call Ada")),
    );
}
