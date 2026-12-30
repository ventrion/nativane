//! The program of the guide "A form": signing up for a course.

use nativane::{Align, AlignSelf, App, Grid, RunError, Signal, State, TextInput, Ui};

// snippet: main
fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideForm").run(build)
}
// end: main

fn build(ui: Ui) {
    // snippet: state
    let name = ui.state(String::new());
    let email = ui.state(String::new());
    let course = ui.state(String::new());
    // Whether the button was pressed. Before that, nothing is missing yet.
    let is_sent = ui.state(false);
    let result = ui.state(String::new());
    // end: state

    // snippet: window
    let form = ui.grid().columns(2).gap(8).align(Align::Center);
    let column = ui.column().padding(16).gap(12).align(Align::Stretch);
    let window = ui.window().id("main").title("Sign up").width(360);
    window.child(column.child(form));
    // end: window

    // snippet: fields
    let name_field = text_field(ui, "name", "Name", name).focus();
    let email_field = text_field(ui, "email", "Email", email);
    let course_field = ui
        .select()
        .id("course")
        .accessible_label("Course")
        .options(["Cooking", "Drawing", "Gardening"])
        .grow(1)
        .value(course)
        .on_change(move |chosen| course.set(chosen));
    // end: fields

    // snippet: missing
    let no_name = is_sent.combine(&name, |sent, name| *sent && name.trim().is_empty());
    let no_email = is_sent.combine(&email, |sent, email| *sent && !email.contains('@'));
    let no_course = is_sent.combine(&course, |sent, course| *sent && course.is_empty());

    add_row(ui, form, "Name", name_field);
    name_field.accessible_description(add_hint(ui, form, "name-hint", "Enter your name.", no_name));
    add_row(ui, form, "Email", email_field);
    email_field.accessible_description(add_hint(
        ui,
        form,
        "email-hint",
        "Enter an email address.",
        no_email,
    ));
    add_row(ui, form, "Course", course_field);
    course_field.accessible_description(add_hint(
        ui,
        form,
        "course-hint",
        "Choose a course.",
        no_course,
    ));
    // end: missing

    // snippet: send
    let send = move || {
        is_sent.set(true);
        result.set(String::new());
        if name.get().trim().is_empty() {
            name_field.focus();
        } else if !email.get().contains('@') {
            email_field.focus();
        } else if course.get().is_empty() {
            course_field.focus();
        } else {
            let (name, course) = (name.get(), course.get());
            result.set(format!(
                "Thank you, {}. Your course: {course}.",
                name.trim()
            ));
        }
    };
    let button = ui
        .button()
        .id("send")
        .text("Sign up")
        .primary(true)
        .align_self(AlignSelf::End)
        .on_click(send);
    column
        .child(button)
        .child(ui.label().id("result").text(result));
    // end: send
}

// snippet: rows
/// A label and its field: one row of the grid.
fn add_row(ui: Ui, form: Grid, label: &str, field: impl nativane::Child) {
    form.child(ui.label().text(label)).child(field);
}

/// A row below a field that says what is missing there. Returns what a screen
/// reader is to read with the field: the same line, while it is shown.
fn add_hint(
    ui: Ui,
    form: Grid,
    id: &str,
    text: &'static str,
    is_missing: Signal<bool>,
) -> Signal<String> {
    let hint = ui.label().id(id).text(text).column_span(2);
    form.child(hint.visible(is_missing.clone()));
    is_missing.map(move |missing| String::from(if *missing { text } else { "" }))
}
// end: rows

// snippet: text-field
fn text_field(ui: Ui, id: &str, label: &str, value: State<String>) -> TextInput {
    ui.text_input()
        .id(id)
        .accessible_label(label)
        .grow(1)
        .value(value)
        .on_change(move |text| value.set(text))
}
// end: text-field
