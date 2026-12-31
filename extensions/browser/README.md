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
- **What the application gives takes the page before away at once,** whatever that page is doing: `address`, `html`, `back`, `forward`, `reload`, and an address that an agent enters. Until the new page is there, nothing is shown. So a page is never seen under the address of another, and `address` is what is shown, what is on its way, or an address with an `on_error`.
- **`on_address`** tells where the user has gone, once that page is there, and where `back`, `forward` or an agent leads, at once. A state that follows it keeps the two together. Without a handler, a signal that `address` follows brings the user back, as an edit is undone. If a page goes to another one by itself, before the user has clicked or typed in it, that is told, but not undone; the same address given a second later loads it again.
- **A page that cannot be loaded** is an `on_error` with a text for people. If the application has given its address, nothing is shown then. If the user has followed a link, that page stays. `reload`, or the same address once more, tries again.
- **`back` and `forward`** load the page again from its address, and leave out HTML. With nothing to go to they do nothing. 100 addresses are kept in each direction.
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

Links that the user follows, and where a page goes by itself, stay in the same view as in any browser. There a page can hold the user up, but `address` says that it is still this page.

## Messages

A script in the HTML of the application has `nativane.send(text)`, which `on_message` gets, and `nativane.onmessage = (text) => {}`, which gets what `send` is given. What comes too early waits: for the page, and then for `onmessage`. Everything is a text of at most 10,000,000 characters, as JavaScript counts them; use JSON for more.

**Only that HTML has them.** As soon as another page is there, whatever has brought it, nobody gets a message and none is heard, also if the user goes back. `send` does nothing then, as the application may not know it yet; if it has given an address itself, `send` is an error. A frame in the HTML that shows a page of others has no messages either. A script or a frame that the HTML takes from others without an origin of its own (`<script src>`, `srcdoc`) is part of the HTML and has all that it has. So put no text of others into it unescaped.

## What a page may not do

| | |
|---|---|
| open a window | `on_new_window` gets the address, if it is one of the web |
| download | refused, with an `on_error` |
| camera, microphone, screen, place, notifications | refused without a question to the user |
| read the clipboard | with GTK4 refused; on macOS WebKit shows a small menu "Paste", and the page gets the text only if the user chooses that |
| the whole screen, printing | nothing happens |
| other addresses: `file:`, `mailto:`, those of other programs | refused, also behind a redirect. For the page itself with an `on_error` |
| keep something | cookies and all else are gone at the end of the view, and no other view sees them |

**What a page can cause without end** is limited. Ten errors and ten new windows are told, and no more until the user clicks, types or drops something, or the application gives something. Of addresses and titles the newest is told, at most ten times in a second. A title has at most 1,000 characters.

The user may choose a file for a page, or drop one into it, which gives it to a page that takes files. If the page takes nothing, a dropped file is not shown. The sandbox of the engine is on; nothing here turns it off.

## Where the platforms differ

| | GTK4 | macOS |
|---|---|---|
| `alert`, `confirm`, `prompt` | shown in the view | nothing is shown; the answers are "no" and nothing |
| a page that asks for a `file:` address | the engine ignores it, and nobody hears of it | the same |
| the camera, the microphone and the screen | WebKit asks the library, which refuses | pages have no functions for them, as macOS would ask the user before WebKit asks the library |
| `navigator.permissions.query` for the place | "denied" | "prompt" on macOS 15, but nobody is asked and it is refused |
| a PDF | shown by a page of the engine | refused as a download, also in an `<iframe>`, as the view for it has a button that writes the file and opens Preview |
| Tab in the page | goes to all fields, buttons and links | to buttons and links only with the setting "Keyboard navigation" |

**What the headers of WebKit do not have.** On macOS the library takes the camera, the microphone, the screen and the recognition of speech away with `mediaDevicesEnabled` and `speechRecognitionEnabled`, which it sets by name if they are there. It lets a link go on with `_WKNavigationActionPolicyAllowWithoutTryingAppLink`, or macOS could open an `https` link in an installed program. It kills the process of a page that is taken away with `_killWebContentProcessAndResetState`. Whoever gives an application to the App Store should know that Apple may object to such names.

If a later WebKit drops the last, a page is taken away all the same, but a busy script in it may go on unseen for a while. If it drops the settings, a script still takes the functions out of each page, but not out of an empty frame inside one. macOS could then ask the user before the library refuses.

**What is left on macOS:** a PDF that a page embeds with `<embed>` or `<object>` is shown, as WebKit asks nobody about it. If the user presses "Open with Preview" there, WebKit writes the file and starts Preview.

## Tried

With WebKitGTK 2.54.5 and GTK 4.18, in the container of `scripts/check.sh browser`:

- **X11 and Wayland** (Weston without a screen). The tests that click run with X11 only.
- **The sandbox** of the web process, with its own view of the files: a test looks at it.
- **Input methods:** the one of GTK, with a character by its number. Not IBus or Fcitx.
- **Clipboard:** copying and pasting with the keys works; a script that reads it is refused.
- **Menus:** the context menu, without its entries for downloads; the list of a `<select>`.
- **Files:** `<input type=file>` opens the dialog of GTK.

With WKWebView, in the background on a Mac: all but what follows.

- **Not tried on macOS:** input methods, the clipboard, the menu of a page, and a link that an installed program claims.

**A key that the page leaves** comes back to the window a little later with GTK4. If the focus has gone elsewhere meanwhile, it does there what it does there: an Enter may so press the primary button.

## Checks

`scripts/check.sh core` tries the rules without an engine, `scripts/check.sh browser` with it, in an image with WebKitGTK that is 250 MB larger than that of `gtk`, or on a Mac. The tests get their pages from their own server on the loopback address. On a Mac that somebody works on, the tests for the camera and the like and for the dialog are left out.
