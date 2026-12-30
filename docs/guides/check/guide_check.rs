//! The program of the guide "Check an application": it splits a bill. This is
//! how it is after the guide has repaired `guide_check_first`.

use nativane::{Align, App, RunError, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideCheck").run(build)
}

fn build(ui: Ui) {
    let amount = ui.state("40".to_owned());
    let people = ui.state("2".to_owned());
    let has_tip = ui.state(false);

    // snippet: share
    // The tip is an input of the signal, so a click on it computes anew.
    let share = amount
        .combine(&people, |amount, people| {
            let amount: f64 = amount.trim().parse().unwrap_or(0.0);
            amount / people.parse().unwrap_or(1.0)
        })
        .combine(&has_tip, |share, has_tip| {
            let tip = if *has_tip { 1.1 } else { 1.0 };
            format!("Each pays {:.2}", share * tip)
        });
    // end: share

    // snippet: amount
    let amount_field = ui
        .text_input()
        .id("amount")
        .accessible_label("Amount")
        .grow(1)
        .value(amount)
        .on_change(move |text| amount.set(text));
    // end: amount
    let people_field = ui
        .select()
        .id("people")
        .accessible_label("People")
        .options(["1", "2", "3", "4"])
        .value(people)
        .on_change(move |chosen| people.set(chosen));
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
