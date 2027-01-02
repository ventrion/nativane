// The program of the guide "Many records": the stock of a warehouse.
using System.Collections.Generic;
using System.Linq;
using Nativane;

new App("dev.nativane.GuideRecords").Run(ui =>
{
    // snippet: table
    var items = ui.Records(Stock(), item => item.Key);
    var byName = ui.TableColumn().Id("by-name").Text("Name").Grow(1);
    var byCount = ui.TableColumn().Id("by-count").Text("Count").Width(90).TextAlign(TextAlign.End);
    var table = ui.Table().Id("stock").AccessibleLabel("Stock").Multiple(true).Grow(1)
        .Children(byName, byCount)
        .Records(items, item => [item.Name, $"{item.Count}"]);
    // end: table

    // snippet: sort
    items.KeepSorted(byName, item => item.Name);
    items.KeepSorted(byCount, item => item.Count);
    // end: sort

    // snippet: selection
    var chosen = ui.State<IReadOnlyList<string>>([]);
    table.Selection(chosen).OnChange(chosen.Set);
    var restock = ui.Button().Id("restock").Text("Add 100")
        .Enabled(chosen.Map(keys => keys.Count > 0))
        .OnClick(() =>
        {
            foreach (var key in chosen.Value)
            {
                items.Update(key, item => item with { Count = item.Count + 100 });
            }
        });
    var marked = ui.Label().Id("chosen").Grow(1).Text(chosen.Map(keys => $"{keys.Count} chosen"));
    // end: selection

    // snippet: all
    var total = items.Map(all => $"{all.Count} items, {all.Sum(item => item.Count)} pieces");
    var ends = ui.State("");
    var report = ui.Button().Id("report").Text("Report").OnClick(() =>
    {
        if (items.Count > 0)
        {
            ends.Value = $"From {items[0].Name} to {items[^1].Name}";
        }
    });
    // end: all

    // snippet: window
    ui.Window().Id("main").Title("Stock").Width(420).Height(420).Child(
        ui.Column().Padding(12).Gap(8).Align(Align.Stretch).Children(
            table,
            ui.Row().Gap(8).Align(Align.Center).Children(restock, marked, report),
            ui.Label().Id("total").Text(total),
            ui.Label().Id("ends").Text(ends)));
    // end: window
});

// snippet: record
// 10,000 items with made-up names and counts.
static IEnumerable<Item> Stock()
{
    string[] kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
    return Enumerable.Range(0, 10_000)
        .Select(n => new Item($"{n}", $"{kinds[n % 5]} {n:00000}", n * 37 % 500));
}

internal sealed record Item(string Key, string Name, int Count);
// end: record
