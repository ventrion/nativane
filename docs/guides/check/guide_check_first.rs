//! The first try of the program of the guide "Check an application", which
//! splits a bill. It has two faults on purpose, which the guide finds.

use nativane::{Align, App, RunError, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideCheck").run(build)
}

fn build(ui: Ui) {
    let amount = ui.state("40".to_owned());
    let people = ui.state("2".to_owned());
    let has_tip = ui.state(false);

    // snippet: share
    // A fault: every handler has to call this, and that of the tip does not.
    let share = ui.state(String::new());
    let split = move || {
        let amount: f64 = amount.get().trim().parse().unwrap_or(0.0);
        let tip = if has_tip.get() { 1.1 } else { 1.0 };
        let each = amount * tip / people.get().parse().unwrap_or(1.0);
        share.set(format!("Each pays {each:.2}"));
    };
    split();
    // end: share

    // snippet: amount
    // A fault: the label beside the field does not name it.
    let amount_field = ui
        .text_input()
        .id("amount")
        .grow(1)
        .value(amount)
        .on_change(move |text| {
            amount.set(text);
            split();
        });
    // end: amount
    let people_field = ui
        .select()
        .id("people")
        .accessible_label("People")
        .options(["1", "2", "3", "4"])
        .value(people)
        .on_change(move |chosen| {
            people.set(chosen);
            split();
        });
    let tip = ui
        .checkbox()
        .id("tip")
        .text("Add 10% tip")
        .checked(has_tip)
        .on_change(move |is_on| has_tip.set(is_on));

    ui.window()
        .id("main")
        .title("Split the bill")
        .width(360)
        .child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.row()
                        .gap(8)
                        .align(Align::Center)
                        .child(ui.label().text("Amount"))
                        .child(amount_field),
                )
                .child(
                    ui.row()
                        .gap(8)
                        .align(Align::Center)
                        .child(ui.label().text("People"))
                        .child(people_field),
                )
                .child(tip)
                .child(ui.label().id("share").text(share)),
        );
}
