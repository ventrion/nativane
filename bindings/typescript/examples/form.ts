// A form: the state follows what the user enters, and the interface follows the state.

import { run, type State, type Ui } from "nativane";

function isComplete(name: string, accepted: boolean): boolean {
  return name.trim() !== "" && accepted;
}

function nameField(ui: Ui, name: State<string>) {
  return ui.textInput()
    .id("name")
    .accessibleLabel("Name")
    .placeholder("Your name")
    .value(name)
    .onChange((text) => name.set(text))
    .focus();
}

function terms(ui: Ui, accepted: State<boolean>) {
  return ui.checkbox()
    .id("terms")
    .text("I accept the terms")
    .checked(accepted)
    .onChange((isChecked) => accepted.set(isChecked));
}

await run("dev.nativane.Form", (ui) => {
  const name = ui.state("");
  const accepted = ui.state(false);
  const result = ui.state("");

  // Enter in the text field does the same as the button.
  const submit = () => {
    if (isComplete(name.get(), accepted.get())) result.set(`Welcome, ${name.get().trim()}!`);
  };

  ui.window().id("main").title("Sign up").width(320).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(nameField(ui, name).onSubmit(submit))
      .child(terms(ui, accepted))
      .child(
        ui.button()
          .id("submit")
          .text("Sign up")
          .alignSelf("end")
          .enabled(name.combine(accepted, isComplete))
          .onClick(submit),
      )
      .child(ui.label().id("result").text(result)),
  );
});
