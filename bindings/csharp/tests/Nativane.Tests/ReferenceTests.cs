// The code in C# of the skill for coding agents (`skills/nativane`): `cargo xtask gen` copies what
// stands between the markers into its reference. Here each part runs. The widgets of the platform
// are in HostedTests.cs. What `ImplicitUsings` brings is not named, so a part that needs more does
// not compile here. `System.Collections` is for the steps of the tests.
using System.Collections;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class ReferenceTests
{
    private static readonly List<IReadOnlyList<string>> Opened = [];

    private sealed record Document(string Path, string Name, int Size);

    private sealed record Todo(string Key, string Title, bool IsDone = false);

    private static Document[] ReadFolder() =>
        [new("src/main.rs", "main.rs", 12), new("src/lib.rs", "lib.rs", 4)];

    private static Todo[] ReadTodos() => [new("1", "Buy milk"), new("2", "Call Ada")];

    private static void OpenAll(IReadOnlyList<string> paths) => Opened.Add(paths);

    private static Window SettingsWindow(Ui ui)
    {
        // snippet: Window
        var window = ui.Window().Id("settings").Title("Settings").Width(320);
        var isAsked = ui.State(false);
        window.Child(ui.Column().Padding(16).Child(
            ui.Label().Text("Close the window again to leave.").Visible(isAsked)));
        // With this handler the window stays open until `Close` is called.
        window.OnCloseRequested(() =>
        {
            if (isAsked.Value)
            {
                window.Close();
            }
            isAsked.Value = true;
        });
        // Runs when the window is closed. The application ends with its last window.
        window.OnClosed(() => Console.WriteLine("closed"));
        // end: Window
        return window;
    }

    private static Column ColumnSample(Ui ui)
    {
        // snippet: Column
        var name = ui.TextInput();
        var column = ui.Column().Padding(16).Gap(8).Align(Align.Stretch).Justify(Justify.Center)
            .Children(
                // The text of the Label is the name of the field, also for screen readers.
                ui.Label().Text("Name").Names(name),
                name,
                // One node can leave the `Align` of its container.
                ui.Button().Text("Save").AlignSelf(AlignSelf.End));
        // end: Column
        return column;
    }

    private static Row RowSample(Ui ui)
    {
        // snippet: Row
        var row = ui.Row().Gap(8).Align(Align.Center).Children(
            ui.TextInput().AccessibleLabel("Search").Grow(1),
            ui.Button().Text("Find"));
        // end: Row
        return row;
    }

    private static Grid GridSample(Ui ui)
    {
        // snippet: Grid
        var news = ui.State(false);
        // Cells are filled row by row. The column of the fields has `Grow` and takes the rest of
        // the width, that of the labels is as wide as the widest.
        var (name, city) = (ui.TextInput(), ui.TextInput());
        var form = ui.Grid().Columns(2).Gap(8).Padding(16).Align(Align.Center).Children(
            ui.Label().Text("Name").Names(name),
            name.Grow(1),
            ui.Label().Text("City").Names(city),
            city.Grow(1),
            // Takes both columns of a row of its own, and makes neither wider.
            ui.Checkbox().Text("Send me news").Checked(news).OnChange(news.Set).ColumnSpan(2));
        // end: Grid
        return form;
    }

    private static Column ScrollViewSample(Ui ui)
    {
        // snippet: ScrollView
        var entries = ui.Column().Gap(4);
        for (var number = 1; number <= 50; number++)
        {
            entries.Child(ui.Label().Text($"Entry {number}"));
        }
        var last = ui.Button().Text("The last one");
        entries.Child(last);
        // With `Stretch` above it, `Grow` gives it the rest of the window in both directions.
        var column = ui.Column().Align(Align.Stretch).Grow(1).Children(
            ui.Button().Text("Show the last one").OnClick(() => last.ScrollIntoView()),
            ui.ScrollView().Grow(1).Child(entries));
        // end: ScrollView
        return column;
    }

    private static Tabs TabsSample(Ui ui)
    {
        // snippet: Tabs
        var page = ui.State("general");
        var settings = ui.Tabs().Id("settings")
            // Which page is shown. Without a `Value` it is the first, and the user chooses: an
            // application needs this only to know or to change the page.
            .Value(page).OnChange(page.Set)
            .Children(
                ui.Tab().Text("General").Key("general").Child(
                    ui.Column().Padding(16).Child(ui.Checkbox().Text("Start at login"))),
                ui.Tab().Text("Server").Key("server").Child(ui.Column().Padding(16)));
        // Shows the other page. What is on the first one stays as it is.
        page.Value = "server";
        // end: Tabs
        return settings;
    }

    private static Tabs TabSample(Ui ui)
    {
        // snippet: Tab
        var unread = ui.State(3);
        // The `Key` stays the same while the text changes. Without one, the text is the key.
        var inbox = ui.Tab().Key("inbox").Text(unread.Map(n => $"Inbox ({n})"))
            .Child(ui.ScrollView().Child(ui.Column()));
        var sent = ui.Tab().Text("Sent").Child(ui.Column());
        var mail = ui.Tabs().Value("Sent").Children(inbox, sent);
        // end: Tab
        return mail;
    }

    private static Column LabelSample(Ui ui)
    {
        // snippet: Label
        // The heading of a page, for the eyes and for screen readers.
        var title = ui.Label().Text("Downloads").Style(TextStyle.Title);
        var files = ui.State(3);
        var status = ui.Label().Id("status").Text(files.Map(n => $"{n} files"));
        // end: Label
        return ui.Column().Children(title, status);
    }

    private static Button ButtonSample(Ui ui)
    {
        // snippet: Button
        var saved = ui.State(0);
        var save = ui.Button().Id("save").Text("Save")
            .Enabled(saved.Map(n => n < 3))
            .OnClick(() => saved.Value++);
        // end: Button
        return save;
    }

    private static TextInput TextInputSample(Ui ui)
    {
        // snippet: TextInput
        var name = ui.State("");
        var entered = ui.State("");
        var input = ui.TextInput().Id("name").AccessibleLabel("Name").Placeholder("Your name")
            .Value(name)
            // The state takes over what the user types. Without this, no edit stays.
            .OnChange(name.Set)
            // Enter.
            .OnSubmit(() => entered.Value = name.Value);
        // end: TextInput
        return input;
    }

    private static TextArea TextAreaSample(Ui ui)
    {
        // snippet: TextArea
        var notes = ui.State("Milk\nBread");
        var area = ui.TextArea().Id("notes").AccessibleLabel("Notes")
            // Four lines high without this.
            .Grow(1)
            .Value(notes).OnChange(notes.Set);
        // end: TextArea
        return area;
    }

    private static Checkbox CheckboxSample(Ui ui)
    {
        // snippet: Checkbox
        var isAccepted = ui.State(false);
        var terms = ui.Checkbox().Id("terms").Text("I accept the terms")
            .Checked(isAccepted).OnChange(isAccepted.Set);
        // end: Checkbox
        return terms;
    }

    private static Toggle ToggleSample(Ui ui)
    {
        // snippet: Toggle
        var isDark = ui.State(false);
        var dark = ui.Toggle().Id("dark").Text("Dark mode").Checked(isDark).OnChange(isDark.Set);
        // end: Toggle
        return dark;
    }

    private static Slider SliderSample(Ui ui)
    {
        // snippet: Slider
        // A number with a point: `ui.State(30)` would be a state of `int`.
        var volume = ui.State(30.0);
        var slider = ui.Slider().Id("volume").AccessibleLabel("Volume").Step(5)
            .Value(volume).OnChange(volume.Set);
        // end: Slider
        return slider;
    }

    private static ProgressBar ProgressBarSample(Ui ui)
    {
        // snippet: ProgressBar
        var done = ui.State(3.0);
        var progress = ui.ProgressBar().Id("upload").AccessibleLabel("Upload").Maximum(8)
            .Value(done);
        // end: ProgressBar
        return progress;
    }

    private static Image ImageSample(Ui ui)
    {
        // snippet: Image
        // Beside the program, with CopyToOutputDirectory in its project.
        var file = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "logo.png"));
        var logo = ui.Image().Id("logo").AccessibleLabel("Logo of Example").Data(file).Width(120);
        // end: Image
        return logo;
    }

    private static Button DialogSample(Ui ui, Window window)
    {
        // snippet: Dialog
        var name = ui.State("notes.txt");
        var button = ui.Button().Id("rename").Text("Rename").OnClick(() =>
        {
            var text = ui.State(name.Value);
            var dialog = ui.Dialog().Title("Rename");
            dialog.Child(ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
                ui.TextInput().AccessibleLabel("Name").Value(text).OnChange(text.Set),
                ui.Row().Gap(8).Justify(Justify.End).Children(
                    ui.Button().Text("Cancel").OnClick(() => dialog.Close()),
                    // Enter presses it, also in the text input.
                    ui.Button().Text("Rename").Primary(true).OnClick(() =>
                    {
                        name.Value = text.Value;
                        dialog.Close();
                    }))));
            // Returns at once. Until the dialog is closed, the user cannot operate `window`.
            dialog.Open(window);
        });
        // end: Dialog
        return button;
    }

    private static void MessageSample(Ui ui, Window window)
    {
        static void Save() => Console.WriteLine("saved");

        // snippet: Message
        window.OnCloseRequested(() => ui.Message()
            .Title("Save the changes?").Text("They are lost otherwise.")
            .Confirm("Save").OnConfirm(() =>
            {
                Save();
                window.Close();
            })
            .Reject("Don't save").OnReject(() => window.Close())
            // Without a handler, all stays as it is.
            .Cancel("Cancel")
            // Returns at once: what follows the answer is in the handlers.
            .Open(window));
        // end: Message
    }

    private static Button OpenDialogSample(Ui ui, Window window)
    {
        static void Load(string path) => Console.WriteLine(path);

        // snippet: OpenDialog
        var button = ui.Button().Id("open").Text("Open…").OnClick(() => ui.OpenDialog()
            .Extensions("txt", "md").Multiple(true)
            // Runs only if the user has chosen something, so `paths` has at least one.
            .OnConfirm(paths =>
            {
                foreach (var path in paths)
                {
                    Load(path);
                }
            })
            // Returns at once: the platform shows its dialog after this turn.
            .Open(window));
        // end: OpenDialog
        return button;
    }

    private static void SaveDialogSample(Ui ui, Window window)
    {
        static void Save(string path) => Console.WriteLine(path);

        // snippet: SaveDialog
        window.OnCloseRequested(() => ui.Message()
            .Title("Save the changes?").Text("They are lost otherwise.")
            .Confirm("Save…").OnConfirm(SaveAs)
            .Reject("Don't save").OnReject(() => window.Close())
            .Cancel("Cancel")
            .Open(window));

        void SaveAs() => ui.SaveDialog().FileName("notes.txt").Extensions("txt")
            .OnConfirm(path =>
            {
                // The platform has asked already whether to replace a file.
                Save(path);
                window.Close();
            })
            // Without a handler for `Cancel`, all stays as it is.
            .Open(window);
        // end: SaveDialog
    }

    private static void MenuSample(Ui ui, Window window, State<bool> isChanged)
    {
        void Save() => isChanged.Value = false;

        // snippet: Menu
        window.Child(ui.Menu().Text("File").Children(
            ui.MenuItem().Text("Save").Shortcut("Ctrl+S").Enabled(isChanged).OnClick(Save),
            ui.Separator(),
            // Asks each window to close, as its button does.
            ui.MenuItem().Role(MenuRole.Quit)));
        window.Child(ui.Menu().Text("Edit").Children(
            ui.MenuItem().Role(MenuRole.Undo),
            ui.MenuItem().Role(MenuRole.Redo),
            ui.Separator(),
            ui.MenuItem().Role(MenuRole.Cut),
            ui.MenuItem().Role(MenuRole.Copy),
            ui.MenuItem().Role(MenuRole.Paste)));
        // end: Menu
    }

    private static MenuItem MenuItemSample(Ui ui)
    {
        // snippet: MenuItem
        var wraps = ui.State(true);
        var item = ui.MenuItem().Text("Wrap lines")
            .Checked(wraps)
            // `Checked` shows a mark and nothing else: the handler changes it.
            .OnClick(() => wraps.Value = !wraps.Value);
        // end: MenuItem
        return item;
    }

    private static Select SelectSample(Ui ui)
    {
        // snippet: Select
        var paper = ui.State("A4");
        var format = ui.Select().Id("format").AccessibleLabel("Paper")
            .Options("A4", "Letter", "Legal").Value(paper).OnChange(paper.Set);
        // end: Select
        return format;
    }

    private static RadioGroup RadioGroupSample(Ui ui)
    {
        // snippet: RadioGroup
        var sides = ui.State("One");
        var printed = ui.RadioGroup().Id("sides").AccessibleLabel("Sides")
            .Options("One", "Both").Value(sides).OnChange(sides.Set);
        // end: RadioGroup
        return printed;
    }

    private static Table TableSample(Ui ui)
    {
        // snippet: Table
        // Each has a key, a text that no other one has.
        var files = ui.Records(ReadFolder(), file => file.Path);
        // The keys of the selected records.
        var chosen = ui.State<IReadOnlyList<string>>([]);
        var table = ui.Table().Id("files").AccessibleLabel("Files").Multiple(true)
            .Children(
                ui.TableColumn().Text("Name").Grow(1),
                ui.TableColumn().Text("Size").Width(90))
            .Records(files, file => [file.Name, $"{file.Size} kB"])
            .OnChange(chosen.Set)
            // Enter, or a double click.
            .OnSubmit(() => OpenAll(chosen.Value));
        var count = files.Map(all => $"{all.Count} files");
        // Changes one row, and looks at nothing else.
        files.Update("src/main.rs", file => file with { Size = 13 });

        // A right click selects the row first, so it is among the chosen ones.
        table.ContextMenu(ui.Menu().Child(ui.MenuItem().Text("Delete").OnClick(() =>
        {
            foreach (var key in chosen.Value)
            {
                files.Remove(key);
            }
        })));
        // end: Table
        ui.Label().Text(count);
        return table;
    }

    private static List ListSample(Ui ui)
    {
        // snippet: List
        var todos = ui.Records(ReadTodos(), todo => todo.Key);
        // Builds the row of one record, whose signal it gets. `ui.State` is an error in there:
        // what has to last belongs into the record.
        var rows = ui.List().Id("todos").AccessibleLabel("Tasks").Grow(1)
            .Records(todos, todo => ui.Checkbox()
                .Text(todo.Map(one => one.Title))
                .Checked(todo.Map(one => one.IsDone))
                .OnChange(isDone => todos.Put(todo.Value with { IsDone = isDone })));
        // end: List
        return rows;
    }

    private static Table TableColumnSample(Ui ui)
    {
        // snippet: TableColumn
        var files = ui.Records(ReadFolder(), file => file.Path);
        var name = ui.TableColumn().Id("name").Text("Name").Grow(1);
        var size = ui.TableColumn().Id("size").Text("Size").Width(90).TextAlign(TextAlign.End);
        // The application sorts, and says where the arrow is.
        name.OnClick(() =>
        {
            files.SortBy(file => file.Name);
            name.Sort(SortOrder.Ascending);
            size.Sort(SortOrder.None);
        });
        size.OnClick(() =>
        {
            files.SortByDescending(file => file.Size);
            size.Sort(SortOrder.Descending);
            name.Sort(SortOrder.None);
        });
        // end: TableColumn
        return ui.Table().AccessibleLabel("Sorted files").Children(name, size)
            .Records(files, file => [file.Name, $"{file.Size} kB"]);
    }

    private static Separator SeparatorSample(Ui ui)
    {
        // snippet: Separator
        var line = ui.Separator().Id("line");
        // end: Separator
        return line;
    }

    private static Column States(Ui ui)
    {
        // snippet: states
        var name = ui.State("");
        var isAccepted = ui.State(false);

        // Derived signals are computed, not set. `Map` has one input, `Combine` two.
        var greeting = name.Map(text => $"Hello, {text}");
        var isComplete = name.Combine(isAccepted, (text, accepted) => text != "" && accepted);

        var column = ui.Column().Children(
            ui.TextInput().AccessibleLabel("Name").Value(name).OnChange(name.Set),
            ui.Checkbox().Text("I accept the terms").Checked(isAccepted).OnChange(isAccepted.Set),
            ui.Label().Text(greeting),
            ui.Button().Text("Clear").OnClick(() =>
            {
                name.Value = "";
                isAccepted.Value = false;
            }),
            ui.Button().Text("Greet").Enabled(isComplete)
                .OnClick(() => Console.WriteLine($"Hello, {name.Value}")));
        // end: states
        return column;
    }

    private static Column Children(Ui ui)
    {
        // snippet: children
        var list = ui.Column().Gap(4);
        var first = ui.Label().Text("First");
        var second = ui.Label().Text("Second");
        list.Children(first, second);
        list.Insert(0, ui.Label().Text("Before the first"));
        // Takes a node out. It keeps its state and can be a child again.
        second.Detach();
        list.Child(second);
        // Destroys a node: using it again is an error.
        first.Destroy();
        // Destroys all children.
        list.Clear();
        // end: children
        return list;
    }

    public static void Every_kind_of_node_runs()
    {
        Func<Ui, IChild>[] samples =
        [
            ColumnSample, RowSample, GridSample, ScrollViewSample, TabsSample, TabSample,
            LabelSample, ButtonSample, TextInputSample, TextAreaSample, CheckboxSample,
            ToggleSample, SliderSample, ProgressBarSample, ImageSample, SelectSample,
            RadioGroupSample, TableSample, ListSample, TableColumnSample, SeparatorSample, States,
            Children,
        ];
        Run(Shows);

        IEnumerable Shows(Ui ui)
        {
            SettingsWindow(ui);
            var all = ui.Column();
            var window = ui.Window().Child(all);
            all.Children(DialogSample(ui, window), OpenDialogSample(ui, window));
            MessageSample(ui, window);
            SaveDialogSample(ui, window);
            MenuSample(ui, window, ui.State(true));
            window.Child(ui.Menu().Text("View").Child(MenuItemSample(ui)));
            foreach (var sample in samples)
            {
                all.Child(sample(ui));
            }
            yield return null;
        }
    }

    public static void A_window_stays_open_the_first_time()
    {
        Run(Closes);

        static IEnumerable Closes(Ui ui)
        {
            // Keeps the application going.
            ui.Window();
            var window = SettingsWindow(ui);
            yield return null;
            Perform(window, "close");
            yield return null;
            Check.Contains("Close the window", Describe(window));
            Perform(window, "close");
            yield return null;
            Check.That(!TryPerform(window, "close"));
        }
    }

    public static void A_table_of_files()
    {
        Run(Shows);

        static IEnumerable Shows(Ui ui)
        {
            // snippet: records
            var files = ui.Records(ReadFolder(), file => file.Path);
            var chosen = ui.State<IReadOnlyList<string>>([]);

            var table = ui.Table().Grow(1)
                .Children(
                    ui.TableColumn().Text("Name").Grow(1)
                        .OnClick(() => files.SortBy(file => file.Name)),
                    ui.TableColumn().Text("Size").Width(90).TextAlign(TextAlign.End)
                        .OnClick(() => files.SortBy(file => file.Size)))
                .Records(files, file => [file.Name, $"{file.Size} kB"])
                .OnChange(chosen.Set)
                .OnSubmit(() => OpenAll(chosen.Value));

            // It follows the selection and the records.
            var size = files.Selected(chosen).Map(found => found.Sum(file => file.Size));
            var status = ui.Label().Text(size.Map(sum => $"{sum} kB selected"));

            files.Update("src/main.rs", file => file with { Size = 14 });
            // end: records
            ui.Window().Child(ui.Column().Children(table, status));
            const string main = "src/main.rs=main.rs|14 kB", lib = "src/lib.rs=lib.rs|4 kB";
            yield return null;
            yield return Until(() => Rows(table).EndsWith($"{main}, {lib}"));
            Perform(table, "select src/main.rs");
            yield return null;
            // The header of the column "Name".
            Perform(ChildOf(table, 0), "click");
            yield return null;
            yield return Until(() => Rows(table).EndsWith($"{lib}, *{main}"));
            Check.Equal("String(\"14 kB selected\")", Property(status, "text"));
            Opened.Clear();
            Perform(table, "submit");
            yield return null;
            Check.Lines(["src/main.rs"], Opened.Single());
        }
    }

    public static void A_list_of_tasks()
    {
        Run(Shows);

        static IEnumerable Shows(Ui ui)
        {
            // snippet: list-records
            var todos = ui.Records(ReadTodos(), todo => todo.Key);
            var open = todos.Map(all => $"{all.Count(todo => !todo.IsDone)} open");

            // The row is built once. What may change is bound to the signal of the record.
            var rows = ui.List().RowHeight(30).Height(200).Records(todos, todo =>
            {
                // It never changes.
                var key = todo.Value.Key;
                return ui.Row().Children(
                    ui.Checkbox().Text(todo.Map(one => one.Title))
                        .Checked(todo.Map(one => one.IsDone))
                        .OnChange(isDone => todos.Update(key, one => one with { IsDone = isDone })),
                    ui.Button().Text("Remove").OnClick(() => todos.Remove(key)));
            });

            todos.Put(new Todo("3", "Water the plants"));
            todos.SortBy(todo => todo.Title);
            rows.ScrollTo("3");
            // end: list-records
            ui.Window().Child(ui.Column().Children(rows, ui.Label().Text(open)));
            yield return null;
            yield return Until(() => ChildOf(rows, 2) != 0);
            Check.Equal("3 open", open.Value);
        }
    }

    public static void Work_in_a_task_brings_its_result_into_the_interface()
    {
        var folder = AppContext.BaseDirectory;
        Run(Works);

        IEnumerable Works(Ui ui)
        {
            // snippet: async
            var status = ui.State("");
            var count = ui.Button().Text("Count").OnClick(async () =>
            {
                status.Value = "Counting ...";
                // Another thread computes, and the window goes on to react.
                var found = await Task.Run(() => Directory.GetFiles(folder).Length);
                // Here it is the thread of the application again.
                status.Value = $"{found} files";
            });
            // end: async
            ui.Window().Child(ui.Column().Children(count, ui.Label().Text(status)));
            yield return null;
            Perform(count, "click");
            yield return Until(() => status.Value.EndsWith("files"));
        }
    }

    public static void A_thread_brings_its_result_into_the_interface()
    {
        Run(Works);

        static IEnumerable Works(Ui ui)
        {
            // snippet: threads
            var status = ui.State("Loading ...");
            ui.Window().Child(ui.Label().Text(status));

            new Thread(() =>
            {
                // `Post` runs the function on the thread of the application. It returns false
                // once that has ended: then stop working.
                ui.Post(() => status.Value = "Done");
            }).Start();
            // end: threads
            yield return null;
            yield return Until(() => status.Value == "Done");
        }
    }

    public static void Wrong_calls_are_thrown_together_or_go_to_the_handler()
    {
        var text = Printed(Shows, "Column.Gap");
        Check.Contains("Label.Text", text);

        static void Shows()
        {
            // snippet: errors
            var app = new App("dev.nativane.Notes")
                // Gets the errors that arise after the interface was built.
                .OnError(error => Console.Error.WriteLine(error.Message));
            try
            {
                app.Run(ui =>
                {
                    // Two wrong calls: the use of a destroyed node, and a value out of range.
                    var gone = ui.Label();
                    gone.Destroy();
                    gone.Text("too late");
                    ui.Window().Child(ui.Column().Gap(-1));
                });
            }
            catch (InterfaceException wrong)
            {
                // All wrong calls of the function that builds: nothing was shown.
                foreach (var error in wrong.InnerExceptions)
                {
                    Console.Error.WriteLine(error.Message);
                }
            }
            // end: errors
        }
    }

    public static void A_link_is_copied_and_pasted()
    {
        Run(Copies);

        static IEnumerable Copies(Ui ui)
        {
            // snippet: clipboard
            var address = ui.State("");
            var copy = ui.Button().Text("Copy link")
                .OnClick(() => ui.CopyText("https://nativane.dev"));
            var paste = ui.Button().Text("Paste address").OnClick(() => ui.PasteText(text =>
            {
                // It runs later, once. The text is empty without one, or if the user refuses.
                if (text != "")
                {
                    address.Value = text;
                }
            }));
            // end: clipboard
            ui.Window().Child(ui.Row().Children(copy, paste));
            yield return null;
            Perform(copy, "click");
            // Nobody sees when the text is there.
            yield return Until(() =>
                TryPerform(paste, "click") && address.Value == "https://nativane.dev");
        }
    }

    public static void Quitting_closes_every_window()
    {
        var closed = new List<string>();
        new App(Id).Run(ui =>
        {
            // snippet: quit
            var quit = ui.Button().Text("Quit").OnClick(ui.Quit);
            // end: quit
            ui.Window().OnClosed(() => closed.Add("first")).Child(quit);
            ui.Window().OnClosed(() => closed.Add("second"));
            ui.Post(Click);

            void Click()
            {
                if (!TryPerform(quit, "click"))
                {
                    ui.Post(Click);
                }
            }
        });
        Check.Lines(["first", "second"], closed);
    }
}
