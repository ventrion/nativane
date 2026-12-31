//! A number that the application and its user change.

// snippet: program
use nativane::{App, RunError};
use nativane_sample::stepper;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Sample").run(|ui| {
        let amount = ui.state(3.0);
        let number = stepper(ui)
            .id("number")
            .accessible_label("Number")
            .amount(amount)
            .on_change(move |now| amount.set(now));
        let text = amount.map(|now| format!("The number is {now}"));

        ui.window().id("main").title("Sample").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(number)
                .child(ui.label().id("shown").text(text))
                .child(
                    ui.button()
                        .id("ten")
                        .text("Ten")
                        .on_click(move || amount.set(10.0)),
                )
                .child(
                    ui.button()
                        .id("reset")
                        .text("Reset")
                        .on_click(move || _ = number.reset()),
                ),
        );
    })
}
// end: program
