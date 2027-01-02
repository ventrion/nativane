# nativane-browser

A page of the web, or HTML of the application, shown by the engine of the platform, in an application with [Nativane](https://nativane.dev): WebKitGTK on Linux, WKWebView on macOS.

**Experimental:** its functions may change. The library shows a page only once your application knows its address, and we test that hard. Do not rest a decision that matters on it alone, such as whether somebody may enter a password: a page of others is a page of others.

```sh
pip install nativane-browser
```

On Linux the system needs GTK 4.14 and WebKitGTK 6.0, version 2.44 or later, as Ubuntu 24.04 has it:

| System | To run an application |
|---|---|
| Debian, Ubuntu | `sudo apt install libgtk-4-1 libwebkitgtk-6.0-4` |
| Fedora | `sudo dnf install gtk4 webkitgtk6.0` |

**On Ubuntu 24.04** the application also needs an AppArmor profile, without which no page is shown and the view has an `on_error`: [what it needs](https://nativane.dev/docs/browser/#what-it-needs).

There is no package for Windows yet.

A small browser with an address, back and forward, and HTML of the application that sends what is typed in it:

```python
"""A small browser: an address, a page, and what the user does there. "Notes" shows HTML
of the application instead, which sends what is typed in it."""

import sys

from nativane import App, Button, Ui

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


if __name__ == "__main__":
    App("dev.nativane.Browser").run(build)
```

[The browser view](https://nativane.dev/docs/browser/) says what a page may do and where the platforms differ.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
