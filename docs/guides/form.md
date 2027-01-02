# A form

<!-- summary: A form that checks what was entered and says where something is missing. -->

At the end you have a window in which a person signs up for a course: a name, an email address and a course to choose. A button sends the form. If something is missing, a line below the field says what.

<!-- picture: guide_form main -->

The program is `guide_form`. It is in [docs/guides/form](form) in Rust, C++, Python, Go, TypeScript and C#. All six do the same and use the same ids. You need a language that you know. You do not need to know Nativane. To add Nativane to a project of your own, read the first section of the reference for [Rust](../../skills/nativane/reference/rust.md#depend-on-it), [C++](../../skills/nativane/reference/cpp.md#build-with-it), [Python](../../skills/nativane/reference/python.md#install-it), [Go](../../skills/nativane/reference/go.md#depend-on-it), [TypeScript](../../skills/nativane/reference/typescript.md#install-it) or [C#](../../skills/nativane/reference/csharp.md#install-it).

## 1. A window with a grid

A form has labels on the left and fields on the right. A `Grid` with two columns does this. It fills its cells row by row, so you add a label, then its field, then the next label. The column of the labels becomes as wide as the widest label.

The window has one child. Here it is a column, which holds the grid and, below it, the button and the result.

<!-- code: window -->

**Rust**

```rust
let form = ui.grid().columns(2).gap(8).align(Align::Center);
let column = ui.column().padding(16).gap(12).align(Align::Stretch);
let window = ui.window().id("main").title("Sign up").width(360);
window.child(column.child(form));
```

**C++**

```cpp
auto form = ui.grid().columns(2).gap(8).align(nativane::align::center);
auto column = ui.column().padding(16).gap(12).align(nativane::align::stretch);
auto window = ui.window().id("main").title("Sign up").width(360);
window.child(column.child(form));
```

**Python**

```python
form = ui.grid().columns(2).gap(8).align(Align.CENTER)
column = ui.column().padding(16).gap(12).align(Align.STRETCH)
window = ui.window().id("main").title("Sign up").width(360)
window.child(column.child(form))
```

**Go**

```go
form := ui.Grid().Columns(2).Gap(8).Align(nativane.AlignCenter)
column := ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch)
window := ui.Window().ID("main").Title("Sign up").Width(360)
window.Child(column.Child(form))
```

**TypeScript**

```ts
const form = ui.grid().columns(2).gap(8).align("center");
const column = ui.column().padding(16).gap(12).align("stretch");
const window = ui.window().id("main").title("Sign up").width(360);
window.child(column.child(form));
```

**C#**

```csharp
var form = ui.Grid().Columns(2).Gap(8).Align(Align.Center);
var column = ui.Column().Padding(16).Gap(12).Align(Align.Stretch);
ui.Window().Id("main").Title("Sign up").Width(360).Child(column.Child(form));
```

<!-- end code -->

The program starts the application and names the function that builds the window. The id of an application has at least two parts, such as `org.example.Signup`.

<!-- code: main -->

**Rust**

```rust
fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideForm").run(build)
}
```

**C++**

```cpp
int main()
{
    return nativane::app("dev.nativane.GuideForm").run(build);
}
```

**Python**

```python
if __name__ == "__main__":
    App("dev.nativane.GuideForm").run(build)
```

**Go**

```go
func main() {
	if err := nativane.NewApp("dev.nativane.GuideForm").Run(build); err != nil {
		log.Fatal(err)
	}
}
```

**TypeScript**

```ts
await run("dev.nativane.GuideForm", build);
```

**C#**

```csharp
new App("dev.nativane.GuideForm").Run(Build);
```

<!-- end code -->

## 2. State

Nativane keeps the interface and your data apart. A state is a value that the interface can follow. When you set a state, everything that follows it changes. You cannot read the text out of a field. You keep it in a state, and the field follows the state.

<!-- code: state -->

**Rust**

```rust
let name = ui.state(String::new());
let email = ui.state(String::new());
let course = ui.state(String::new());
// Whether the button was pressed. Before that, nothing is missing yet.
let is_sent = ui.state(false);
let result = ui.state(String::new());
```

**C++**

