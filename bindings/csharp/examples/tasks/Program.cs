// A list of tasks: add one with Enter, tick it off, remove it, count the open ones, and show
// only those.
using System.Collections.Immutable;
using System.Linq;
using Nativane;

new App("dev.nativane.Tasks").Run(ui =>
{
    var made = 0;
    // Whether each task is done, by its number.
    var tasks = ui.State(ImmutableDictionary<int, bool>.Empty);
    var draft = ui.State("");
    var isOpenOnly = ui.State(false);

    var list = ui.Column().Id("list").Gap(4).Align(Align.Stretch);
    var input = ui.TextInput().Id("new").AccessibleLabel("New task").Placeholder("What is to do?")
        .Grow(1).Value(draft).OnChange(draft.Set).Focus();
    // The same for Enter in the input and for the button.
    input.OnSubmit(Add);

    ui.Window().Id("main").Title("Tasks").Width(360).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Row().Gap(8).Children(
                input,
                ui.Button().Id("add").Text("Add")
                    .Enabled(draft.Map(text => text.Trim() != "")).OnClick(Add)),
            list,
            ui.Row().Gap(8).Align(Align.Center).Children(
                ui.Label().Id("count").Grow(1)
                    .Text(tasks.Map(all => $"{all.Count(task => !task.Value)} open")),
                ui.Checkbox().Id("open-only").Text("Open only").OnChange(isOpenOnly.Set))));

    void Add()
    {
        var title = draft.Value.Trim();
        if (title == "")
        {
            return;
        }
        var number = ++made;
        tasks.Value = tasks.Value.Add(number, false);
        list.Child(TaskRow(number, title));
        draft.Value = "";
        input.Focus();
    }

    // One row of the list. What removes it takes its data out of the state too.
    Row TaskRow(int number, string title)
    {
        var row = ui.Row().Id($"task-{number}").Gap(8).Align(Align.Center)
            .Visible(isOpenOnly.Combine(
                tasks, (openOnly, all) => !(openOnly && all.GetValueOrDefault(number))));
        return row.Children(
            ui.Checkbox().Id($"done-{number}").Text(title).Grow(1)
                .OnChange(isDone => tasks.Value = tasks.Value.SetItem(number, isDone)),
            ui.Button().Id($"remove-{number}").Text("Remove").OnClick(() =>
            {
                tasks.Value = tasks.Value.Remove(number);
                row.Destroy();
            }));
    }
});
