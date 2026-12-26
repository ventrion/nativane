//! Signing up: the state follows what the user enters, and the interface
//! follows the state.

use nativane::{Align, AlignSelf, App, Child, RunError, State, TextInput, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Signup").run(build)
}

fn build(ui: Ui) {
    let name = ui.state(String::new());
    let accepted = ui.state(false);
    let newsletter = ui.state(false);
    let result = ui.state(String::new());

    // Enter in the text field does the same as the button.
    let submit = move || {
        let name = name.get();
        if is_complete(&name, accepted.get()) {
            result.set(format!("Welcome, {}!", name.trim()));
        }
    };

    ui.window().id("main").title("Sign up").width(320).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(
                ui.label()
                    .id("intro")
                    .text("Tell us your name and accept the terms to create your account.")
                    .width(280)
                    .height(20),
            )
            .child(name_field(ui, name).on_submit(submit))
            .child(terms(ui, accepted))
            .child(newsletter_choice(ui, newsletter))
            .child(
                ui.button()
                    .id("submit")
                    .text("Sign up")
                    .align_self(AlignSelf::End)
                    .enabled(name.combine(&accepted, |name, accepted| is_complete(name, *accepted)))
                    .on_click(submit),
            )
            .child(ui.label().id("result").text(result)),
    );
}

fn is_complete(name: &str, accepted: bool) -> bool {
    !name.trim().is_empty() && accepted
}

fn name_field(ui: Ui, name: State<String>) -> TextInput {
    ui.text_input()
        .id("name")
        .accessible_label("Name")
        .placeholder("Your name")
        .value(name)
        .on_change(move |text| name.set(text))
        .focus()
}

fn terms(ui: Ui, accepted: State<bool>) -> impl Child {
    ui.checkbox()
        .id("terms")
        .text("I accept the terms")
        .checked(accepted)
        .on_change(move |checked| accepted.set(checked))
}

fn newsletter_choice(ui: Ui, wanted: State<bool>) -> impl Child {
    ui.checkbox()
        .id("terms")
        .text("Send me the newsletter")
        .checked(wanted)
        .on_change(move |checked| wanted.set(checked))
}