```cpp
auto name = ui.state("");
auto email = ui.state("");
auto course = ui.state("");
// Whether the button was pressed. Before that, nothing is missing yet.
auto is_sent = ui.state(false);
auto result = ui.state("");
```

**Python**

```python
name = ui.state("")
email = ui.state("")
course = ui.state("")
# Whether the button was pressed. Before that, nothing is missing yet.
is_sent = ui.state(False)
result = ui.state("")
```

**Go**

```go
name := nativane.NewState(ui, "")
email := nativane.NewState(ui, "")
course := nativane.NewState(ui, "")
// Whether the button was pressed. Before that, nothing is missing yet.
isSent := nativane.NewState(ui, false)
result := nativane.NewState(ui, "")
```

**TypeScript**

```ts
const name = ui.state("");
const email = ui.state("");
const course = ui.state("");
// Whether the button was pressed. Before that, nothing is missing yet.
const isSent = ui.state(false);
const result = ui.state("");
```

**C#**

```csharp
var name = ui.State("");
var email = ui.State("");
var course = ui.State("");
// Whether the button was pressed. Before that, nothing is missing yet.
var isSent = ui.State(false);
var result = ui.State("");
```

<!-- end code -->

## 3. The fields

A text input shows the value of its state. When the user types, the input tells you the new text, and you put it into the state. You need both lines. A control that follows a state and does not set it goes back to the old value.

A function makes the two text fields, so the code for them is written once.

<!-- code: text-field -->

**Rust**

```rust
fn text_field(ui: Ui, id: &str, value: State<String>) -> TextInput {
    ui.text_input()
        .id(id)
        .grow(1)
        .value(value)
        .on_change(move |text| value.set(text))
}
```

**C++**

```cpp
nativane::text_input text_field(nativane::ui ui, const char* id, text_state value)
{
    return ui.text_input()
        .id(id)
        .grow(1)
        .value(value)
        .on_change([=](const std::string& text) { value.set(text); });
}
```

**Python**

```python
def text_field(ui: Ui, id: str, value: State[str]) -> TextInput:
    return ui.text_input().id(id).grow(1).value(value).on_change(value.set)
```

**Go**

```go
func textField(ui nativane.UI, id string, value *nativane.State[string]) nativane.TextInput {
	return ui.TextInput().
		ID(id).
		Grow(1).
		BindValue(value).
		OnChange(value.Set)
}
```

**TypeScript**

```ts
function textField(ui: Ui, id: string, value: State<string>): TextInput {
  return ui.textInput()
    .id(id)
    .grow(1)
    .value(value)
    .onChange((text) => value.set(text));
}
```

**C#**

```csharp
static TextInput TextField(Ui ui, string id, State<string> value) =>
    ui.TextInput().Id(id).Grow(1).Value(value).OnChange(value.Set);
```

<!-- end code -->

A text input has no text of its own that names it. A screen reader and a test need a name. The `Label` beside it in the grid gives it one, as the rows below show.

The course is a `Select`. It shows one of its options. With the value `""` none is chosen, which is right for a new form.

<!-- code: fields -->

**Rust**

```rust
let name_field = text_field(ui, "name", name).focus();
let email_field = text_field(ui, "email", email);
let course_field = ui
    .select()
    .id("course")
    .options(["Cooking", "Drawing", "Gardening"])
    .grow(1)
    .value(course)
    .on_change(move |chosen| course.set(chosen));
```

**C++**

```cpp
auto name_field = text_field(ui, "name", name).focus();
auto email_field = text_field(ui, "email", email);
auto course_field = ui.select()
                        .id("course")
                        .options({"Cooking", "Drawing", "Gardening"})
                        .grow(1)
                        .value(course)
                        .on_change([=](const std::string& chosen) { course.set(chosen); });
```

**Python**

```python
name_field = text_field(ui, "name", name).focus()
email_field = text_field(ui, "email", email)
course_field = (
    ui.select()
    .id("course")
    .options(["Cooking", "Drawing", "Gardening"])
    .grow(1)
    .value(course)
    .on_change(course.set)
)
```

**Go**

```go
nameField := textField(ui, "name", name).Focus()
emailField := textField(ui, "email", email)
courseField := ui.Select().
	ID("course").
	Options("Cooking", "Drawing", "Gardening").
	Grow(1).
	BindValue(course).
	OnChange(course.Set)
```

