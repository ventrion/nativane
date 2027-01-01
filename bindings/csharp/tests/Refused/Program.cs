// What must not compile: each line with a mark has exactly those errors, and no other
// line has one.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Nativane;
using Nativane.Gtk;

new App("dev.nativane.Refused").Run(ui =>
{
    var count = ui.State(0);
    var name = ui.State("");
    var files = ui.Records([new File("a", 1), new File("b", 2)], file => file.Name);
    var size = ui.TableColumn();

    // Values of another type.
    ui.Label().Text(1); // wrong: CS1503
    ui.Label().Text(count); // wrong: CS1503
    ui.Label().Text(null); // wrong: CS0121
    ui.Slider().Value(count); // wrong: CS1503
    ui.Column().Align(Justify.End); // wrong: CS1503
    ui.Column().Align(104); // wrong: CS1503
    count.Value = "a"; // wrong: CS0029
    count.Set("a"); // wrong: CS1503

    // What a kind does not have.
    ui.Label().Gap(1); // wrong: CS1061
    ui.Button().OnChange(() => { }); // wrong: CS1061

    // Nodes in a wrong place.
    ui.Column().Child(ui.Window()); // wrong: CS1503
    ui.Table().Children(ui.Label()); // wrong: CS1503

    // Handlers for another payload.
    ui.Checkbox().OnChange((string text) => { }); // wrong: CS1661 CS1678
    ui.Checkbox().OnChange(name.Set); // wrong: CS1503

    // A signal is not its value, and only a state can be set.
    if (count) { } // wrong: CS0029
    count.Map(n => n).Value = 1; // wrong: CS0200

    // Records of another type, and functions that return something else.
    files.Put("a"); // wrong: CS1503
    files.Update("a", file => file.Name); // wrong: CS0029 CS1662
    files.Insert("a", new("c", 3)); // wrong: CS1503
    files[0] = new("c", 3); // wrong: CS0200
    files.SortBy(file => file.Size, StringComparer.Ordinal); // wrong: CS0411
    files.KeepSorted(ui.Label(), file => file.Name); // wrong: CS1503
    files.Selected(name.Map(text => text.Length)); // wrong: CS0315
    ui.Records([1], n => n); // wrong: CS0029 CS1662
    ui.Table().Records(files, file => file.Size); // wrong: CS0029 CS1662
    ui.List().Records(files, file => "a"); // wrong: CS0029 CS1662
    ui.List().Records(files, file => ui.Label().Text(file)); // wrong: CS1503
    ui.Column().Records(files, file => ui.Label()); // wrong: CS1061

    // Functions that compute cannot be `async`.
    count.Map(async n => { await Task.Delay(n); return n; }); // wrong: CS0619
    count.Map(async n => { await Task.Delay(n); }); // wrong: CS0619
    count.Combine(name, async (n, text) => { await Task.Delay(n); return text; }); // wrong: CS0619
    count.Combine(name, async (n, _) => { await Task.Delay(n); }); // wrong: CS0619

    files.Map(async all => { await Task.Yield(); return all.Count; }); // wrong: CS0619
    files.Map(async all => { await Task.Yield(); }); // wrong: CS0619
    files.SortBy(async file => { await Task.Yield(); return file.Size; }); // wrong: CS0619
    files.SortBy(async file => { await Task.Yield(); }); // wrong: CS0619
    files.SortByDescending(async file => { await Task.Yield(); return 1; }); // wrong: CS0619
    files.SortByDescending(async file => { await Task.Yield(); }); // wrong: CS0619
    files.KeepSorted(size, async file => { await Task.Yield(); return 1; }); // wrong: CS0619
    files.KeepSorted(size, async file => { await Task.Yield(); }); // wrong: CS0619
    files.Update("a", async file => { await Task.Yield(); return file; }); // wrong: CS4010
    ui.Records([1], async n => { await Task.Yield(); return "a"; }); // wrong: CS4010
    ui.Table().Records(files, async file => { await Task.Yield(); return [""]; }); // wrong: CS4010
    ui.List().Records(files, async file => { await Task.Yield(); return size; }); // wrong: CS4010
    ui.NativeHost().Parts(async () => { await Task.Yield(); return []; }); // wrong: CS4010
    ui.NativeHost().Follow(count, (string text) => { }); // wrong: CS0411
    ui.Label().Content(0); // wrong: CS1929
    ui.Label().Widget(); // wrong: CS1929

    // And what has to compile next to that.
    string[] sizes = ["A4", "Letter"];
    ui.Select().Options("A4", "Letter").Options(sizes).Options([.. sizes, "A5"])
        .OnChange(async size => await Task.Delay(size.Length));
    ui.Button().OnClick(Save).OnClick(SaveLater).OnClick(ui.Quit).OnClick(() => count.Value++);
    ui.Post(Save);
    ui.Post(SaveLater);
    ui.Post(async () => await Task.Yield());
    ui.Post(() => count.Value++);
    ui.PasteText(name.Set);
    ui.PasteText(async text => await Task.Delay(text.Length));
    ui.Column().Width(12).Height(Length.Auto).Padding(new Insets(Top: 4, Left: 2))
        .Children(ui.Label(), ui.Button(), ui.Row());
    ui.Table().Children(ui.TableColumn().Text("a"));
    ui.NativeHost().Content(0).Follow(count, n => count.Value = n)
        .Follow(name, async text => await Task.Delay(text.Length)).Follow(name, name.Set)
        .Parts(() => [new("a", "A", new(0, 0, 10, 10))]).Grow(1);
    ui.Menu().Children(ui.MenuItem(), ui.Separator(), ui.Menu());
    // `List` of .NET and the kind get along.
    List<int> numbers = [1];
    Nativane.List list = ui.List();
    // No type argument has to be written for records.
    var chosen = ui.State<IReadOnlyList<string>>([]);
    ui.Table().Children(size)
        .Records(files, file => [file.Name, $"{file.Size}"])
        .Selection(chosen).OnChange(chosen.Set);
    list.Records(files, file => file.Value.Size == 0
        ? ui.Separator()
        : ui.Label().Text(file.Map(one => one.Name)));
    list.Records(files, file =>
    {
        if (file.Value.Size == 0)
        {
            return ui.Separator();
        }
        return ui.Label().Text(file.Map(one => one.Name));
    });
    list.Records(files, Row);
    ui.Records(numbers, n => $"{n}").Put(2);
    ui.Records(new Dictionary<int, string>(), pair => $"{pair.Key}").Map(all => all.Count);
    ui.Label().Text(files.Selected(chosen).Map(found => found is [var one] ? one.Name : ""));
    files.Selected(ui.State(new[] { "a" })).Map(found => found.Count);
    files.Update("a", file => file with { Size = 12 });
    files.SortBy(file => file.Name);
    files.SortBy(file => file.Name, StringComparer.CurrentCultureIgnoreCase);
    files.SortByDescending(file => (file.Size, file.Name));
    files.Sort((a, b) => a.Size - b.Size);
    files.KeepSorted(size, file => file.Size);
    files.KeepSorted(size, file => file.Name, StringComparer.OrdinalIgnoreCase);
    files.KeepSorted(size, (a, b) => a.Size - b.Size);
    files.Set(files.Where(file => file.Size > 1));

    Label Row(Signal<File> file) => ui.Label().Text(file.Map(one => one.Name));

    static void Save() { }
    static async Task SaveLater() => await Task.Yield();
});

// Nor the one that builds the interface, or handles the errors.
new App("dev.nativane.Refused").Run(async ui => { await Task.Yield(); ui.Window(); }); // wrong: CS0619
new App("dev.nativane.Refused").Start(async ui => { await Task.Yield(); ui.Window(); }); // wrong: CS0619
new App("dev.nativane.Refused").OnError(async error => await Task.Yield()); // wrong: CS0619

internal sealed record File(string Name, int Size);
