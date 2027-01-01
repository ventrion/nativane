using Nativane;
static class Ok
{
    static void Build(Ui ui, string[] names)
    {
        ui.Window().Width(320).Height(Length.Auto).Child(ui.Column().Padding(8).Padding(new Insets(Top: 4, Left: 2)).Children(names.Select(n => ui.Label().Text(n))));
        ui.Select().Options("A4", "Letter").Options(names).Options([.. names, "x"]).OnChange(async v => await Task.Delay(v.Length));
        ui.Button().OnClick(Save).OnClick(SaveAsync).OnClick(async () => { }).OnClick(() => Task.CompletedTask).OnClick(ui.Quit);
        ui.Image().Data(File.ReadAllBytes("x.png"));
        ui.Column().AlignSelf(AlignSelf.End).Children(ui.Label(), ui.Button(), ui.Row());
        ui.Window().Child(ui.Table().Children(ui.TableColumn().Text("a")));
        ui.Menu().Children(ui.MenuItem(), ui.Separator(), ui.Menu());
        List<int> plain = [1]; Nativane.List list = ui.List();
    }
    static void Save() { }
    static async Task SaveAsync() => await Task.Yield();
}