**TypeScript**

```ts
const nameField = textField(ui, "name", name).focus();
const emailField = textField(ui, "email", email);
const courseField = ui.select()
  .id("course")
  .options(["Cooking", "Drawing", "Gardening"])
  .grow(1)
  .value(course)
  .onChange((chosen) => course.set(chosen));
```

**C#**

```csharp
var nameField = TextField(ui, "name", name).Focus();
var emailField = TextField(ui, "email", email);
var courseField = ui.Select().Id("course").Options("Cooking", "Drawing", "Gardening").Grow(1)
    .Value(course).OnChange(course.Set);
```

<!-- end code -->

## 4. Say what is missing

The form should not complain while the user has not finished. So there is one more state: whether the button was pressed. A line below a field is shown only if the button was pressed and the field is still empty or wrong. It goes away by itself as soon as the field is right.

Each line is a signal that is computed from two states. You do not set it. It is computed again when one of its inputs changes.

<!-- code: missing -->

**Rust**

```rust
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
```

**C++**

```cpp
auto no_name = is_sent.combine(
    name, [](bool sent, const std::string& text) { return sent && is_blank(text); });
auto no_email = is_sent.combine(email, [](bool sent, const std::string& text) {
    return sent && text.find('@') == std::string::npos;
});
auto no_course = is_sent.combine(
    course, [](bool sent, const std::string& text) { return sent && text.empty(); });

add_row(ui, form, "Name", name_field);
name_field.accessible_description(
    add_hint(ui, form, "name-hint", "Enter your name.", no_name));
add_row(ui, form, "Email", email_field);
email_field.accessible_description(
    add_hint(ui, form, "email-hint", "Enter an email address.", no_email));
add_row(ui, form, "Course", course_field);
course_field.accessible_description(
    add_hint(ui, form, "course-hint", "Choose a course.", no_course));
```

**Python**

```python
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
```

**Go**

```go
noName := nativane.Combine(isSent, name, func(sent bool, name string) bool {
	return sent && strings.TrimSpace(name) == ""
})
noEmail := nativane.Combine(isSent, email, func(sent bool, email string) bool {
	return sent && !strings.Contains(email, "@")
})
noCourse := nativane.Combine(isSent, course, func(sent bool, course string) bool {
	return sent && course == ""
})

addRow(ui, form, "Name", nameField)
nameField.BindAccessibleDescription(
	addHint(ui, form, "name-hint", "Enter your name.", noName))
addRow(ui, form, "Email", emailField)
emailField.BindAccessibleDescription(
	addHint(ui, form, "email-hint", "Enter an email address.", noEmail))
addRow(ui, form, "Course", courseField)
courseField.BindAccessibleDescription(
	addHint(ui, form, "course-hint", "Choose a course.", noCourse))
```

**TypeScript**

```ts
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
```

**C#**

```csharp
var noName = isSent.Combine(name, (sent, name) => sent && name.Trim() == "");
var noEmail = isSent.Combine(email, (sent, email) => sent && !email.Contains('@'));
var noCourse = isSent.Combine(course, (sent, course) => sent && course == "");

AddRow(ui, form, "Name", nameField);
nameField.AccessibleDescription(AddHint(ui, form, "name-hint", "Enter your name.", noName));
AddRow(ui, form, "Email", emailField);
emailField.AccessibleDescription(
    AddHint(ui, form, "email-hint", "Enter an email address.", noEmail));
AddRow(ui, form, "Course", courseField);
courseField.AccessibleDescription(
    AddHint(ui, form, "course-hint", "Choose a course.", noCourse));
```

<!-- end code -->

A row of the grid is a label and a field. With `names` the text of the label is the name of the field, also for a screen reader, so it is written once. The line with the problem comes below them and takes both columns. On the screen this puts it under its field. A screen reader does not see that, so the field gets the same line as its `accessible_description`, for as long as the line is shown.

<!-- code: rows -->

**Rust**

```rust
/// A label and the field that it names: one row of the grid.
fn add_row(ui: Ui, form: Grid, label: &str, field: impl nativane::Child + Copy) {
    form.child(ui.label().text(label).names(field)).child(field);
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
```

