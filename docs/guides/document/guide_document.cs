// The program of the guide "A document": a small text editor.
using System;
using System.IO;
using System.Text;
using Nativane;

new App("dev.nativane.GuideDocument").Run(ui =>
{
    var doc = new Document(ui);

    // snippet: window
    var text = ui.TextArea().Id("text").AccessibleLabel("Text").Grow(1).Value(doc.Text)
        .OnChange(text =>
        {
            doc.Text.Value = text;
            doc.IsChanged.Value = true;
        })
        .Focus();
    var title = doc.Path.Combine(doc.IsChanged, (path, isChanged) =>
        (path == "" ? "Untitled" : Path.GetFileName(path)) + (isChanged ? " (changed)" : ""));
    doc.Window.Title(title).Child(ui.Column().Padding(8).Align(Align.Stretch).Child(text));
    // end: window

    // snippet: menu
    doc.Window.Child(
        ui.Menu().Text("File").Children(
            Item("menu-new", "New", "Ctrl+N", () => doc.Leave(doc.Clear)),
            Item("menu-open", "Open…", "Ctrl+O", () => doc.Leave(doc.Open)),
            Item("menu-save", "Save", "Ctrl+S", () => doc.Save()),
            ui.Separator(),
            ui.MenuItem().Id("menu-quit").Role(MenuRole.Quit)));

    MenuItem Item(string id, string text, string keys, Action then) =>
        ui.MenuItem().Id(id).Text(text).Shortcut(keys).OnClick(then);
    // end: menu

    // snippet: close
    // The button of the window and "Quit" both ask here.
    doc.Window.OnCloseRequested(() => doc.Leave(() => doc.Window.Close()));
    // end: close
});

// snippet: document
// What the application knows, and what it can do with it.
internal sealed class Document(Ui ui)
{
    internal Window Window { get; } = ui.Window().Id("main").Width(480).Height(320);

    internal State<string> Text { get; } = ui.State("");

    // The path of the file, or empty before there is one.
    internal State<string> Path { get; } = ui.State("");

    internal State<bool> IsChanged { get; } = ui.State(false);

    // end: document

    // snippet: leave
    // Asks what to do with changes, if there are any, and then goes on.
    internal void Leave(Action then)
    {
        if (!IsChanged.Value)
        {
            then();
            return;
        }
        ui.Message().Id("unsaved").Title("Save the changes?").Text("They are lost otherwise.")
            .Confirm("Save").OnConfirm(() => Save(then))
            .Reject("Don't save").OnReject(then)
            .Cancel("Cancel")
            .Open(Window);
    }

    internal void Clear() => Show("", "");

    // end: leave

    // snippet: save
    internal void Save(Action? then = null)
    {
        if (Path.Value != "")
        {
            Write(Path.Value, then);
            return;
        }
        ui.SaveDialog().Id("save-dialog").FileName("note.txt").Extensions("txt")
            .OnConfirm(path => Write(path, then))
            .Open(Window);
    }

    private void Write(string path, Action? then)
    {
        try
        {
            File.WriteAllText(path, Text.Value);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Tell("Cannot save the file", e.Message);
            return;
        }
        Path.Value = path;
        IsChanged.Value = false;
        then?.Invoke();
    }

    // end: save

    // snippet: open
    // Refuses a file that is no text, which would be damaged when it is saved.
    private static readonly UTF8Encoding Utf8 = new(false, throwOnInvalidBytes: true);

    internal void Open() =>
        ui.OpenDialog().Id("open-dialog").Extensions("txt")
            .OnConfirm(paths => Read(paths[0]))
            .Open(Window);

    private void Read(string path)
    {
        try
        {
            Show(Utf8.GetString(File.ReadAllBytes(path)), path);
        }
        catch (Exception e) when (
            e is IOException or UnauthorizedAccessException or DecoderFallbackException)
        {
            Tell("Cannot open the file", e.Message);
        }
    }

    private void Show(string text, string path)
    {
        Text.Value = text;
        Path.Value = path;
        IsChanged.Value = false;
    }

    private void Tell(string title, string text) =>
        ui.Message().Id("error").Title(title).Text(text).Open(Window);

    // end: open
}
