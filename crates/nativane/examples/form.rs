//! A form: the state follows what the user enters, and the interface follows
//! the state.

use std::error::Error;

use nativane::{Align, AlignSelf, App, Child, RunError, State, TextInput, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Form").run(build)
}

fn build(ui: &Ui) -> Result<(), Box<dyn Error>> {
    let name = ui.state(String::new());
    let accepted = ui.state(false);
    let result = ui.state(String::new());
    let is_complete = name.combine(&accepted, |name, accepted| {
        !name.trim().is_empty() && *accepted
    })?;

    // Enter in the text field does the same as the button.
    let submit = {
        let (name, is_complete, result) = (name.clone(), is_complete.clone(), result.clone());
        move || {
            if is_complete.get() {
                result.set(format!("Welcome, {}!", name.get().trim()))?;
            }
            Ok(())
        }
    };

    ui.window().id("main").title("Sign up").width(320).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(name_field(ui, &name).on_submit(submit.clone()))
            .child(terms(ui, &accepted))
            .child(
                ui.button()
                    .id("submit")
                    .text("Sign up")
                    .align_self(AlignSelf::End)
                    .enabled(is_complete)
                    .on_click(submit),
            )
            .child(ui.label().id("result").text(result)),
    );
    Ok(())
}

fn name_field(ui: &Ui, name: &State<String>) -> TextInput {
    let entered = name.clone();
    ui.text_input()
        .id("name")
        .accessible_label("Name")
        .placeholder("Your name")
        .value(name)
        .on_change(move |text| entered.set(text))
        .focus()
}

fn terms(ui: &Ui, accepted: &State<bool>) -> impl Child {
    let entered = accepted.clone();
    ui.checkbox()
        .id("terms")
        .text("I accept the terms")
        .checked(accepted)
        .on_change(move |checked| entered.set(checked))
}