**C++**

```cpp
// A label and the field that it names: one row of the grid.
void add_row(nativane::ui ui, nativane::grid form, const char* label, nativane::child field)
{
    form.child(ui.label().text(label).names(field)).child(field);
}

// A row below a field that says what is missing there.
// Returns what a screen reader is to read with the field: the same line, while
// it is shown.
nativane::signal<std::string> add_hint(nativane::ui ui, nativane::grid form, const char* id,
    const char* text, nativane::signal<bool> is_missing)
{
    auto hint = ui.label().id(id).text(text).column_span(2);
    form.child(hint.visible(is_missing));
    return is_missing.map([text](bool missing) { return std::string(missing ? text : ""); });
}
```

**Python**

```python
def add_row(ui: Ui, form: Grid, label: str, field: Child) -> None:
    """A label and the field that it names: one row of the grid."""
    form.child(ui.label().text(label).names(field)).child(field)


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
```

**Go**

```go
// addRow adds a label and the field that it names: one row of the grid.
func addRow(ui nativane.UI, form nativane.Grid, label string, field nativane.Child) {
	form.Child(ui.Label().Text(label).Names(field)).Child(field)
}

// addHint adds a row below a field that says what is missing there. It returns
// what a screen reader is to read with the field: the same line, while it is
// shown.
func addHint(ui nativane.UI, form nativane.Grid, id, text string,
	isMissing nativane.Signal[bool]) nativane.Signal[string] {
	hint := ui.Label().ID(id).Text(text).ColumnSpan(2)
	form.Child(hint.BindVisible(isMissing))
	return nativane.Map(isMissing, func(missing bool) string {
		if missing {
			return text
		}
		return ""
	})
}
```

**TypeScript**

```ts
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
```

**C#**

```csharp
// A label and the field that it names: one row of the grid.
static void AddRow(Ui ui, Grid form, string label, IChild field) =>
    form.Children(ui.Label().Text(label).Names(field), field);

// A row below a field that says what is missing there. It returns what a screen reader is to
// read with the field: the same line, while it is shown.
static Signal<string> AddHint(Ui ui, Grid form, string id, string text, Signal<bool> isMissing)
{
    form.Child(ui.Label().Id(id).Text(text).ColumnSpan(2).Visible(isMissing));
    return isMissing.Map(missing => missing ? text : "");
}
```

<!-- end code -->

A hidden child takes no cell. That is why the line may be hidden here: it has a row of its own, and the rows below move up. If you hide one child of a row with two, the cells after it move.

## 5. The button

`primary` makes this the button that Enter presses. The user can type a name, press Enter and see what is missing. The button is always enabled. A disabled button does not say why it is disabled.

When something is missing, the focus moves to the first field with a problem, so the user can type at once.

<!-- code: send -->

**Rust**

```rust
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
```

**C++**

```cpp
auto send = [=] {
    is_sent.set(true);
    result.set("");
    if (is_blank(name.get()))
        name_field.focus();
    else if (email.get().find('@') == std::string::npos)
        email_field.focus();
    else if (course.get().empty())
        course_field.focus();
    else
        result.set("Thank you, " + trimmed(name.get()) + ". Your course: " + course.get()
            + ".");
};
auto button = ui.button()
                  .id("send")
                  .text("Sign up")
                  .primary(true)
                  .align_self(nativane::align_self::end)
                  .on_click(send);
column.child(button).child(ui.label().id("result").text(result));
```

**Python**

```python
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
```

**Go**

```go
send := func() {
	isSent.Set(true)
	result.Set("")
	switch {
	case strings.TrimSpace(name.Get()) == "":
		nameField.Focus()
	case !strings.Contains(email.Get(), "@"):
		emailField.Focus()
	case course.Get() == "":
		courseField.Focus()
	default:
		result.Set("Thank you, " + strings.TrimSpace(name.Get()) +
			". Your course: " + course.Get() + ".")
	}
}
button := ui.Button().
	ID("send").
	Text("Sign up").
	Primary(true).
	AlignSelf(nativane.AlignSelfEnd).
	OnClick(send)
column.Child(button).Child(ui.Label().ID("result").BindText(result))
```

