<!-- Generated from the API of Nativane. Do not edit. -->
# Use the browser view

**Experimental:** its functions may change. The library shows a page only once your application knows its address, and we test that hard. Do not rest a decision that matters on it alone, such as whether somebody may enter a password: a page of others is a page of others.

`browser(ui)` makes a node that shows a page of the web, or HTML of the application, with the engine of the platform: WebKitGTK on Linux, WKWebView on macOS. It is an extension, a package of its own next to Nativane's, in the same version.

## Add it

| Language | Package | It begins with |
|---|---|---|
| Rust | the crate `nativane-browser` | `use nativane_browser::browser;` |
| C++ | the archive `nativane-browser` of the release, with `find_package(nativane-browser)` and the target `nativane-browser::nativane-browser` | `#include <nativane_browser.hpp>`, after the header of the platform |
| Python | the package `nativane-browser` | `from nativane_browser import browser` |
| Go | the module `github.com/ventrion/nativane/extensions/browser/go` | `import browser "github.com/ventrion/nativane/extensions/browser/go"` |
| TypeScript | the package `@nativane/browser` | `import { browser } from "@nativane/browser"` |
| C#, experimental | `Nativane.Browsing`, for now from a checkout, see below | `using Nativane.Browsing;`, `new Browser(ui)` |

**C# from a checkout:** the package is not on NuGet yet. Set up the project as the [reference](https://nativane.dev/docs/reference/csharp/#install-it) says, and build the library of the browser view in the checkout: `cargo build -p nativane-browser --lib --no-default-features --features "c-abi widget"`. On Linux that needs the development files of WebKitGTK too, such as `libwebkitgtk-6.0-dev`. Then add to the project, beside the lines for Nativane:

- a `ProjectReference` to `../nativane/extensions/browser/csharp/Nativane.Browsing.csproj`,
- a line `None` like that for `*nativane_ffi`, which copies `../nativane/target/debug/*nativane_browser.so` beside the program. The file ends with `.dylib` on macOS.

## What it needs

