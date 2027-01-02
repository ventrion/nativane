// A rating with stars.
using System;
using System.Linq;
using Nativane;
using Nativane.Drawing;

static (double X, double Y) Corner(int star, int n)
{
    var angle = (n * 36 - 90) * Math.PI / 180;
    var radius = n % 2 == 1 ? 4.8 : 10.5;
    return (28 * star + 12 + radius * Math.Cos(angle), 12.6 + radius * Math.Sin(angle));
}

static string InWords(int stars) => stars == 1 ? "1 star" : $"{stars} stars";

static void Draw(Pen pen, int rating)
{
    var filled = pen.Glide("filled", rating, 0.2);
    for (var star = 0; star < 5; star++)
    {
        pen.Part($"{star + 1}", InWords(star + 1), new Rect(28 * star, 0, 28, 26));
        var points = Enumerable.Range(0, 10).Select(n => Corner(star, n)).ToArray();
        pen.Fill(Color.Accent, Math.Clamp(filled - star, 0, 1)).Polygon(points);
        pen.Stroke(Color.Accent, 1.5).Polygon(points);
    }
}

new App("dev.nativane.Stars").Run(ui =>
{
    var rating = ui.State(3);
    var isOpen = ui.State(true);
    var stars = Canvas.Of(ui, rating, Draw)
        .Id("rating")
        .Value(rating.Map(now => $"{now}"))
        .OnChange(key => rating.Value = int.TryParse(key, out var now) ? now : 0)
        .AccessibleLabel("Rating")
        .Enabled(isOpen)
        .Width(140)
        .Height(26);

    ui.Window().Id("main").Title("Stars").Width(240).Child(
        ui.Column().Padding(16).Gap(12).Children(
            stars,
            ui.Label().Id("words").Text(rating.Map(InWords)),
            ui.Button().Id("none").Text("None").OnClick(() => rating.Value = 0),
            ui.Checkbox().Id("open").Text("Open").Checked(isOpen).OnChange(isOpen.Set)));
});