**TypeScript**

```ts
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
```

**C#**

```csharp
var button = ui.Button().Id("send").Text("Sign up").Primary(true).AlignSelf(AlignSelf.End)
    .OnClick(Send);
column.Children(button, ui.Label().Id("result").Text(result));

void Send()
{
    isSent.Value = true;
    result.Value = "";
    if (name.Value.Trim() == "")
    {
        nameField.Focus();
    }
    else if (!email.Value.Contains('@'))
    {
        emailField.Focus();
    }
    else if (course.Value == "")
    {
        courseField.Focus();
    }
    else
    {
        result.Value = $"Thank you, {name.Value.Trim()}. Your course: {course.Value}.";
    }
}
```

<!-- end code -->

## The whole program

<!-- code -->

**Rust**

```rust
//! The program of the guide "A form": signing up for a course.

use nativane::{Align, AlignSelf, App, Grid, RunError, Signal, State, TextInput, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideForm").run(build)
}

fn build(ui: Ui) {
    let name = ui.state(String::new());
    let email = ui.state(String::new());
    let course = ui.state(String::new());
    // Whether the button was pressed. Before that, nothing is missing yet.
    let is_sent = ui.state(false);
    let result = ui.state(String::new());

    let form = ui.grid().columns(2).gap(8).align(Align::Center);
    let column = ui.column().padding(16).gap(12).align(Align::Stretch);
    let window = ui.window().id("main").title("Sign up").width(360);
    window.child(column.child(form));

    let name_field = text_field(ui, "name", name).focus();
    let email_field = text_field(ui, "email", email);
    let course_field = ui
        .select()
        .id("course")
        .options(["Cooking", "Drawing", "Gardening"])
        .grow(1)
        .value(course)
        .on_change(move |chosen| course.set(chosen));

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
}

/// A label and the field that it names: one row of the grid.
fn add_row(ui: Ui, form: Grid, label: &str, field: impl nativane::Child + Copy) {
    form.child(ui.label().text(label).names(field)).child(field);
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

fn text_field(ui: Ui, id: &str, value: State<String>) -> TextInput {
    ui.text_input()
        .id(id)
        .grow(1)
        .value(value)
        .on_change(move |text| value.set(text))
}
```

**C++**

```cpp
// The program of the guide "A form": signing up for a course.

#include <nativane.hpp>

#include <string>

namespace {

using text_state = nativane::state<std::string>;

bool is_blank(const std::string& text)
{
    return text.find_first_not_of(" \t") == std::string::npos;
}

std::string trimmed(const std::string& text)
{
    if (is_blank(text))
        return "";
    const auto start = text.find_first_not_of(" \t");
    return text.substr(start, text.find_last_not_of(" \t") - start + 1);
}

// A label and the field that it names: one row of the grid.
void add_row(nativane::ui ui, nativane::grid form, const char* label, nativane::child field)
{
    form.child(ui.label().text(label).names(field)).child(field);
}

// A row below a field that says what is missing there.
// Returns what a screen reader is to read with the field: the same line, while
// it is shown.
nativane::signal<std::string> add_hint(nativane::ui ui, nativane::grid form, const char* id,
    const char* text, nativane::signal<bool> is_missing)
{
    auto hint = ui.label().id(id).text(text).column_span(2);
    form.child(hint.visible(is_missing));
    return is_missing.map([text](bool missing) { return std::string(missing ? text : ""); });
}

nativane::text_input text_field(nativane::ui ui, const char* id, text_state value)
{
    return ui.text_input()
        .id(id)
        .grow(1)
        .value(value)
        .on_change([=](const std::string& text) { value.set(text); });
}

void build(nativane::ui ui)
{
    auto name = ui.state("");
    auto email = ui.state("");
    auto course = ui.state("");
    // Whether the button was pressed. Before that, nothing is missing yet.
    auto is_sent = ui.state(false);
    auto result = ui.state("");

    auto form = ui.grid().columns(2).gap(8).align(nativane::align::center);
    auto column = ui.column().padding(16).gap(12).align(nativane::align::stretch);
    auto window = ui.window().id("main").title("Sign up").width(360);
    window.child(column.child(form));

    auto name_field = text_field(ui, "name", name).focus();
    auto email_field = text_field(ui, "email", email);
    auto course_field = ui.select()
                            .id("course")
                            .options({"Cooking", "Drawing", "Gardening"})
                            .grow(1)
                            .value(course)
                            .on_change([=](const std::string& chosen) { course.set(chosen); });

    auto no_name = is_sent.combine(
        name, [](bool sent, const std::string& text) { return sent && is_blank(text); });
    auto no_email = is_sent.combine(email, [](bool sent, const std::string& text) {
        return sent && text.find('@') == std::string::npos;
    });
    auto no_course = is_sent.combine(
        course, [](bool sent, const std::string& text) { return sent && text.empty(); });

    add_row(ui, form, "Name", name_field);
    name_field.accessible_description(
        add_hint(ui, form, "name-hint", "Enter your name.", no_name));
    add_row(ui, form, "Email", email_field);
    email_field.accessible_description(
        add_hint(ui, form, "email-hint", "Enter an email address.", no_email));
    add_row(ui, form, "Course", course_field);
    course_field.accessible_description(
        add_hint(ui, form, "course-hint", "Choose a course.", no_course));

    auto send = [=] {
        is_sent.set(true);
        result.set("");
        if (is_blank(name.get()))
            name_field.focus();
        else if (email.get().find('@') == std::string::npos)
            email_field.focus();
        else if (course.get().empty())
            course_field.focus();
        else
            result.set("Thank you, " + trimmed(name.get()) + ". Your course: " + course.get()
                + ".");
    };
    auto button = ui.button()
                      .id("send")
                      .text("Sign up")
                      .primary(true)
                      .align_self(nativane::align_self::end)
                      .on_click(send);
    column.child(button).child(ui.label().id("result").text(result));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideForm").run(build);
}
```

