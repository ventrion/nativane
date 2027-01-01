// A number that the application and its user change.

// snippet: program
using Nativane;
using Nativane.Sample;

new App("dev.nativane.Sample").Run(ui =>
{
    var amount = ui.State(3.0);
    var number = new Stepper(ui)
        .Id("number")
        .AccessibleLabel("Number")
        .Amount(amount)
        .OnChange(amount.Set);

    ui.Window().Id("main").Title("Sample").Width(280).Child(
        ui.Column().Padding(16).Gap(12).Children(
            number,
            ui.Label().Id("shown").Text(amount.Map(now => $"The number is {now}")),
            ui.Button().Id("ten").Text("Ten").OnClick(() => amount.Value = 10),
            ui.Button().Id("reset").Text("Reset").OnClick(() => { number.Reset(); })));
});

// end: program
