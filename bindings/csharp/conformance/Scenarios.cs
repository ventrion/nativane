using System;
using System.Collections.Generic;
using System.Linq;
using Nativane;

// Signals, child operations, records and windows, as in `scenarios.rs` of the program in Rust.
internal static class Scenarios
{
    private sealed record File(string Name, int Size);

    private static readonly File[] Files = [new("b", 2), new("a", 3), new("c", 1)];

    // A button with its id as text. It writes its click to the log and then does `action`.
    internal static Button Button(Ui ui, Log log, string id, Action action) =>
        ui.Button().Id(id).Text(id).OnClick(() =>
        {
            log.Event(id, "click");
            action();
        });

    internal static void Signals(Ui ui)
    {
        var log = new Log(ui);
        var count = ui.State(0);
        var name = ui.State("Ada");
        var code = ui.State("AB");
        var isOn = ui.State(false);

        // Its text follows the signal, until the button `fix` sets one.
        var shown = ui.Label().Id("counted").Text(count.Map(n => $"{n} clicks"));
        var copy = ui.Label().Id("copy");
        ui.Window().Id("main").Child(
            ui.Column().Children(
                shown,
                ui.Label().Id("summary").Text(name.Combine(count, (name, n) => $"{name}: {n}")),
                // A number, insets, a length and an enum that follow.
                ui.Column().Id("bound")
                    .Gap(count.Map(n => (double)n))
                    .Padding(count.Map(n => new Insets(n)))
                    .Width(count.Map(n => new Length(200 + n)))
                    .Align(isOn.Map(isOn => isOn ? Align.Center : Align.Start)),
                // The handler of this one takes what was entered over into the state.
                ui.TextInput().Id("name").Value(name).OnChange(text =>
                {
                    log.Event("name", "change", text);
                    name.Value = text;
                }),
                // And the handler of this one corrects it.
                ui.TextInput().Id("code").Value(code).OnChange(text =>
                {
                    log.Event("code", "change", text);
                    code.Value = text.ToUpperInvariant();
                }),
                ui.Checkbox().Id("on").Text("On").Checked(isOn).OnChange(value =>
                {
                    log.Event("on", "change", value);
                    isOn.Value = value;
                }),
                // A truth value that follows.
                ui.Label().Id("hint").Text("On").Visible(isOn),
                ui.Button().Id("off").Text("Off").Enabled(isOn.Map(isOn => !isOn)),
                Button(ui, log, "more", () => count.Value++),
                Button(ui, log, "reset", () => count.Value = 0),
                // A value ends the binding.
                Button(ui, log, "fix", () => shown.Text("fixed")),
                Button(ui, log, "take", () => copy.Text(name.Value)),
                copy,
                log.Label()));
    }

    internal static void Children(Ui ui)
    {
        var log = new Log(ui);
        var (a, b, c, d, e) = (Item("a"), Item("b"), Item("c"), Item("d"), Item("e"));
        var list = ui.Column().Id("list").Children(a, b).Child(c);
        var other = ui.Row().Id("other").Children([e]);
        var own = ui.Button().Id("own").Text("own");
        own.OnClick(() =>
        {
            log.Event("own", "click");
            own.Destroy();
        });
        ui.Window().Id("main").Child(
            ui.Column().Children(
                list,
                other,
                Button(ui, log, "insert", () => list.Insert(1, d)),
                // To another parent, and to the end of the same one.
                Button(ui, log, "move", () => other.Child(a)),
                Button(ui, log, "last", () => list.Child(d)),
                // What is taken out keeps its state, and can be a child again.
                Button(ui, log, "detach", () => c.Detach()),
                Button(ui, log, "attach", () => other.Insert(0, c)),
                Button(ui, log, "destroy", () => b.Destroy()),
                Button(ui, log, "clear", () => list.Clear()),
                own,
                log.Label()));

        Label Item(string id) => ui.Label().Id(id).Text(id);
    }

    // A Table of records, with the name as the key. A click on a header sorts, the buttons
    // change the records, and a Label counts them.
    internal static void Records(Ui ui)
    {
        var log = new Log(ui);
        var files = ui.Records(Files, file => file.Name);
        var chosen = ui.State<IReadOnlyList<string>>([]);
        ui.Window().Child(
            ui.Column().Children(
                ui.Table().Id("files").AccessibleLabel("Files").Multiple(true)
                    .Height(200).Width(300)
                    .Children(
                        ui.TableColumn().Id("name").Text("Name").Grow(1).OnClick(() =>
                        {
                            log.Event("name", "click");
                            files.SortBy(file => file.Name);
                        }),
                        ui.TableColumn().Id("size").Text("Size").Width(90).OnClick(() =>
                        {
                            log.Event("size", "click");
                            files.SortBy(file => file.Size);
                        }))
                    .Records(files, file => [file.Name, $"{file.Size} kB"])
                    .Selection(chosen)
                    .OnChange(keys =>
                    {
                        log.Event("files", "change", keys);
                        chosen.Value = keys;
                    })
                    .OnSubmit(() => log.Event("files", "submit")),
                ui.Label().Id("count").Text(files.Map(all => $"{all.Count} files")),
                Button(ui, log, "change", () => files.Update("b", file => file with { Size = 5 })),
                Button(ui, log, "add", () => files.Put(new File("d", 0))),
                Button(ui, log, "remove", () => files.Remove("a")),
                log.Label()));
    }