**Python**

```python
"""The program of the guide "A form": signing up for a course."""

from nativane import Align, AlignSelf, App, Child, Grid, Signal, State, TextInput, Ui


def build(ui: Ui) -> None:
    name = ui.state("")
    email = ui.state("")
    course = ui.state("")
    # Whether the button was pressed. Before that, nothing is missing yet.
    is_sent = ui.state(False)
    result = ui.state("")

    form = ui.grid().columns(2).gap(8).align(Align.CENTER)
    column = ui.column().padding(16).gap(12).align(Align.STRETCH)
    window = ui.window().id("main").title("Sign up").width(360)
    window.child(column.child(form))

    name_field = text_field(ui, "name", name).focus()
    email_field = text_field(ui, "email", email)
    course_field = (
        ui.select()
        .id("course")
        .options(["Cooking", "Drawing", "Gardening"])
        .grow(1)
        .value(course)
        .on_change(course.set)
    )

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


def add_row(ui: Ui, form: Grid, label: str, field: Child) -> None:
    """A label and the field that it names: one row of the grid."""
    form.child(ui.label().text(label).names(field)).child(field)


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


def text_field(ui: Ui, id: str, value: State[str]) -> TextInput:
    return ui.text_input().id(id).grow(1).value(value).on_change(value.set)


if __name__ == "__main__":
    App("dev.nativane.GuideForm").run(build)
```

**Go**

