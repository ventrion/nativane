// What was sold in each month, of which the user chooses one.
using System.Collections.Generic;
using System.Linq;
using Nativane;

// snippet: chart
using Nativane.Drawing;

static void Draw(Pen pen, IReadOnlyList<Month> months)
{
    var wide = pen.Width / months.Count;
    for (var at = 0; at < months.Count; at++)
    {
        var month = months[at];
        var high = pen.Glide(month.Name, month.Sold, 0.2);
        var bar = new Rect(at * wide, 90 - high, wide - 8, high);
        var isChosen = pen.Part(month.Name, month.Words, bar);
        pen.Fill(isChosen ? Color.Accent : Color.Muted).RoundRect(bar, 3);
        pen.Fill(Color.Text).Text(bar.X, 94, month.Name);
    }
}

// end: chart
new App("dev.nativane.Chart").Run(ui =>
{
    var months = ui.State<IReadOnlyList<Month>>(
        [new("Jan", 40), new("Feb", 65), new("Mar", 82), new("Apr", 54)]);
    var chosen = ui.State("Mar");
    var words = months.Combine(
        chosen, (all, name) => all.FirstOrDefault(month => month.Name == name)?.Words ?? "");

    // snippet: chart
    var chart = Canvas.Of(ui, months, Draw)
        .Id("sales")
        .Value(chosen)
        .OnChange(chosen.Set)
        .AccessibleLabel("Sold in a month")
        .Width(268)
        .Height(112);
    // end: chart

    ui.Window().Id("main").Title("Sales").Child(
        ui.Column().Padding(16).Gap(12).Children(
            chart,
            ui.Label().Id("words").Text(words),
            ui.Button().Id("halve").Text("Halve").Primary(true).OnClick(() =>
                months.Value = [.. months.Value.Select(one => one with { Sold = one.Sold / 2 })])));
});

internal sealed record Month(string Name, double Sold)
{
    public string Words => $"{Name}: {Sold}";
}
