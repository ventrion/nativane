// The page of the example, which knows nothing of where it is shown.
using Nativane;

internal static class Page
{
    // snippet: page
    internal static Window Appearance(Ui ui)
    {
        var name = ui.State("Default");
        var saved = ui.State("Not saved yet");
        return ui.Window().Id("main").Title("Appearance").Child(
            ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
                ui.Label().Text("Name of the profile"),
                ui.TextInput().Id("name").AccessibleLabel("Name of the profile")
                    .Value(name).OnChange(name.Set),
                ui.Checkbox().Id("compact").Text("Compact lists"),
                ui.Row().Gap(8).Align(Align.Center).Children(
                    ui.Button().Id("save").Text("Save").Primary(true)
                        .OnClick(() => saved.Value = $"Saved as {name.Value}"),
                    ui.Label().Id("saved").Text(saved))));
    }
    // end: page
}