```go
// The program of the guide "A form": signing up for a course.
package main

import (
	"log"
	"strings"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	if err := nativane.NewApp("dev.nativane.GuideForm").Run(build); err != nil {
		log.Fatal(err)
	}
}


func build(ui nativane.UI) error {
	name := nativane.NewState(ui, "")
	email := nativane.NewState(ui, "")
	course := nativane.NewState(ui, "")
	// Whether the button was pressed. Before that, nothing is missing yet.
	isSent := nativane.NewState(ui, false)
	result := nativane.NewState(ui, "")

	form := ui.Grid().Columns(2).Gap(8).Align(nativane.AlignCenter)
	column := ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch)
	window := ui.Window().ID("main").Title("Sign up").Width(360)
	window.Child(column.Child(form))

	nameField := textField(ui, "name", name).Focus()
	emailField := textField(ui, "email", email)
	courseField := ui.Select().
		ID("course").
		Options("Cooking", "Drawing", "Gardening").
		Grow(1).
		BindValue(course).
		OnChange(course.Set)

	noName := nativane.Combine(isSent, name, func(sent bool, name string) bool {
		return sent && strings.TrimSpace(name) == ""
	})
	noEmail := nativane.Combine(isSent, email, func(sent bool, email string) bool {
		return sent && !strings.Contains(email, "@")
	})
	noCourse := nativane.Combine(isSent, course, func(sent bool, course string) bool {
		return sent && course == ""
	})

	addRow(ui, form, "Name", nameField)
	nameField.BindAccessibleDescription(
		addHint(ui, form, "name-hint", "Enter your name.", noName))
	addRow(ui, form, "Email", emailField)
	emailField.BindAccessibleDescription(
		addHint(ui, form, "email-hint", "Enter an email address.", noEmail))
	addRow(ui, form, "Course", courseField)
	courseField.BindAccessibleDescription(
		addHint(ui, form, "course-hint", "Choose a course.", noCourse))

	send := func() {
		isSent.Set(true)
		result.Set("")
		switch {
		case strings.TrimSpace(name.Get()) == "":
			nameField.Focus()
		case !strings.Contains(email.Get(), "@"):
			emailField.Focus()
		case course.Get() == "":
			courseField.Focus()
		default:
			result.Set("Thank you, " + strings.TrimSpace(name.Get()) +
				". Your course: " + course.Get() + ".")
		}
	}
	button := ui.Button().
		ID("send").
		Text("Sign up").
		Primary(true).
		AlignSelf(nativane.AlignSelfEnd).
		OnClick(send)
	column.Child(button).Child(ui.Label().ID("result").BindText(result))
	return nil
}


// addRow adds a label and the field that it names: one row of the grid.
func addRow(ui nativane.UI, form nativane.Grid, label string, field nativane.Child) {
	form.Child(ui.Label().Text(label).Names(field)).Child(field)
}

// addHint adds a row below a field that says what is missing there. It returns
// what a screen reader is to read with the field: the same line, while it is
// shown.
func addHint(ui nativane.UI, form nativane.Grid, id, text string,
	isMissing nativane.Signal[bool]) nativane.Signal[string] {
	hint := ui.Label().ID(id).Text(text).ColumnSpan(2)
	form.Child(hint.BindVisible(isMissing))
	return nativane.Map(isMissing, func(missing bool) string {
		if missing {
			return text
		}
		return ""
	})
}


func textField(ui nativane.UI, id string, value *nativane.State[string]) nativane.TextInput {
	return ui.TextInput().
		ID(id).
		Grow(1).
		BindValue(value).
		OnChange(value.Set)
}
```

**TypeScript**

```ts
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
  const name = ui.state("");
  const email = ui.state("");
  const course = ui.state("");
  // Whether the button was pressed. Before that, nothing is missing yet.
  const isSent = ui.state(false);
  const result = ui.state("");

  const form = ui.grid().columns(2).gap(8).align("center");
  const column = ui.column().padding(16).gap(12).align("stretch");
  const window = ui.window().id("main").title("Sign up").width(360);
  window.child(column.child(form));

  const nameField = textField(ui, "name", name).focus();
  const emailField = textField(ui, "email", email);
  const courseField = ui.select()
    .id("course")
    .options(["Cooking", "Drawing", "Gardening"])
    .grow(1)
    .value(course)
    .onChange((chosen) => course.set(chosen));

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
}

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

function textField(ui: Ui, id: string, value: State<string>): TextInput {
  return ui.textInput()
    .id(id)
    .grow(1)
    .value(value)
    .onChange((text) => value.set(text));
}

await run("dev.nativane.GuideForm", build);
```

**C#**

