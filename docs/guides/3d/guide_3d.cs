// The program of the guide "Show 3D": a crystal that the graphics card draws, and nodes that
// turn and paint it. What draws it is in C, in a file for each platform.
using System.Collections.Generic;
using Nativane;

var colors = new Dictionary<string, (float Red, float Green, float Blue)>
{
    ["Amber"] = (1, 0.62f, 0.16f),
    ["Sea"] = (0.13f, 0.62f, 0.8f),
    ["Rose"] = (0.9f, 0.3f, 0.45f),
};

new App("dev.nativane.Guide3d").Run(ui =>
{
    // snippet: angle
    var angle = ui.State(20.0);
    // The user has turned it, or it has turned by itself.
    var solid = new Solid("Crystal", angle.Set);
    // end: angle

    // snippet: host
    var turns = ui.State(false);
    var color = ui.State("Amber");
    var host = solid.PutInto(ui.NativeHost().Id("solid").MinWidth(240).MinHeight(240).Grow(1))
        .Follow(angle, solid.Show)
        .Follow(color, name => solid.Paint(colors[name]))
        .Follow(turns, solid.Turn);
    // end: host

    ui.Window().Id("main").Title("A crystal").Child(
        ui.Row().Padding(16).Gap(16).Align(Align.Stretch).Children(
            host,
            ui.Column().Gap(12).Width(180).Children(
                ui.Label().Id("degrees").Text(angle.Map(degrees => $"Turned by {degrees:F0}°")),
                ui.Slider().Id("angle").AccessibleLabel("Angle").Maximum(360)
                    .Value(angle).OnChange(angle.Set),
                ui.Checkbox().Id("turns").Text("Turn by itself").Checked(turns).OnChange(turns.Set),
                ui.Select().Id("color").AccessibleLabel("Color").Options(colors.Keys)
                    .Value(color).OnChange(color.Set))));
});
