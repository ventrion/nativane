# Nativane.Drawing

A canvas shows what a function of your application draws, in an application with [Nativane](https://nativane.dev): a chart, a rating or a diagram. It draws with GTK4 on Linux, Direct2D on Windows and Core Graphics on macOS, sharp at every scale, with the fonts and the colours of the platform. The user chooses its parts with the mouse, the keyboard or a screen reader.

**This is an alpha, and the binding for C# is experimental.** The API still changes, and a new version may break an application: name the exact version that you use. The package brings the version of `Nativane` along that it needs.

What was sold in each month, of which the user chooses one:

```csharp
// What was sold in each month, of which the user chooses one.
using System.Collections.Generic;
using System.Linq;
using Nativane;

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

new App("dev.nativane.Chart").Run(ui =>
{
    var months = ui.State<IReadOnlyList<Month>>(
        [new("Jan", 40), new("Feb", 65), new("Mar", 82), new("Apr", 54)]);
    var chosen = ui.State("Mar");
    var words = months.Combine(
        chosen, (all, name) => all.FirstOrDefault(month => month.Name == name)?.Words ?? "");

    var chart = Canvas.Of(ui, months, Draw)
        .Id("sales")
        .Value(chosen)
        .OnChange(chosen.Set)
        .AccessibleLabel("Sold in a month")
        .Width(268)
        .Height(112);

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
```

[The canvas](https://nativane.dev/docs/canvas/) has the whole guide.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
