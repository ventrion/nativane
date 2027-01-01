// A counter.
using Nativane;

new App("dev.nativane.Counter").Run(ui =>
{
    var count = ui.State(0);

    ui.Window().Id("main").Title("Counter").Width(280).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Label().Id("count").Text(count.Map(n => $"Count: {n}")),
            ui.Row().Gap(8).Justify(Justify.End).Children(
                ui.Button().Id("reset").Text("Reset").OnClick(() => count.Value = 0),
                ui.Button().Id("increment").Text("Increment").OnClick(() => count.Value++))));
});
