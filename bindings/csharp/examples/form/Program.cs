// A form: the state follows what the user enters, and the interface follows the state.
using Nativane;

new App("dev.nativane.Form").Run(ui =>
{
    var name = ui.State("");
    var accepted = ui.State(false);
    var result = ui.State("");

    ui.Window().Id("main").Title("Sign up").Width(320).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            NameField(ui, name).OnSubmit(Submit),
            ui.Checkbox().Id("terms").Text("I accept the terms")
                .Checked(accepted).OnChange(accepted.Set),
            ui.Button().Id("submit").Text("Sign up").AlignSelf(AlignSelf.End)
                .Enabled(name.Combine(accepted, IsComplete))
                .OnClick(Submit),
            ui.Label().Id("result").Text(result)));

    // Enter in the text field does the same as the button.
    void Submit()
    {
        if (IsComplete(name.Value, accepted.Value))
        {
            result.Value = $"Welcome, {name.Value.Trim()}!";
        }
    }
});

static bool IsComplete(string name, bool accepted) => name.Trim() != "" && accepted;

// A part of an interface is a function that returns a node.
static TextInput NameField(Ui ui, State<string> name) =>
    ui.TextInput().Id("name").AccessibleLabel("Name").Placeholder("Your name")
        .Value(name).OnChange(name.Set).Focus();
