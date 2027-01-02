// The program of the guide "A form": signing up for a course.

import {
  run,
  type Child,
  type Grid,
  type Signal,
  type State,
  type TextInput,
  type Ui,
} from "nativane";

function build(ui: Ui): void {
  // snippet: state
  const name = ui.state("");
  const email = ui.state("");
  const course = ui.state("");
  // Whether the button was pressed. Before that, nothing is missing yet.
  const isSent = ui.state(false);
  const result = ui.state("");
  // end: state

  // snippet: window
  const form = ui.grid().columns(2).gap(8).align("center");
  const column = ui.column().padding(16).gap(12).align("stretch");
  const window = ui.window().id("main").title("Sign up").width(360);
  window.child(column.child(form));
  // end: window

  // snippet: fields
  const nameField = textField(ui, "name", name).focus();
  const emailField = textField(ui, "email", email);
  const courseField = ui.select()
    .id("course")
    .options(["Cooking", "Drawing", "Gardening"])
    .grow(1)
    .value(course)
    .onChange((chosen) => course.set(chosen));
  // end: fields

  // snippet: missing
  const noName = isSent.combine(name, (sent, name) => sent && name.trim() === "");
  const noEmail = isSent.combine(email, (sent, email) => sent && !email.includes("@"));
  const noCourse = isSent.combine(course, (sent, course) => sent && course === "");

  addRow(ui, form, "Name", nameField);
  nameField.accessibleDescription(addHint(ui, form, "name-hint", "Enter your name.", noName));
  addRow(ui, form, "Email", emailField);
  emailField.accessibleDescription(
    addHint(ui, form, "email-hint", "Enter an email address.", noEmail),
  );
  addRow(ui, form, "Course", courseField);
  courseField.accessibleDescription(
    addHint(ui, form, "course-hint", "Choose a course.", noCourse),
  );
  // end: missing

  // snippet: send
  const send = () => {
    isSent.set(true);
    result.set("");
    if (name.get().trim() === "") nameField.focus();
    else if (!email.get().includes("@")) emailField.focus();
    else if (course.get() === "") courseField.focus();
    else result.set(`Thank you, ${name.get().trim()}. Your course: ${course.get()}.`);
  };

  const button = ui.button()
    .id("send")
    .text("Sign up")
    .primary(true)
    .alignSelf("end")
    .onClick(send);
  column.child(button).child(ui.label().id("result").text(result));
  // end: send
}

// snippet: rows
/** A label and the field that it names: one row of the grid. */
function addRow(ui: Ui, form: Grid, label: string, field: Child): void {
  form.child(ui.label().text(label).names(field)).child(field);
}

/**
 * A row below a field that says what is missing there. Returns what a screen reader is to
 * read with the field: the same line, while it is shown.
 */
function addHint(
  ui: Ui,
  form: Grid,
  id: string,
  text: string,
  isMissing: Signal<boolean>,
): Signal<string> {
  const hint = ui.label().id(id).text(text).columnSpan(2);
  form.child(hint.visible(isMissing));
  return isMissing.map((missing) => (missing ? text : ""));
}
// end: rows

// snippet: text-field
function textField(ui: Ui, id: string, value: State<string>): TextInput {
  return ui.textInput()
    .id(id)
    .grow(1)
    .value(value)
    .onChange((text) => value.set(text));
}
// end: text-field

// snippet: main
await run("dev.nativane.GuideForm", build);
// end: main
