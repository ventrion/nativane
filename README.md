# Nativane

Nativane is a UI toolkit for native applications that are written as code. One API drives each platform's own controls, and a coding agent can inspect, operate and correct the running application. See it in the browser at [nativane.dev](https://nativane.dev/).

```rust
use nativane::{Align, App, RunError};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Counter").run(|ui| {
        let count = ui.state(0);

        ui.window().title("Counter").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(ui.label().id("count").text(count.map(|n| format!("Count: {n}"))))
                .child(
                    ui.button()
                        .id("increment")
                        .text("Increment")
                        .on_click(move || count.update(|n| *n += 1)),
                ),
        );
    })
}
```

What takes time, a download for example, runs in a thread of its own and sends its results into the interface with `ui.sender`; [examples/progress.rs](crates/nativane/examples/progress.rs) shows its progress and cancels it.

## Where it stands

<!-- state: begin -->

**Works:**

- Applications in Rust, on Linux with GTK4, on Windows with the controls of Win32, on macOS with those of AppKit, and as WebAssembly in the browser, where the controls are HTML elements.
- The same in C++20, Python 3.11 and Go 1.24 or later, on Linux with GTK4, on Windows and on macOS: [bindings/cpp](bindings/cpp/README.md), [bindings/python](bindings/python/README.md), [bindings/go](bindings/go/README.md). They stand on a C ABI, which other languages and programs in C can use too.
- The same in TypeScript on Node 24 or later, which goes on while the application runs: [bindings/typescript](bindings/typescript/README.md). Below is what it cannot do yet.
- The same in C# on .NET 10 or later, which is experimental: [bindings/csharp](bindings/csharp/README.md). Its names may still change. F# can use the same package; two small programs test that.
- Windows, dialogs, questions to the user and the platform's dialogs for files; columns, rows, grids, scroll views and tabs; labels, buttons, one-line and multi-line text fields, check boxes, switches, radio buttons, selects, sliders and progress bars; images from PNG and JPEG files; tables and lists of 100,000 records, and tables that stay sorted by a click on their headers; Labels that are headings or name the control beside them for screen readers; menus, context menus and shortcuts; copying and pasting texts. Columns, rows and grids with a name are groups for screen readers. With GTK4 an application follows the dark style of the desktop, and menu entries such as Copy are in the language of the user. A NativeHost takes a widget of the platform, such as one that shows a video, and an agent reads and operates what the widget tells of. With GTK4, Win32 and AppKit it also tries the widget itself with the pointer and keys (`press`, `drag`, `wheel`, `key`, `type`, `hover`). [examples/contacts.rs](crates/nativane/examples/contacts.rs) is an address book that uses most of them.
- A program that exists already, in Rust, C, C++, Python, Go or C#, shows a page or a panel of Nativane in its own window, with GTK4, Win32 or AppKit: [Put Nativane into an application that you have](docs/guides/embedding.md).
- An extension is a widget of your own for Rust, C++, Python, Go, TypeScript and C#, made from one description, with its packages: [Write an extension](docs/extensions.md).
- The canvas, the extension `nativane-canvas`, draws charts, ratings and diagrams with parts that the user chooses with the mouse, the keyboard or a screen reader, with GTK4, Win32, AppKit and in the browser: [The canvas](docs/canvas.md).
- The browser view, the extension `nativane-browser`, is experimental: its functions may change. It shows a page of the web, or HTML of the application, with GTK4 and on macOS: [The browser view](extensions/browser/README.md).
- One command, `nativane skill install`, puts the skill for coding agents into the project of an application, and `nativane skill` says when that one is older than the command.
- Packages: [crates.io](https://crates.io/crates/nativane), [PyPI](https://pypi.org/project/nativane/), a module for Go, and with each [release](https://github.com/ventrion/nativane/releases) an archive for C, C++ and Go. Those for TypeScript on npm, those for C# on NuGet, and those of the browser view begin with version 0.3.0.

**Not there:**

- No tree view, password field, spin box, chooser of dates or colors, or field that both takes text and offers options, and no pictures in buttons, Menus or Tables.
- No tooltips, timers, drag and drop or notifications, and only texts on the clipboard. No way to read or set how far a ScrollView is scrolled, only to scroll to a node.
- No styling of controls: no fonts, colors or borders of your own. Controls look as the platform draws them; what you draw yourself goes on a canvas.
- The browser has only Rust, and shows no Menus, context menus or dialogs for files (Rust can ask for both): it runs without them, so give what matters a Button too.
- The browser view does not run on Windows or in the browser.
- TypeScript cannot yet show a page of Nativane in a program that exists already.
- C++ packages are not in the registries of vcpkg and Conan: the repository has [recipes for both](https://nativane.dev/docs/install-cpp/), and each release an archive.

**Next:**

- The texts of menu entries such as Copy and Quit in the language of the user, as GTK4 has them, on Windows and macOS.

This is an alpha: the API still changes, and a new version may break an application. It is tested with GTK 4.18 on a virtual display, with Chromium, on Windows Server 2025 and on macOS 15 and 26. GTK4 was also tried by hand on GNOME 48 and KWin 6.3 with Wayland ([how, and with what](scripts/desktops/README.md)).

Known from that trial, with GTK4:

- With the pointer on an entry of a menu, an arrow key to the next menu shows none until Escape or a click, and GTK uses a processor meanwhile. The application goes on. GTK does this without Nativane too.
- On GNOME, a Window that the user has resized can ignore another size that is asked for later; `resize` then says which size it has.
- Orca does not read the text of a Message by itself if it is shorter than three words, or so long that it scrolls.
- Of a Table, Orca says the column headers and the order of the sort as the focus comes into it, not again with each text, and not when the order changes.
- Orca says nothing when a status or a ProgressBar changes: there is no way yet to announce it.

Known from a trial with the screen reader NVDA 2026.3 on Windows Server 2025 ([how](scripts/windows/nvda/README.md)):

- NVDA does not say the place of an option or a tab.
- NVDA says nothing when a status changes: there is no way yet to announce it. It says the error at the field in which one types as it changes, which is the `accessible_description` of the field.

Known from a trial of IBus and Fcitx 5 with Pinyin, Anthy and Hangul, with GTK4 on X11 and on GNOME 48 and KWin 6.3 with Wayland ([how](scripts/desktops/README.md)). A GTK4 program without Nativane does the same in each of these:

- With Wayland, another text that the application or an agent writes into a field does not end what is composed there: the next commit puts it into the new text.
- With IBus on X11 at a scale of 2, the window with the candidates stands twice as far from the corner of the screen as the caret.
- With IBus and Hangul on GNOME, a syllable that is composed when the application moves the focus goes into the control that gets the focus.
- With IBus and Anthy on GNOME, Ctrl+K while composing types a `k`.
- A Hangul engine commits on Enter and Escape and passes the key on: Enter submits, and Escape closes a Dialog.

A session of Plasma, X11 desktops with a window manager, braille, screen readers other than Orca 48 on GNOME and NVDA on Windows, and typing with an input method into an embedded page have not been tried. Of the input methods of Windows only those for Chinese and Korean have been.

<!-- state: end -->

## Use it

| | |
|---|---|
| Rust | `cargo add nativane` |
| Python | `pip install nativane` |
| Go | `go get github.com/ventrion/nativane/bindings/go`, and the library from the archive of the [release](https://github.com/ventrion/nativane/releases) |
| TypeScript | `npm install nativane`, from version 0.3.0 on |
| C#, experimental | `dotnet add package Nativane --prerelease`, from version 0.3.0 on |
| C++ and C | the same archive, with `find_package(nativane)` |

The canvas for charts and drawings is a package of its own, [`nativane-canvas`](docs/canvas.md), and so is the [browser view](extensions/browser/README.md) for web pages, `nativane-browser`, experimental and on crates.io, PyPI, npm and NuGet from version 0.3.0 on.

[Setting up an application](https://nativane.dev/docs/) has the steps for each language and platform, and the guides, among them [how to put Nativane into an application that you have](docs/guides/embedding.md).

## Try the examples

In a checkout of this repository, with Rust 1.92 or later and the development files of GTK 4.14 or later (`libgtk-4-dev` on Debian):

```sh
NATIVANE_INSPECT=1 cargo run -p nativane --features inspect --example form
```

On Windows and macOS nothing has to be installed besides Rust.

While it runs, look at it and operate it from another terminal:

```sh
cargo run -p nativane-cli -- tree      # every node, with its frame and state
cargo run -p nativane-cli -- issues    # clipped text, controls without a name, duplicate ids, ...
cargo run -p nativane-cli -- --help
```

For a coding agent that speaks the Model Context Protocol, `nativane mcp` offers the same as tools. With the command on the `PATH` (`cargo install --locked nativane-cli`), add it to the agent's configuration:

```json
{ "mcpServers": { "nativane": { "command": "nativane", "args": ["mcp"] } } }
```

Without GTK4 on the machine, `scripts/run-example.sh gtk form` runs it in a container (rootless podman) on a virtual display, and `scripts/run-example.sh web form` as a page in a headless Chromium. Both print the command that reaches it.

## Read on

- [skills/nativane/](skills/nativane/SKILL.md): a skill for coding agents, with an API reference for [Rust](skills/nativane/reference/rust.md), [C++](skills/nativane/reference/cpp.md), [Python](skills/nativane/reference/python.md), [Go](skills/nativane/reference/go.md), [TypeScript](skills/nativane/reference/typescript.md) and [C#](skills/nativane/reference/csharp.md). People can read it as it is. With the command installed (`cargo install --locked nativane-cli`), `nativane skill install` puts it into the project of your application, where coding agents look for it ([ADR 0032](docs/adr/0032-the-command-installs-the-skill.md)). Claude Code can also take it from this repository as a plugin: `/plugin marketplace add ventrion/nativane`, then `/plugin install nativane@nativane`.
- [CONTEXT.md](CONTEXT.md): the terms
- [docs/architecture.md](docs/architecture.md): how it works, and what each part promises
- [docs/adr/](docs/adr/): why it is built like this
- [docs/acceptance-m1.md](docs/acceptance-m1.md), [docs/acceptance-m2.md](docs/acceptance-m2.md) and [docs/acceptance-m3.md](docs/acceptance-m3.md): what the first three milestones were measured by
- [AGENTS.md](AGENTS.md): how to work on it, and the checks

## Licence

[Apache License 2.0](LICENSE)