On macOS nothing: WKWebView is part of the system. On Linux it needs GTK 4.14 and **WebKitGTK 6.0, version 2.44 or later**, which Ubuntu 24.04, the oldest system of Nativane, came with as 2.44.0. Keep it up to date, as the engine reads what anybody has written, and [older versions differ](#where-the-platforms-differ).

| System | To build an application | To run it |
|---|---|---|
| Debian, Ubuntu | `sudo apt install libgtk-4-dev libwebkitgtk-6.0-dev` | `sudo apt install libgtk-4-1 libwebkitgtk-6.0-4` |
| Fedora | `sudo dnf install gtk4-devel webkitgtk6.0-devel` | `sudo dnf install gtk4 webkitgtk6.0` |

Nothing else of Nativane needs WebKitGTK.

**Ubuntu 24.04 needs one thing more: an AppArmor profile for your application.** The sandbox of the engine needs user namespaces, which Ubuntu 24.04 gives only to a program whose profile says so. Without one no view of the engine is made, also while you develop the application: the place of the view stays empty, the application runs on, each address or HTML that it gives is an `on_error`, and the first one also writes a line to the standard error. The error says:

```text
The sandbox of the web engine is not allowed for this program on this system, so no page is shown. On Ubuntu 24.04 give your program an AppArmor profile with `userns`, as in https://nativane.dev/docs/browser/#what-it-needs.
```

To find this out, the library runs `bwrap` once before the first view, which takes a few milliseconds. The sandbox stays on: nothing here switches it off. This file, say `/etc/apparmor.d/my-application`, allows it to the program that it names, and `sudo apparmor_parser -r /etc/apparmor.d/my-application` loads it. The package of your application should bring it along:

```text
abi <abi/4.0>,
profile my-application /opt/my-application/my-application flags=(unconfined) {
  userns,
}
```

In Python the program is the interpreter, such as that of a virtual environment of your application, at the place to which its link leads, and in TypeScript it is `node`. Ubuntu 26.04 needed no profile when we tried it.

**If the engine is missing** when an application runs:

- A program in Rust, C++ or Go does not start. The loader of the system names the file: `error while loading shared libraries: libwebkitgtk-6.0.so.4: cannot open shared object file: No such file or directory`.
- In Python and TypeScript the application runs, and making a view is an error that ends with what to install: `the library nativane_browser cannot be loaded: libwebkitgtk-6.0.so.4: cannot open shared object file: No such file or directory. The variable NATIVANE_BROWSER_LIBRARY can name the file. The browser view needs WebKitGTK 6.0: install libwebkitgtk-6.0-4 on Debian and Ubuntu, or webkitgtk6.0 on Fedora`.
- In C# making a view is the same error, without the variable. `Run` throws it if the view is made in the build function, and `OnError` is told of a later one.

## A small browser

An address, back and forward, and HTML of the application that sends what is typed in it. The imports of Nativane itself, and the function `main`, are as in every application.

In Rust:

```rust
use nativane::{App, RunError};
use nativane_browser::browser;

const NOTES: &str = "<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>";

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Browser").run(|ui| {
        // Without an address on the command line it begins with the notes.
        let address = ui.state(std::env::args().nth(1).unwrap_or_default());
        let typed = ui.state(address.get());
        let title = ui.state(String::new());
        let problem = ui.state(String::new());

        let page = browser(ui)
            .id("page")
            .accessible_label("Page")
            .address(address)
            .grow(1);
        if address.get().is_empty() {
            page.html(NOTES);
        }
        page.on_address(move |now| {
            address.set(now.clone());
            typed.set(now);
            problem.set(String::new());
        })
        .on_title(move |now| title.set(now))
        .on_error(move |why| problem.set(why))
        // It opens no window; here the page takes the place of the one before.
        .on_new_window(move |wanted| address.set(wanted))
        .on_message(move |note| {
            page.send(&format!("{} characters", note.chars().count()));
        });

        let go = ui
            .text_input()
            .id("address")
            .accessible_label("Address")
            .value(typed)
            .on_change(move |text| typed.set(text))
            .on_submit(move || {
                problem.set(String::new());
                match typed.get() == address.get() {
                    true => _ = page.reload(),
                    false => address.set(typed.get()),
                }
            })
            .grow(1);
        let button = |id: &str, text: &str| ui.button().id(id).text(text);
        let bar = ui
            .row()
            .gap(8)
            .child(button("back", "Back").on_click(move || _ = page.back()))
            .child(button("forward", "Forward").on_click(move || _ = page.forward()))
            .child(button("reload", "Reload").on_click(move || _ = page.reload()))
            .child(go)
            .child(button("notes", "Notes").on_click(move || {
                typed.set(String::new());
                address.set(String::new());
                page.html(NOTES);
            }));
        let status = ui.label().id("problem").text(problem);
        ui.window()
            .id("main")
            .title(title)
            .width(720)
            .height(520)
            .child(
                ui.column()
                    .padding(12)
                    .gap(8)
                    .child(bar)
                    .child(page)
                    .child(status),
            );
    })
}
```

In C++:

```cpp
using nativane_browser::browser;

constexpr const char* notes = R"html(<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>)html";

// The characters of a text in UTF-8: all bytes but those that go on with one.
auto characters(const std::string& text)
{
    return std::ranges::count_if(text, [](char byte) { return (byte & 0xC0) != 0x80; });
}

int main(int argc, char** argv)
{
    return nativane::app("dev.nativane.Browser").run([=](nativane::ui ui) {
        // Without an address on the command line it begins with the notes.
        const std::string first = argc > 1 ? argv[1] : "";
        auto address = ui.state(first);
        auto typed = ui.state(first);
        auto title = ui.state("");
        auto problem = ui.state("");

        auto page = browser(ui).id("page").accessible_label("Page").address(address).grow(1);
        if (first.empty())
            page.html(notes);
        page.on_address([=](const std::string& now) {
                address.set(now);
                typed.set(now);
                problem.set("");
            })
            .on_title([=](const std::string& now) { title.set(now); })
            .on_error([=](const std::string& why) { problem.set(why); })
            // It opens no window; here the page takes the place of the one before.
            .on_new_window([=](const std::string& wanted) { address.set(wanted); })
            .on_message([=](const std::string& note) {
                page.send(std::format("{} characters", characters(note)));
            });

        auto go = ui.text_input()
                      .id("address")
                      .accessible_label("Address")
                      .value(typed)
                      .on_change([=](std::string text) { typed.set(text); })
                      .on_submit([=] {
                          problem.set("");
                          if (typed.get() == address.get())
                              page.reload();
                          else
                              address.set(typed.get());
                      })
                      .grow(1);
        auto button = [&](const char* id, const char* text) {
            return ui.button().id(id).text(text);
        };
        auto bar = ui.row()
                       .gap(8)
                       .child(button("back", "Back").on_click([=] { page.back(); }))
                       .child(button("forward", "Forward").on_click([=] { page.forward(); }))
                       .child(button("reload", "Reload").on_click([=] { page.reload(); }))
                       .child(go)
                       .child(button("notes", "Notes").on_click([=] {
                           typed.set("");
                           address.set("");
                           page.html(notes);
                       }));
        auto status = ui.label().id("problem").text(problem);
        ui.window().id("main").title(title).width(720).height(520).child(
            ui.column().padding(12).gap(8).child(bar).child(page).child(status));
    });
}
```

In Python:

```python
from nativane_browser import browser

NOTES = """<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>"""


def build(ui: Ui) -> None:
    # Without an address on the command line it begins with the notes.
    first = sys.argv[1] if len(sys.argv) > 1 else ""
    address = ui.state(first)
    typed = ui.state(first)
    title = ui.state("")
    problem = ui.state("")

    page = browser(ui).id("page").accessible_label("Page").address(address).grow(1)
    if not first:
        page.html(NOTES)

    def arrived(now: str) -> None:
        address.set(now)
        typed.set(now)
        problem.set("")

    def count(note: str) -> None:
        page.send(f"{len(note)} characters")

    # It opens no window; here the page takes the place of the one before.
    page.on_address(arrived).on_title(title.set).on_error(problem.set)
    page.on_new_window(address.set).on_message(count)

    def enter() -> None:
        problem.set("")
        if typed.get() == address.get():
            page.reload()
        else:
            address.set(typed.get())

    def show_notes() -> None:
        typed.set("")
        address.set("")
        page.html(NOTES)

    def button(id: str, text: str) -> Button:
        return ui.button().id(id).text(text)

    go = (
        ui.text_input()
        .id("address")
        .accessible_label("Address")
        .value(typed)
        .on_change(typed.set)
        .on_submit(enter)
        .grow(1)
    )
    bar = (
        ui.row()
        .gap(8)
        .child(button("back", "Back").on_click(page.back))
        .child(button("forward", "Forward").on_click(page.forward))
        .child(button("reload", "Reload").on_click(page.reload))
        .child(go)
        .child(button("notes", "Notes").on_click(show_notes))
    )
    status = ui.label().id("problem").text(problem)
    ui.window().id("main").title(title).width(720).height(520).child(
        ui.column().padding(12).gap(8).child(bar).child(page).child(status)
    )
```

In Go:

```go
const notes = `<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>`

func main() {
	if err := nativane.NewApp("dev.nativane.Browser").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	// Without an address on the command line it begins with the notes.
	var first string
	if len(os.Args) > 1 {
		first = os.Args[1]
	}
	address := nativane.NewState(ui, first)
	typed := nativane.NewState(ui, first)
	title := nativane.NewState(ui, "")
	problem := nativane.NewState(ui, "")

	page := browser.New(ui).
		ID("page").
		AccessibleLabel("Page").
		BindAddress(address).
		Grow(1)
	if first == "" {
		page.Html(notes)
	}
	page.OnAddress(func(now string) {
		address.Set(now)
		typed.Set(now)
		problem.Set("")
	}).
		OnTitle(title.Set).
		OnError(problem.Set).
		// It opens no window; here the page takes the place of the one before.
		OnNewWindow(address.Set).
		OnMessage(func(note string) {
			page.Send(fmt.Sprintf("%d characters", utf8.RuneCountInString(note)))
		})

	enter := ui.TextInput().
		ID("address").
		AccessibleLabel("Address").
		BindValue(typed).
		OnChange(typed.Set).
		OnSubmit(func() {
			problem.Set("")
			if typed.Get() == address.Get() {
				page.Reload()
			} else {
				address.Set(typed.Get())
			}
		}).
		Grow(1)
	button := func(id, text string, click func()) nativane.Button {
		return ui.Button().ID(id).Text(text).OnClick(click)
	}
	bar := ui.Row().Gap(8).Children(
		button("back", "Back", func() { page.Back() }),
		button("forward", "Forward", func() { page.Forward() }),
		button("reload", "Reload", func() { page.Reload() }),
		enter,
		button("notes", "Notes", func() {
			typed.Set("")
			address.Set("")
			page.Html(notes)
		}),
	)
	status := ui.Label().ID("problem").BindText(problem)
	ui.Window().ID("main").BindTitle(title).Width(720).Height(520).Child(
		ui.Column().Padding(12).Gap(8).Children(bar, page, status),
	)
	return nil
}
```

In TypeScript:

```ts
import { browser } from "@nativane/browser";

const NOTES = `<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>`;

await run("dev.nativane.Browser", (ui) => {
  // Without an address on the command line it begins with the notes.
  const first = process.argv[2] ?? "";
  const address = ui.state(first);
  const typed = ui.state(first);
  const title = ui.state("");
  const problem = ui.state("");

  const page = browser(ui).id("page").accessibleLabel("Page").address(address).grow(1);
  if (first === "") page.html(NOTES);
  page
    .onAddress((now) => {
      address.set(now);
      typed.set(now);
      problem.set("");
    })
    .onTitle((now) => title.set(now))
    .onError((why) => problem.set(why))
    // It opens no window; here the page takes the place of the one before.
    .onNewWindow((wanted) => address.set(wanted))
    .onMessage((note) => page.send(`${[...note].length} characters`));

  const enter = () => {
    problem.set("");
    if (typed.get() === address.get()) page.reload();
    else address.set(typed.get());
  };
  const showNotes = () => {
    typed.set("");
    address.set("");
    page.html(NOTES);
  };

  const button = (id: string, text: string) => ui.button().id(id).text(text);
  const bar = ui.row()
    .gap(8)
    .child(button("back", "Back").onClick(() => page.back()))
    .child(button("forward", "Forward").onClick(() => page.forward()))
    .child(button("reload", "Reload").onClick(() => page.reload()))
    .child(
      ui.textInput()
        .id("address")
        .accessibleLabel("Address")
        .value(typed)
        .onChange((now) => typed.set(now))
        .onSubmit(enter)
        .grow(1),
    )
    .child(button("notes", "Notes").onClick(showNotes));
  ui.window().id("main").title(title).width(720).height(520).child(
    ui.column()
      .padding(12)
      .gap(8)
      .child(bar)
      .child(page)
      .child(ui.label().id("problem").text(problem)),
  );
});
```

In C#:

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

## What it does

- **`address` and `html`:** the one that is given last is shown. An address begins with `http://` or `https://`. While HTML is shown, `address` is empty. An empty value takes nothing of the other away.
- **What the application gives takes the page before away at once,** whatever that page is doing: `address`, `html`, `back`, `forward`, `reload`, and an address that an agent enters. Nothing of it is heard any more, also not what was waiting for a handler.
- **A page is shown once its address is known and `on_address` was handled.** Until then the view is empty, in the colour of the window, also where the user follows a link: for a few hundredths of a second on a quick connection, longer if the page is slow or busy. The page before stays until the server has answered. So a page is never seen under the address of another one.
- **`on_address`** tells where the user or the page itself has gone, and where `back`, `forward` or an agent has led. Where a page only wants to go is not told. A state that follows `on_address` keeps the two together. Another address in the same page, as with `history.pushState`, is told a moment after it. A slow handler delays the page.
- **A program in C** that gives a function for `on_address` has to call `nativane_browser_browser_address_heard` once after each event, when it has handled it. Without it nothing is shown after the first event. The bindings do it.
- **The same address once more** loads it again, unless it is what is shown, or on its way as the application has given it. So a page that has gone elsewhere cannot keep the application from its own address.
- **Where the server leads** is what is shown for the address that was given, as `http://example.org` may lead to `https://www.example.org`: to give it once more does nothing. `on_address` tells the address of the page. An agent reads that too, until a signal that nobody changes gives its own address once more; then it reads this one. All of it is only for redirects of the server itself, and until something happens to that page: if it goes on, by a script or with `Refresh`, is loaded again, or gives itself another address with `history.pushState` or a place in it, it is another page.
- **A signal that nobody changes** brings the user back, as an edit is undone. If the page goes elsewhere by itself, that is undone too: after five times in ten seconds nothing is shown, with an `on_error`, until the application gives something else, or the same once those ten seconds are over. Take the address over in `on_address`, or give it as a plain value, which undoes nothing.
- **A page that cannot be loaded** is an `on_error` with a text for people. If the application has given its address, nothing is shown then. If the user has followed a link, the page with the link stays. `reload`, or the same address once more, tries again.
- **`back` and `forward`** load the page again from its address, and leave out HTML. With nothing to go to they do nothing. It is the same when the user goes back with a key or the menu, or a page does with `history.back()`; a page that does so more than five times in ten seconds without the user is taken away. 100 addresses are kept in each direction.
- **`reload`** gives HTML once more. If the page itself or the user asks for that, nothing happens and the page stays.
- **Hidden, moved, or on a page of Tabs that is not shown,** it keeps its page.
- **Size:** 300 by 150 by nature, as an `<iframe>`, so give it `grow` or a size.

### How a page is taken away

Each thing that the application gives gets a new view of the engine, with a process of its own, and the one before is given up: out of the window, with its dialogs, and its process is killed. The page is not asked and has no say in it. In the new view there is no page yet that could stop the load, go elsewhere or be busy.

That costs a new process, and this is lost with the page:

- its `sessionStorage`, where it was scrolled to, and what was typed in it, also with `back` and `reload`; cookies and `localStorage` stay
- what was sent with a form: `reload` and `back` ask for the address without it
- entries that a page has made with `history.pushState`: `back` loads their address
- the entries for back and forward in the menu of a page lead no further than what was given last

Links that the user follows, and where a page goes by itself, stay in the same view as in any browser. There a page can hold the user up, but `address` says that it is still this page. No engine keeps a page to show it again as it was.

### How it is known which page is there

1. **The view is hidden before another page can come.** The engine asks the library for each answer of a server, and the library hides the view before it says yes. No other page comes without that.
2. **The page that has come is asked for its `location`,** in a world that no script of a page reaches. It has to have the scheme, the host and the port of the answer that was permitted.
3. **The application is told,** if it does not know the address yet. Once that is handled, the page paints where nobody sees it, as the engine still has the picture of the page before. Then the view is shown.

While it is hidden, the view gets no click, key or drag, and a screen reader does not find it. Nothing stays hidden without an end: after 60 seconds without an answer of the server, or 30 from the first answer until a page is shown, nothing is shown, with an `on_error`. A page that goes on meanwhile gains no time. Only while the view is not drawn, as in a window that is covered or with a width or a height of 0, a page that is ready waits without an end. The same happens to a page that comes without a permission or cannot say where it is.

**A page can put this off, but not without an end.** On macOS its answer waits behind all that it has asked for before, and a page that clicks refused links without a pause is asked for seconds. It stays hidden meanwhile, and the 30 seconds go on. WebKit itself ends a page once 50,000 of its messages wait, which is an `on_error` too. Another address in the same document, as with `history.pushState`, waits in the same way while the page is shown: until then the application knows the one before, which is of the same origin.

## Messages

A script in the HTML of the application has `nativane.send(text)`, which `on_message` gets, and `nativane.onmessage = (text) => {}`, which gets what `send` is given. What comes too early waits: for the page, and then for `onmessage`. Everything is a text without a NUL of at most 10,000,000 characters, as JavaScript counts them; use JSON for more. When the application gives something else, messages of the HTML that it has not heard yet are lost.

**Only that HTML has them.** As soon as another page is there, whatever has brought it, nobody gets a message and none is heard. `send` does nothing then, as the application may not know it yet; if it has given an address itself, `send` is an error. A frame in the HTML that shows a page of others has no messages either. A script or a frame that the HTML takes from others without an origin of its own (`<script src>`, `srcdoc`) is part of the HTML and has all that it has. So put no text of others into it unescaped.

## What a page may not do

| | |
|---|---|
| open a window | `on_new_window` gets the address, if it is one of the web |
| download | refused, with an `on_error` |
| ask for a name and a password (HTTP 401) | nobody is asked; the page of the server for that is shown, so a site with such a login does not work |
| camera, microphone, screen, place, notifications | refused without a question to the user |
| read the clipboard | with GTK4 refused; on macOS WebKit shows a small menu "Paste", and the page gets the text only if the user chooses that |
| the whole screen, printing | nothing happens |
| other addresses: `file:`, `mailto:`, those of other programs | refused, also behind a redirect. For the page itself with an `on_error` |
| keep something | cookies and all else are gone at the end of the view, and no other view sees them |

**What a page can cause without end** is limited. Ten errors and ten new windows are told, and no more until the user clicks, types or drops something, or the application gives something. Of addresses and titles the newest is told, at most ten times in a second. A title has at most 1,000 characters.

The user may choose a file for a page, or drop something into it, which a page gets that takes it. Else a dropped file is not shown. The sandbox of the engine is on; nothing here turns it off.

## Where the platforms differ

| | GTK4 | macOS |
|---|---|---|
| `alert`, `confirm`, `prompt` | shown in the view, once the page is shown; before that the answers are "no" and nothing | nothing is shown; the answers are "no" and nothing |
| a page that asks for a `file:` address | the engine ignores it, and nobody hears of it | the same |
| a page that the server sends with `Content-Security-Policy: sandbox`, without `allow-scripts` | shown | on macOS 15 no script runs there that could say where it is: not shown, with an `on_error` |
| the sound of a page that is not shown yet | muted | can be heard |
| `navigator.permissions.query` for the place | "denied" | "prompt" on macOS 15, but nobody is asked and it is refused |
| a PDF | shown by a page of the engine | refused as a download, also in an `<iframe>`, as the view for it has a button that writes the file and opens Preview |
| Tab in the page | goes to all fields, buttons and links | to buttons and links only with the setting "Keyboard navigation" |

**Camera, microphone and screen** are switched off on macOS with `mediaDevicesEnabled`, a setting of WebKit that Apple does not document. Whoever gives an application to the App Store should know that Apple may object to it. Without it a page could open the dialog of macOS for the screen, from an empty frame; the camera and the microphone would still be refused. A page there can also ask to recognise speech: WebKit asks the library, which refuses.

**What is left on macOS:** a PDF that a page embeds with `<embed>` or `<object>` is shown, as WebKit asks nobody about it. If the user presses "Open with Preview" there, WebKit writes the file and starts Preview. No setting in the headers refuses that alone, and a rule for content cannot go by the type of a file.

The process of a page that was taken away ends when WebKit likes to, as its headers have nothing for that. So a busy script may go on unseen for more than 30 seconds. And a link that an installed program claims may open there. Before that its view has to be gone, which the loop of AppKit does with the autorelease pool of each turn. Whoever turns that loop by hand needs a pool around each turn; without one the page goes on for as long as the program runs, and takes time from all others.

A menu that is open there, of the page or of a `<select>`, may stay until the user closes it, also when its page has been taken away. What is chosen in it then reaches nobody.

**What is left with GTK4:** a page that floods the engine can keep the whole window from being drawn for 20 seconds and more on a busy machine. Page and address stand still together, so nothing wrong is seen.

**With an older WebKitGTK**, also that of Ubuntu 24.04, the tests find this, which they do not with 2.54.5. In each case the page is not shown, or says less:

| | 2.52.6, of Ubuntu 24.04 with its updates | 2.44.0, as it came out |
|---|---|---|
| a frame that a server leads to `file:` | the process of the engine ends: `on_error`, and the page is gone | the same is likely: the process ends there too |
| a page that the server sends with `Content-Security-Policy: sandbox` | shown | not shown, with an `on_error` |
| an answer with an error of HTTP and nothing in it, such as 404 | `on_error` | no `on_error` comes |

## Windows and the browser

The browser view does not run on Windows or in a browser yet.

- **In Rust** an application with it builds there and runs, but the place of the node stays empty: no page is shown, no event comes and no error says why.
- **C++, Python, Go and C#** have no package for Windows. **That for TypeScript** can be installed there, but has no library for it: making a view is an error that says so.