    // A List of records, with the name as the key. The row of each has two Labels and a Button
    // that doubles the size; further buttons change the records, and a Label counts them.
    internal static void List(Ui ui)
    {
        var log = new Log(ui);
        var files = ui.Records(Files, file => file.Name);
        ui.Window().Child(
            ui.Column().Children(
                ui.List().Id("files").AccessibleLabel("Files").RowHeight(30).Height(200).Width(300)
                    .Records(files, Row),
                ui.Label().Id("count").Text(files.Map(all => $"{all.Count} files")),
                Button(ui, log, "sort", () => files.SortBy(file => file.Name)),
                Button(ui, log, "add", () => files.Put(new File("d", 0))),
                Button(ui, log, "remove", () => files.Remove("a")),
                log.Label()));

        Row Row(Signal<File> file)
        {
            var name = file.Value.Name;
            return ui.Row().Children(
                ui.Label().Id($"name-{name}").Text(file.Map(file => file.Name)),
                ui.Label().Id($"size-{name}").Text(file.Map(file => $"{file.Size} kB")),
                ui.Button().Id($"double-{name}").Text("Double").OnClick(() =>
                {
                    log.Event($"double-{name}", "click");
                    files.Update(file.Value.Name, file => file with { Size = 2 * file.Size });
                }));
        }
    }

    internal static void Windows(Ui ui)
    {
        var log = new Log(ui);
        var second = ui.State<Window?>(null);
        var input = ui.TextInput().Id("input").AccessibleLabel("Input");
        var main = ui.Window().Id("main").Title("Main");
        main.OnCloseRequested(() => log.Event("main", "close_requested")).Child(
            ui.Column().Children(
                // With the first handler it stays when the user asks to close it.
                Button(ui, log, "open", () => second.Value =
                    ui.Window().Id("second").Title("Second")
                        .OnCloseRequested(() => log.Event("second", "close_requested"))
                        .OnClosed(() => log.Event("second", "closed"))
                        .Child(ui.Label().Id("inside").Text("Inside"))),
                Button(ui, log, "shut", () => second.Value?.Close()),
                Button(ui, log, "focus", () => input.Focus()),
                // Closing the last window ends the application, without asking.
                Button(ui, log, "end", () => main.Close()),
                input,
                log.Label()));
    }

    // A view with more in it than it shows.
    internal static void Scrolling(Ui ui)
    {
        var log = new Log(ui);
        Label[] lines =
            [.. Enumerable.Range(0, 20).Select(n => ui.Label().Id($"line{n}").Height(50))];
        ui.Window().Id("main").Child(
            ui.Column().Children(
                Button(ui, log, "end", () => lines[^1].ScrollIntoView()),
                Button(ui, log, "start", () => lines[0].ScrollIntoView()),
                ui.ScrollView().Id("view").Height(100).Child(ui.Column().Children(lines)),
                log.Label()));
    }

    // A label with a context menu, which is replaced and taken away.
    internal static void ContextMenu(Ui ui)
    {
        var log = new Log(ui);
        var label = ui.Label().Id("label").Text("Label").ContextMenu(Menu("old"));
        ui.Window().Id("main").Child(
            ui.Column().Children(
                label,
                Button(ui, log, "replace", () => label.ContextMenu(Menu("new"))),
                Button(ui, log, "remove", () => label.RemoveContextMenu()),
                log.Label()));

        Menu Menu(string id) => ui.Menu().Child(
            ui.MenuItem().Id(id).Text(id).OnClick(() => log.Event(id, "click")));
    }

    internal static void Clipboard(Ui ui)
    {
        var log = new Log(ui);
        var text = ui.State("");
        var isBoth = ui.State(false);
        var found = ui.State("");
        ui.Window().Id("main").Title("Main").Child(
            ui.Column().Children(
                ui.TextArea().Id("text").AccessibleLabel("Text").Value(text).OnChange(value =>
                {
                    text.Value = value;
                    log.Event("text", "change");
                }),
                ui.Checkbox().Id("both").Text("Both").Checked(isBoth).OnChange(isChecked =>
                {
                    isBoth.Value = isChecked;
                    log.Event("both", "change");
                }),
                Button(ui, log, "copy", () =>
                {
                    ui.CopyText(text.Value);
                    if (isBoth.Value)
                    {
                        Paste();
                    }
                }),
                Button(ui, log, "paste", Paste),
                ui.Label().Id("found").Text(found),
                log.Label()));

        void Paste() => ui.PasteText(text => found.Value += $"[{text}]");
    }

    // Ends the application from inside, with a window whose handler would keep it. What is
    // posted before that must not run.
    internal static void Quit(Ui ui)
    {
        var log = new Log(ui);
        ui.Window().Id("main").Title("Main").Child(
            ui.Column().Children(
                Button(ui, log, "open", () => ui.Window().Id("second").Title("Second")
                    .OnCloseRequested(() => log.Event("second", "close_requested"))),
                Button(ui, log, "quit", () =>
                {
                    ui.Post(() => Environment.Exit(3));
                    ui.Quit();
                }),
                log.Label()));
    }
}
