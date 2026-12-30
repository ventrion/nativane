"""The program of the guide "A form": signing up for a course."""

from nativane import Align, AlignSelf, App, Child, Grid, Signal, State, TextInput, Ui


def build(ui: Ui) -> None:
    # snippet: state
    name = ui.state("")
    email = ui.state("")
    course = ui.state("")
    # Whether the button was pressed. Before that, nothing is missing yet.
    is_sent = ui.state(False)
    result = ui.state("")
    # end: state

    # snippet: window
    form = ui.grid().columns(2).gap(8).align(Align.CENTER)
    column = ui.column().padding(16).gap(12).align(Align.STRETCH)
    window = ui.window().id("main").title("Sign up").width(360)
    window.child(column.child(form))
    # end: window

    # snippet: fields
    name_field = text_field(ui, "name", "Name", name).focus()
    email_field = text_field(ui, "email", "Email", email)
    course_field = (
        ui.select()
        .id("course")
        .accessible_label("Course")
        .options(["Cooking", "Drawing", "Gardening"])
        .grow(1)
        .value(course)
        .on_change(course.set)
    )
    # end: fields

    # snippet: missing
    no_name = is_sent.combine(name, lambda sent, name: sent and not name.strip())
    no_email = is_sent.combine(email, lambda sent, email: sent and "@" not in email)
    no_course = is_sent.combine(course, lambda sent, course: sent and not course)

    add_row(ui, form, "Name", name_field)
    name_field.accessible_description(
        add_hint(ui, form, "name-hint", "Enter your name.", no_name)
    )
    add_row(ui, form, "Email", email_field)
    email_field.accessible_description(
        add_hint(ui, form, "email-hint", "Enter an email address.", no_email)
    )
    add_row(ui, form, "Course", course_field)
    course_field.accessible_description(
        add_hint(ui, form, "course-hint", "Choose a course.", no_course)
    )
    # end: missing

    # snippet: send
    def send() -> None:
        is_sent.set(True)
        result.set("")
        if not name.get().strip():
            name_field.focus()
        elif "@" not in email.get():
            email_field.focus()
        elif not course.get():
            course_field.focus()
        else:
            result.set(f"Thank you, {name.get().strip()}. Your course: {course.get()}.")

    button = (
        ui.button()
        .id("send")
        .text("Sign up")
        .primary(True)
        .align_self(AlignSelf.END)
        .on_click(send)
    )
    column.child(button).child(ui.label().id("result").text(result))
    # end: send


# snippet: rows
def add_row(ui: Ui, form: Grid, label: str, field: Child) -> None:
    """A label and its field: one row of the grid."""
    form.child(ui.label().text(label)).child(field)


def add_hint(
    ui: Ui, form: Grid, id: str, text: str, is_missing: Signal[bool]
) -> Signal[str]:
    """A row below a field that says what is missing there.

    Returns what a screen reader is to read with the field: the same line,
    while it is shown.
    """
    hint = ui.label().id(id).text(text).column_span(2)
    form.child(hint.visible(is_missing))
    return is_missing.map(lambda missing: text if missing else "")


# end: rows


# snippet: text-field
def text_field(ui: Ui, id: str, label: str, value: State[str]) -> TextInput:
    return (
        ui.text_input()
        .id(id)
        .accessible_label(label)
        .grow(1)
        .value(value)
        .on_change(value.set)
    )


# end: text-field


# snippet: main
if __name__ == "__main__":
    App("dev.nativane.GuideForm").run(build)
# end: main