```csharp
// The program of the guide "A form": signing up for a course.
using Nativane;

new App("dev.nativane.GuideForm").Run(Build);

static void Build(Ui ui)
{
    var name = ui.State("");
    var email = ui.State("");
    var course = ui.State("");
    // Whether the button was pressed. Before that, nothing is missing yet.
    var isSent = ui.State(false);
    var result = ui.State("");

    var form = ui.Grid().Columns(2).Gap(8).Align(Align.Center);
    var column = ui.Column().Padding(16).Gap(12).Align(Align.Stretch);
    ui.Window().Id("main").Title("Sign up").Width(360).Child(column.Child(form));

    var nameField = TextField(ui, "name", name).Focus();
    var emailField = TextField(ui, "email", email);
    var courseField = ui.Select().Id("course").Options("Cooking", "Drawing", "Gardening").Grow(1)
        .Value(course).OnChange(course.Set);

    var noName = isSent.Combine(name, (sent, name) => sent && name.Trim() == "");
    var noEmail = isSent.Combine(email, (sent, email) => sent && !email.Contains('@'));
    var noCourse = isSent.Combine(course, (sent, course) => sent && course == "");

    AddRow(ui, form, "Name", nameField);
    nameField.AccessibleDescription(AddHint(ui, form, "name-hint", "Enter your name.", noName));
    AddRow(ui, form, "Email", emailField);
    emailField.AccessibleDescription(
        AddHint(ui, form, "email-hint", "Enter an email address.", noEmail));
    AddRow(ui, form, "Course", courseField);
    courseField.AccessibleDescription(
        AddHint(ui, form, "course-hint", "Choose a course.", noCourse));

    var button = ui.Button().Id("send").Text("Sign up").Primary(true).AlignSelf(AlignSelf.End)
        .OnClick(Send);
    column.Children(button, ui.Label().Id("result").Text(result));

    void Send()
    {
        isSent.Value = true;
        result.Value = "";
        if (name.Value.Trim() == "")
        {
            nameField.Focus();
        }
        else if (!email.Value.Contains('@'))
        {
            emailField.Focus();
        }
        else if (course.Value == "")
        {
            courseField.Focus();
        }
        else
        {
            result.Value = $"Thank you, {name.Value.Trim()}. Your course: {course.Value}.";
        }
    }
}

// A label and the field that it names: one row of the grid.
static void AddRow(Ui ui, Grid form, string label, IChild field) =>
    form.Children(ui.Label().Text(label).Names(field), field);

// A row below a field that says what is missing there. It returns what a screen reader is to
// read with the field: the same line, while it is shown.
static Signal<string> AddHint(Ui ui, Grid form, string id, string text, Signal<bool> isMissing)
{
    form.Child(ui.Label().Id(id).Text(text).ColumnSpan(2).Visible(isMissing));
    return isMissing.Map(missing => missing ? text : "");
}

static TextInput TextField(Ui ui, string id, State<string> value) =>
    ui.TextInput().Id(id).Grow(1).Value(value).OnChange(value.Set);
```

<!-- end code -->

In the Nativane repository, `cargo run -p nativane --example guide_form` starts the Rust program. The other languages are built as their bindings describe: [C++](../../bindings/cpp/README.md), [Python](../../bindings/python/README.md), [Go](../../bindings/go/README.md), [TypeScript](../../bindings/typescript/README.md), [C#](../../skills/nativane/reference/csharp.md#install-it).

## What to look out for

- Check the data where you use it, not only in the form. The rule here for an email address is very simple: it has an `@`.
- Do not add an `on_submit` handler to the fields if Enter should press the primary button. A field with such a handler keeps the key for itself.
- Do not set the size of a label. It is as large as its text needs, on every platform and with every font.
- An id names one node. The tests and the command `nativane` use it, so keep ids when you change texts.

## Where to read on

- The next guide: [Many records](records.md).
- The `Grid` in the reference for [Rust](../../skills/nativane/reference/rust.md#grid), [C++](../../skills/nativane/reference/cpp.md#grid), [Python](../../skills/nativane/reference/python.md#grid), [Go](../../skills/nativane/reference/go.md#grid), [TypeScript](../../skills/nativane/reference/typescript.md#grid) and [C#](../../skills/nativane/reference/csharp.md#grid).
- States and signals, for [Rust](../../skills/nativane/reference/rust.md#states-and-signals), [C++](../../skills/nativane/reference/cpp.md#states-and-signals), [Python](../../skills/nativane/reference/python.md#states-and-signals), [Go](../../skills/nativane/reference/go.md#states-and-signals), [TypeScript](../../skills/nativane/reference/typescript.md#states-and-signals) and [C#](../../skills/nativane/reference/csharp.md#states-and-signals).
