// The program of the guide "A form": signing up for a course.
using Nativane;

// snippet: main
new App("dev.nativane.GuideForm").Run(Build);
// end: main

static void Build(Ui ui)
{
    // snippet: state
    var name = ui.State("");
    var email = ui.State("");
    var course = ui.State("");
    // Whether the button was pressed. Before that, nothing is missing yet.
    var isSent = ui.State(false);
    var result = ui.State("");
    // end: state

    // snippet: window
    var form = ui.Grid().Columns(2).Gap(8).Align(Align.Center);
    var column = ui.Column().Padding(16).Gap(12).Align(Align.Stretch);
    ui.Window().Id("main").Title("Sign up").Width(360).Child(column.Child(form));
    // end: window

    // snippet: fields
    var nameField = TextField(ui, "name", name).Focus();
    var emailField = TextField(ui, "email", email);
    var courseField = ui.Select().Id("course").Options("Cooking", "Drawing", "Gardening").Grow(1)
        .Value(course).OnChange(course.Set);
    // end: fields

    // snippet: missing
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
    // end: missing

    // snippet: send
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
    // end: send
}

// snippet: rows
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
// end: rows

// snippet: text-field
static TextInput TextField(Ui ui, string id, State<string> value) =>
    ui.TextInput().Id(id).Grow(1).Value(value).OnChange(value.Set);
// end: text-field
