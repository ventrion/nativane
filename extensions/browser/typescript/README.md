# @nativane/browser

A page of the web, or HTML of the application, shown by the engine of the platform, in an application with [Nativane](https://nativane.dev): WebKitGTK on Linux, WKWebView on macOS.

**Experimental:** its functions may change. The library shows a page only once your application knows its address, and we test that hard. Do not rest a decision that matters on it alone, such as whether somebody may enter a password: a page of others is a page of others.

```sh
npm install nativane @nativane/browser
```

On Linux the system needs GTK 4.14 and WebKitGTK 6.0, version 2.44 or later, as Ubuntu 24.04 has it:

| System | To run an application |
|---|---|
| Debian, Ubuntu | `sudo apt install libgtk-4-1 libwebkitgtk-6.0-4` |
| Fedora | `sudo dnf install gtk4 webkitgtk6.0` |

**On Ubuntu 24.04** the application also needs an AppArmor profile, without which no page is shown and the view has an `onError`: [what it needs](https://nativane.dev/docs/browser/#what-it-needs).

There is no package for Windows yet.

A small browser with an address, back and forward, and HTML of the application that sends what is typed in it:

```ts
// A small browser: an address, a page, and what the user does there. "Notes" shows HTML of the
// application instead, which sends what is typed in it.

import { run } from "nativane";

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

[The browser view](https://nativane.dev/docs/browser/) says what a page may do and where the platforms differ.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).

It needs Node 24 or later. The library is called with [koffi](https://koffi.dev), which comes along with its own compiled parts: nothing is compiled when you install it, and the script of the package does not have to run.
