//! A counter.

use nativane::{Align, App, Justify, RunError};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Counter").run(|ui| {
        let count = ui.state(0);
        let reset = count.clone();
        let increment = count.clone();

        ui.window().id("main").title("Counter").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.label()
                        .id("count")
                        .text(count.map(|n| format!("Count: {n}"))),
                )
                .child(
                    ui.row()
                        .gap(8)
                        .justify(Justify::End)
                        .child(
                            ui.button()
                                .id("reset")
                                .text("Reset")
                                .on_click(move || reset.set(0)),
                        )
                        .child(
                            ui.button()
                                .id("increment")
                                .text("Increment")
                                .on_click(move || increment.update(|n| *n += 1)),
                        ),
                ),
        );
        Ok(())
    })
}
