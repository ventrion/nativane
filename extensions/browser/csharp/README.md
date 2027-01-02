# Nativane.Browsing

A browser view: a page of the web, or HTML of the application, shown by the engine of the platform, in an application with [Nativane](https://nativane.dev): WebKitGTK on Linux, WKWebView on macOS.

**Experimental**, as the binding for C# is: the functions may change, so name the exact version that you use. The library shows a page only once your application knows its address, and we test that hard. Do not rest a decision that matters on it alone, such as whether somebody may enter a password: a page of others is a page of others.

The package brings the version of `Nativane` along that it needs. On Linux the system needs GTK 4.14 and WebKitGTK 6.0, version 2.44 or later, as Ubuntu 24.04 has it:

| System | To run an application |
|---|---|
| Debian, Ubuntu | `sudo apt install libgtk-4-1 libwebkitgtk-6.0-4` |
| Fedora | `sudo dnf install gtk4 webkitgtk6.0` |

**On Ubuntu 24.04** the application also needs an AppArmor profile, without which no page is shown and the view has an `OnError`: [what it needs](https://nativane.dev/docs/browser/#what-it-needs).

**The package has nothing for Windows yet.** There an application with it builds, and making a `Browser` is an error.

A small browser with an address, back and forward, and HTML of the application that sends what is typed in it:

```csharp
// A small browser: an address, a page, and what the user does there. "Notes" shows HTML of the
// application instead, which sends what is typed in it.
using System.Linq;
using Nativane;
using Nativane.Browsing;

const string notes = """
    <!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>
    """;

new App("dev.nativane.Browser").Run(ui =>
{
    // Without an address on the command line it begins with the notes.
    var first = args.FirstOrDefault() ?? "";
    var address = ui.State(first);
    var typed = ui.State(first);
    var title = ui.State("");
    var problem = ui.State("");

    var page = new Browser(ui).Id("page").AccessibleLabel("Page").Address(address).Grow(1);
    if (first == "")
    {
        page.Html(notes);
    }
    page.OnAddress(now =>
        {
            address.Value = now;
            typed.Value = now;
            problem.Value = "";
        })
        .OnTitle(title.Set)
        .OnError(problem.Set)
        // It opens no window; here the page takes the place of the one before.
        .OnNewWindow(address.Set)
        .OnMessage(note => page.Send($"{note.EnumerateRunes().Count()} characters"));

    var go = ui.TextInput()
        .Id("address")
        .AccessibleLabel("Address")
        .Value(typed)
        .OnChange(typed.Set)
        .OnSubmit(() =>
        {
            problem.Value = "";
            if (typed.Value == address.Value)
            {
                page.Reload();
            }
            else
            {
                address.Value = typed.Value;
            }
        })
        .Grow(1);
    var bar = ui.Row().Gap(8).Children(
        ui.Button().Id("back").Text("Back").OnClick(() => page.Back()),
        ui.Button().Id("forward").Text("Forward").OnClick(() => page.Forward()),
        ui.Button().Id("reload").Text("Reload").OnClick(() => page.Reload()),
        go,
        ui.Button().Id("notes").Text("Notes").OnClick(() =>
        {
            typed.Value = "";
            address.Value = "";
            page.Html(notes);
        }));

    ui.Window().Id("main").Title(title).Width(720).Height(520).Child(
        ui.Column().Padding(12).Gap(8).Children(
            bar,
            page,
            ui.Label().Id("problem").Text(problem)));
});
```

[The browser view](https://nativane.dev/docs/browser/) says what a page may do and where the platforms differ.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
