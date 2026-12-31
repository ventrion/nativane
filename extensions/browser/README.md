# The browser view

`nativane-browser` shows a page of the web, or HTML of the application, with the engine of the platform: WebKitGTK with GTK4, WKWebView on macOS. It is an [extension](../../docs/architecture.md#11-extensions), so nothing of Nativane depends on it. Windows and the web come later.

```rust
let page = browser(ui).address("https://example.org").grow(1);
page.on_title(move |now| title.set(now)).on_error(move |why| problem.set(why));
ui.button().text("Back").on_click(move || _ = page.back());
```

[examples/browser.rs](examples/browser.rs) is a small browser. All functions are in [extension.toml](extension.toml).

## What it does

- **`address` and `html`:** the one that is given last is shown. An address begins with `http://` or `https://`. While HTML is shown, `address` is empty. An empty value takes nothing of the other away.
- **`on_address`** tells where the user has gone, once that page is there. A state that follows it keeps the two together. Without a handler, a signal that `address` follows brings the user back, as an edit is undone. If a page goes to another one by itself, before the user has clicked or typed in it, that is told, but not undone.
- **A page that cannot be loaded** is an `on_error` with a text for people. If the application has given its address, the view is empty then, so nobody takes the page before for it. If the user has followed a link, that page stays. `reload`, or the same address once more, tries again.
- **`back` and `forward`** leave out HTML, which is not in the history of the engine. With nothing to go to they do nothing.
- **`reload`** gives HTML once more. If the page itself or the user asks for that, nothing happens and the page stays.
- **Hidden, moved, or on a page of Tabs that is not shown,** it keeps its page.
- **Size:** 300 by 150 by nature, as an `<iframe>`, so give it `grow` or a size.

## Messages

A script in the HTML of the application has `nativane.send(text)`, which `on_message` gets, and `nativane.onmessage = (text) => {}`, which gets what `send` is given. What comes too early waits: for the page, and then for `onmessage`. Everything is a text; use JSON for more.

**Only that HTML has them.** As soon as another page is there, whatever has brought it, nobody gets a message and none is heard, also if the user goes back. `send` does nothing then, as the application may not know it yet; if it has given an address itself, `send` is an error. A frame in the HTML that shows a page of others has no messages either. A script or a frame that the HTML takes from others without an origin of its own (`<script src>`, `srcdoc`) is part of the HTML and has all that it has. So put no text of others into it unescaped.

## What a page may not do

| | |
|---|---|
| open a window | `on_new_window` gets the address, if it is one of the web |
| download | refused, with an `on_error` |
| camera, microphone, screen, place, notifications, reading the clipboard | refused without a question to the user |
| the whole screen, printing | nothing happens |
| other addresses: `file:`, `mailto:`, those of other programs | refused, also behind a redirect. For the page itself with an `on_error` |
| keep something | cookies and all else are gone at the end of the view, and no other view sees them |

The user may choose a file for a page. The sandbox of the engine is on; nothing here turns it off.

## Where the platforms differ

| | GTK4 | macOS |
|---|---|---|
| `alert`, `confirm`, `prompt` | shown in the view | nothing is shown; the answers are "no" and nothing |
| a page that asks for a `file:` address | the engine ignores it, and nobody hears of it | the same |
| the camera, the microphone and the screen | WebKit asks the library, which refuses | a script takes the functions out of every page first, as macOS may ask the user before WebKit asks the library |
| Tab in the page | goes to all fields, buttons and links | to buttons and links only with the setting "Keyboard navigation" |

## Tried

With WebKitGTK 2.54.5 and GTK 4.18, in the container of `scripts/check.sh browser`:

- **X11 and Wayland** (Weston without a screen). The tests that click run with X11 only.
- **The sandbox** of the web process, with its own view of the files: a test looks at it.
- **Input methods:** the one of GTK, with a character by its number. Not IBus or Fcitx.
- **Clipboard:** copying and pasting with the keys works; a script that reads it is refused.
- **Menus:** the context menu, without its entries for downloads; the list of a `<select>`.
- **Files:** `<input type=file>` opens the dialog of GTK.

With WKWebView, in the background on a Mac: all but what follows.

- **Not tried on macOS:** input methods, the clipboard, the menu of a page, and the dialog for `<input type=file>`. The test for the camera and the like has not passed there yet: its click did not arrive in the only run on GitHub, and it is left out on the Mac of a person.

**A key that the page leaves** comes back to the window a little later with GTK4. If the focus has gone elsewhere meanwhile, it does there what it does there: an Enter may so press the primary button.

## Checks

`scripts/check.sh core` tries the rules without an engine, `scripts/check.sh browser` with it, in an image with WebKitGTK that is 250 MB larger than that of `gtk`, or on a Mac. The tests get their pages from their own server on the loopback address. On a Mac that somebody works on, the test for the camera and the like is left out.
