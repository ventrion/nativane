// The program of the guide "Check an application": it splits a bill. This is how it is after
// the guide has repaired `guide_check_first`.
using System;
using System.Globalization;
using Nativane;

new App("dev.nativane.GuideCheck").Run(ui =>
{
    var amount = ui.State("40");
    var people = ui.State("2");
    var hasTip = ui.State(false);

    // snippet: share
    // The line follows all three, so no handler has to think of it.
    var share = amount
        .Combine(people, (amount, people) => Number(amount) / Number(people))
        .Combine(hasTip, (share, hasTip) =>
            FormattableString.Invariant($"Each pays {share * (hasTip ? 1.1 : 1):F2}"));
    // end: share

    // snippet: amount
    var amountField = ui.TextInput().Id("amount").AccessibleLabel("Amount").Grow(1)
        .Value(amount).OnChange(amount.Set);
    // end: amount
    var peopleField = ui.Select().Id("people").AccessibleLabel("People").Options("1", "2", "3", "4")
        .Value(people).OnChange(people.Set);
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
