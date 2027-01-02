// The program of the guide "A list with controls in its rows": a shopping list.
using System.Linq;
using Nativane;

new App("dev.nativane.GuideList").Run(ui =>
{
    // snippet: records
    Item[] first = [new("1", "Bread"), new("2", "Milk"), new("3", "Apples")];
    var items = ui.Records(first, item => item.Key);
    var left = items.Map(all => $"{all.Count(item => !item.IsBought)} to buy");
    // end: records

    // snippet: list
    // The key of the row whose name field gets the focus when it is built.
    string? wanted = null;
    var list = ui.List().Id("items").AccessibleLabel("Shopping list").Grow(1).Records(items, Row);
    // end: list

    // snippet: add
    var made = first.Length;
    var add = ui.Button().Id("add").Text("Add item").OnClick(() =>
    {
        // First say who gets the focus, then add the record and show its row.
        wanted = $"{++made}";
        items.Put(new Item(wanted, ""));
        list.ScrollTo(wanted);
    });
    // end: add

    // snippet: window
    ui.Window().Id("main").Title("Shopping").Width(360).Height(320).Child(
        ui.Column().Padding(12).Gap(8).Align(Align.Stretch).Children(
            list,
            ui.Row().Gap(8).Align(Align.Center).Children(
                ui.Label().Id("left").Text(left).Grow(1),
                add)));
    // end: window

    // snippet: row
    // Builds the row of one record. It runs when the row comes into view.
    Row Row(Signal<Item> record)
    {
        // The key of a record never changes, so it can be read once.
        var key = record.Value.Key;
        var bought = ui.Checkbox().Id($"bought-{key}").AccessibleLabel("Bought")
            .Checked(record.Map(item => item.IsBought))
            .OnChange(isBought => items.Update(key, item => item with { IsBought = isBought }));
        var name = ui.TextInput().Id($"name-{key}").AccessibleLabel("Name").Grow(1)
            .Value(record.Map(item => item.Name))
            .OnChange(text => items.Update(key, item => item with { Name = text }));
        // snippet: focus
        if (wanted == key)
        {
            wanted = null;
            name.Focus();
        }
        // end: focus
        var remove = ui.Button().Id($"remove-{key}").Text("Remove")
            .OnClick(() => items.Remove(key));
        return ui.Row().Gap(8).Align(Align.Center).Children(bought, name, remove);
    }
    // end: row
});

// snippet: record
internal sealed record Item(string Key, string Name, bool IsBought = false);
// end: record
