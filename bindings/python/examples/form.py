"""A form: the state follows what the user enters, and the interface follows the
state."""

from nativane import Align, AlignSelf, App, Checkbox, State, TextInput, Ui


def build(ui: Ui) -> None:
    name = ui.state("")
    accepted = ui.state(False)
    result = ui.state("")

    # Enter in the text field does the same as the button.
    def submit() -> None:
        if is_complete(name.get(), accepted.get()):
            result.set(f"Welcome, {name.get().strip()}!")

    ui.window().id("main").title("Sign up").width(320).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(name_field(ui, name).on_submit(submit))
        .child(terms(ui, accepted))
        .child(
            ui.button()
            .id("submit")
            .text("Sign up")
            .align_self(AlignSelf.END)
            .enabled(name.combine(accepted, is_complete))
            .on_click(submit)
        )
        .child(ui.label().id("result").text(result))
    )


def is_complete(name: str, accepted: bool) -> bool:
    return name.strip() != "" and accepted


def name_field(ui: Ui, name: State[str]) -> TextInput:
    return (
        ui.text_input()
        .id("name")
        .accessible_label("Name")
        .placeholder("Your name")
        .value(name)
        .on_change(name.set)
        .focus()
    )


def terms(ui: Ui, accepted: State[bool]) -> Checkbox:
    return (
        ui.checkbox()
        .id("terms")
        .text("I accept the terms")
        .checked(accepted)
        .on_change(accepted.set)
    )


if __name__ == "__main__":
    App("dev.nativane.Form").run(build)
