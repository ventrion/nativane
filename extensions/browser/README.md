# The browser view

`nativane-browser` shows a page of the web, or HTML of the application, with the engine of the platform: WebKitGTK with GTK4, WKWebView on macOS. It is an [extension](../../docs/architecture.md#11-extensions), so nothing of Nativane depends on it. Windows and the web come later.

```rust
let page = browser(ui).address("https://example.org").grow(1);
page.on_title(move |now| title.set(now)).on_error(move |why| problem.set(why));
ui.button().text("Back").on_click(move || _ = page.back());
```

The address can be a signal, and need not be the one at which the page is in the end. Here the server leads to `https`:

```rust
let address = ui.state(String::from("http://example.org"));
browser(ui).address(address).grow(1);
```

With `.on_address(move |now| address.set(now))` the signal follows the user. Without it, a user who goes to another page comes back.

[examples/browser.rs](examples/browser.rs) is a small browser. All functions are in [extension.toml](extension.toml).

## What it does

- **`address` and `html`:** the one that is given last is shown. An address begins with `http://` or `https://`. While HTML is shown, `address` is empty. An empty value takes nothing of the other away.
- **What the application gives takes the page before away at once,** whatever that page is doing: `address`, `html`, `back`, `forward`, `reload`, and an address that an agent enters. Until the new page is there, nothing is shown. So the page before is never seen under the new address, and nothing of it is heard any more, also not what was waiting for a handler.
- **`on_address`** tells which page is there, once it is there: where the user or the page itself has gone, and where `back`, `forward` or an agent has led. It comes a moment after the page, as each event does. Where a page only wants to go is not told. A state that follows `on_address` keeps the two together.
- **The same address once more** loads it again, unless it is what is shown, or on its way as the application has given it. So a page that has gone elsewhere cannot keep the application from its own address.
- **Where the server leads** is what is shown for the address that was given, as `http://example.org` may lead to `https://www.example.org`: to give it once more does nothing. `on_address` tells the address of the page. An agent reads that too, until a signal that nobody changes gives its own address once more; then it reads this one. All of it is only for redirects of the server itself, and until something happens to that page: if it goes on, by a script or with `Refresh`, is loaded again, or gives itself another address with `history.pushState` or a place in it, it is another page.
- **A signal that nobody changes** brings the user back, as an edit is undone. If the page goes elsewhere by itself, that is undone too: after five times in ten seconds nothing is shown, with an `on_error`, until the application gives something else or the time is over. Take the address over in `on_address`, or give it as a plain value, which undoes nothing.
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

### How it is known which page is there

The page says it. What the engine calls the address of a view is at times the one to which it only wants, and a page can bring that about. So a script of the library runs in each page before all others, in a world that no script of a page reaches, and tells its `location`. It does so when a page has come, or has come back as the engine has kept it, and is asked again when the engine has another address without another page, as after `history.pushState`.

If the page and the engine name different hosts, or all of a page is there and has not said anything, it is taken away with an `on_error`. The first can happen if a page of a site comes at the moment in which the engine has begun with another site. The second is an XML file without a single element.

## Messages

A script in the HTML of the application has `nativane.send(text)`, which `on_message` gets, and `nativane.onmessage = (text) => {}`, which gets what `send` is given. What comes too early waits: for the page, and then for `onmessage`. Everything is a text without a NUL of at most 10,000,000 characters, as JavaScript counts them; use JSON for more. When the application gives something else, messages of the HTML that it has not heard yet are lost.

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

The user may choose a file for a page, or drop something into it, which a page gets that takes it. Else a dropped file is not shown. The sandbox of the engine is on; nothing here turns it off.

## Where the platforms differ

| | GTK4 | macOS |
|---|---|---|
| `alert`, `confirm`, `prompt` | shown in the view | nothing is shown; the answers are "no" and nothing |
| a page that asks for a `file:` address | the engine ignores it, and nobody hears of it | the same |
| the camera, the microphone and the screen | WebKit asks the library, which refuses | pages have no functions for them, as macOS would ask the user before WebKit asks the library |
| `navigator.permissions.query` for the place | "denied" | "prompt" on macOS 15, but nobody is asked and it is refused |
| a PDF | shown by a page of the engine | refused as a download, also in an `<iframe>`, as the view for it has a button that writes the file and opens Preview |
| Tab in the page | goes to all fields, buttons and links | to buttons and links only with the setting "Keyboard navigation" |

**What the headers of WebKit do not have.** On macOS the library uses four names that are not in them, all in the module `not_in_headers` of [appkit.rs](src/appkit.rs). Whoever gives an application to the App Store should know that Apple may object to such names.

| | for | if a later WebKit does not know it |
|---|---|---|
| `mediaDevicesEnabled`, `speechRecognitionEnabled` | takes the camera, the microphone, the screen and the recognition of speech away | they are asked for first. A script still takes the functions out of each page, but not out of an empty frame inside one. macOS could then ask the user before the library refuses |
| `_killWebContentProcessAndResetState` | kills the process of a page that is taken away | it is asked for first. The page is taken away all the same, but a busy script in it may go on unseen for a while |
| `_WKNavigationActionPolicyAllowWithoutTryingAppLink` | a link goes on, and macOS does not open it in an installed program | it is a number, which nobody can ask for. WebKit does nothing with one that it does not know: no page and no HTML would be shown any more, without an error, until the library is changed. The tests see it at once |

**What is left on macOS:** a PDF that a page embeds with `<embed>` or `<object>` is shown, as WebKit asks nobody about it. If the user presses "Open with Preview" there, WebKit writes the file and starts Preview. No setting in the headers refuses that alone, and a rule for content cannot go by the type of a file.

A menu that is open there, of the page or of a `<select>`, may stay until the user closes it, also when its page has been taken away. What is chosen in it then reaches nobody.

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
