using Nativane;
new App("org.example.Small").Run(ui =>
{
    var count = ui.State(0); Label label; Button add, load, wrong;
    ui.Window().Title("Counter").Width(280).Child(ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
        label = ui.Label().Text(count.Map(n => $"Count: {n}")),
        add = ui.Button().Text("Add").OnClick(() => count.Value++),
        wrong = ui.Button().OnClick(() => throw new Exception("no luck")),
        load = ui.Button().Text("Load").OnClick(async () => { await Task.Delay(5); count.Value = 42; })));
    if (!args.Contains("try")) return;
    void Wait() { if (label.Property("text").Contains("42")) { Console.WriteLine(label.Property("text")); ui.Quit(); } else ui.Post(Wait); }
    ui.Post(() => ui.Post(() => { add.Perform("click"); wrong.Perform("click"); load.Perform("click"); Wait(); }));
});
