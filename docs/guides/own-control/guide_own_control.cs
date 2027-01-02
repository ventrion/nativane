// The program of the guide "A control of your own": a rating with stars that the application
// draws itself. The control is in C, in a file for each platform.
using System;
using System.Linq;
using Nativane;

new App("dev.nativane.GuideOwnControl").Run(ui =>
{
    // snippet: rating
    var rating = ui.State(3);
    // The control has changed by itself when it calls this.
    var stars = new Stars("Rating", rating.Set);
    // end: rating

    // snippet: host
    var isLocked = ui.State(false);
    var host = ui.NativeHost().Id("stars").Enabled(isLocked.Map(isLocked => !isLocked));
    stars.PutInto(host)
        // Every change gets to the control through these, wherever it comes from.
        .Follow(rating, stars.Show)
        .Follow(isLocked, isLocked => stars.Enable(!isLocked));
    // end: host

    // snippet: agent
    // What the user can do with the mouse and the keys, an agent does with these.
    host.KindName("Rating")
        .Value(rating.Map(value => $"{value}"))
        .OnSetValue(Choose)
        .Parts(() => Enumerable.Range(1, 5).Select(value =>
            new Part($"{value}", InWords(value), new Rect((value - 1) * 28, 0, 24, 24))))
        .OnClickPart(Choose);

    void Choose(string text)
    {
        if (int.TryParse(text, out var value) && value is >= 0 and <= 5)
        {
            rating.Value = value;
        }
    }
    // end: agent

    ui.Window().Id("main").Title("Rate a film").Width(320).Child(
        ui.Column().Padding(16).Gap(12).Children(
            ui.Label().Text("Metropolis (1927)"),
            ui.Row().Gap(12).Align(Align.Center).Children(
                host,
                ui.Label().Id("rating").Text(rating.Map(InWords))),
            ui.Checkbox().Id("locked").Text("Keep this rating")
                .Checked(isLocked).OnChange(isLocked.Set),
            ui.Button().Id("clear").Text("Clear").OnClick(() => rating.Value = 0)));
});

// What a number of stars is called.
static string InWords(int stars) => stars switch
{
    0 => "No stars",
    1 => "1 star",
    _ => $"{stars} stars",
};
