// The first try of the program of the guide "Check an application". It splits a bill, and has
// two faults on purpose, which the guide finds.
using System;
using System.Globalization;
using Nativane;

new App("dev.nativane.GuideCheck").Run(ui =>
{
    var amount = ui.State("40");
    var people = ui.State("2");
    var hasTip = ui.State(false);

    // snippet: share
    // A fault: every handler has to call this, and that of the tip does not.
    var share = ui.State("");
    Split();

    void Split()
    {
        var each = Number(amount.Value) * (hasTip.Value ? 1.1 : 1) / Number(people.Value);
        share.Value = FormattableString.Invariant($"Each pays {each:F2}");
    }
    // end: share

    // snippet: amount
    // A fault: the label beside the field does not name it.
    var amountField = ui.TextInput().Id("amount").Grow(1).Value(amount).OnChange(text =>
    {
        amount.Value = text;
        Split();
    });
    // end: amount
    var peopleField = ui.Select().Id("people").AccessibleLabel("People").Options("1", "2", "3", "4")
        .Value(people).OnChange(chosen =>
        {
            people.Value = chosen;
            Split();
        });
    var tip = ui.Checkbox().Id("tip").Text("Add 10% tip").Checked(hasTip).OnChange(hasTip.Set);

    ui.Window().Id("main").Title("Split the bill").Width(360).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Row().Gap(8).Align(Align.Center).Children(ui.Label().Text("Amount"), amountField),
            ui.Row().Gap(8).Align(Align.Center).Children(ui.Label().Text("People"), peopleField),
            tip,
            ui.Label().Id("share").Text(share)));
});

static double Number(string text) =>
    double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var number)
        ? number : 0;
