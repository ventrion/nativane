# Acceptance of the first milestone

## The task for the agents

The example `signup` is [form.rs](../crates/nativane/examples/form.rs) with two defects on purpose, which `nativane issues` reports with GTK4 and on the web:

- `text_clipped`: the Label `intro` has a fixed height of one line and a text that needs two. The repair is to remove the height.
- `duplicate_id`: the second Checkbox was copied from the first one with its id, `terms`. The repair is an id of its own.

The source of the example does not mention them. Tests keep both detectable (`crates/nativane/tests/examples.rs`, `crates/nativane-web/tests/browser/examples.spec.js`), so a repair is not to be committed.

An agent gets the help of the command (`nativane --help`), the source of `signup` and the two commands below, and nothing else: not this document, and not the repository, where `form.rs` is next to it.

```sh
scripts/run-example.sh gtk signup    # or: web signup
scripts/run-example.sh stop
```

The start builds, prints the `nativane` command with the process id of the application, and returns. Starting again after a change shows the change.

## The agents' runs

Taken on 2026-12-26, one run per platform, each by a new session of a small language model. It was told that a tester had found something wrong with the window, but not what or how much, and it was forbidden to read anything but the help of the command and `signup.rs`. Both agents found and repaired both defects, verified the repair with the running application, and signed up with it.

| | GTK4 | Web |
|---|---|---|
| Both defects named, after the first start | 2 s | 2 s |
| From the first command to the last | 71 s | 44 s |
| Steps of the agent (tool calls) | 20 | 10 |
| Calls of `nativane` | 56 | 39 |
| Starts of the application | 3 | 2 |
| Everything they typed, and the answers | [gtk.log](acceptance-m1/gtk.log) | [web.log](acceptance-m1/web.log) |

`nativane issues` named both defects at the first try, and the texts were enough for the repair. The agent on GTK4 also took "Welcome, Ada!" for a defect because it stays when the name is cleared after the sign-up, and cleared it. That was not planned, and one may see it either way. It found this by operating the form, not through `issues`.

The example that they repaired had been started once before they saw it, and `run-example.sh` waited for the first picture of GTK4. At that time an answer from before that picture had a dozen defects that do not exist; since swg6qq an answer waits for the picture itself. One run per platform shows that it can be done, not how often it succeeds.

What they stumbled over:

| Stumble | What came of it |
|---|---|
| `nativane screenshot shot.png` takes the path for the target and says that no node has this id | Done in swg6qq: the message names `--output`, and the help has examples |
| "The text needs 64 x 35 but the Label is 280 x 20": 64 is the longest word, not what is missing | Done in swg6qq: the message names the height at the width that the Label has |
| `nativane screenshot` on the web is refused with "This control or backend cannot do that; `nativane tree` shows the kind of each node", which does not help when it is the backend | Done in swg6qq: the message says so and names what works |
| The Window asks for a width of 320 and the page gives it 1280: the agent could not tell whether this is a defect | Done in swg6qq: `tree` and `node` mark the Window as `sized-by-platform` |
| `terms` fitted two nodes | Nothing: the refusal lists the paths, and both went on with one |
| `nativane submit` without a target, because `submit` is also the id of the Button | Nothing: the error shows the usage, and the next call was right |

## Measurements

Taken on 2026-12-26 of the example `counter` on an Ampere Neoverse-N1 (aarch64, 4 cores) with Linux 6.12. GTK 4.18 (Debian trixie) with rustc 1.98, in the container of `scripts/check.sh`; the web build with the host's rustc 1.98 and the headless Chromium of Playwright 1.64.1. The 1-minute load was 2.2 or less before each GTK series and 0.9 or less before each web series.

**The virtual display renders in software** (X11 on Xvfb, `GSK_RENDERER=cairo`), and so does headless Chromium. Times and memory on a desktop with a graphics card will differ; compare the rows with each other, not with other machines.

To repeat them, with the baseline project outside the repository:

```sh
scripts/measure/run.sh gtk /path/to/baseline
scripts/measure/run.sh web
```

`release` is cargo's release profile as the workspace has it (`opt-level` 3, not stripped of symbols, no LTO). `small` is `strip = "symbols"`, `lto = "fat"` and `opt-level = "z"`. Builds `with inspection` have the feature `inspect` and were started with `NATIVANE_INSPECT=1`; times and memory need it.

### GTK4

The baseline is a GTK4 application in Rust with the same GTK crates that opens an empty window of 320 x 200. It is not in the repository.

| Build | Binary (bytes) | Startup (ms) | PSS (MiB) | Private (MiB) |
|---|---|---|---|---|
| counter, release | 1,291,632 | | | |
| counter, release, with inspection | 1,885,480 | 118 (115–119) | 68.5 | 51.1 |
| baseline, release | 582,384 | 112 (109–115) | 64.7 | 47.5 |
| counter, small | 660,192 | | | |
| counter, small, with inspection | 856,808 | 119 (116–122) | 68.0 | 50.6 |
| baseline, small | 332,384 | 109 (108–115) | 64.5 | 47.3 |

The binaries link GTK4 dynamically, so the sizes are of Nativane, the Rust code of the GTK crates and the application alone.

- **Startup:** median of 10 runs (minimum–maximum), after one run that is not counted. For the counter, from the start of the process to the first answer of `tree` in which the content of the window has a size, asked through the socket every 0.5 ms. The numbers are from before swg6qq, when an answer did not wait for the first picture; now the first answer has the size, and the script asks once. The baseline has no inspection: its time ends when it has printed a line after painting its first frame (`GdkFrameClock::after-paint`). The two ends are not the same event, so a difference of a few milliseconds says nothing.
- **Memory:** `Pss` and `Private_Clean + Private_Dirty` of `/proc/<pid>/smaps_rollup`, 2 s after that, median of the same runs. The counter has three controls in its window, the baseline none.

### Web

| Build | wasm (bytes) | wasm, gzip -9 | JavaScript (bytes) | JavaScript, gzip -9 | Startup (ms) | JavaScript heap (MiB) | wasm memory (MiB) |
|---|---|---|---|---|---|---|---|
| release | 526,757 | 160,061 | 34,550 | 6,732 | | | |
| release, with inspection | 831,828 | 254,863 | 38,965 | 7,233 | 76 (74–78) | 1.28 | 1.19 |
| small | 263,180 | 110,314 | 34,096 | 6,654 | | | |
| small, with inspection | 404,242 | 166,401 | 37,247 | 7,078 | 73 (69–75) | 1.29 | 1.13 |

- The files are those of `wasm-bindgen --target web`. `wasm-opt` was not run, and the JavaScript is not minified.
- **Startup:** median of 10 runs, each in a new browser context with an empty cache, after one run that is not counted. From the start of the navigation (`performance.now()`) to the first answer of `tree` in which the content of the window has a size, which on the web is the first one. The numbers are from before swg6qq; the script now asks once. The files come from a server on the same machine, so no network is in it.
- **Memory:** the used JavaScript heap after a garbage collection (`Runtime.getHeapUsage`) and the size of the application's `WebAssembly.Memory`. What the browser itself takes for the page is not in either.

## A browser view in a NativeHost

Tried on 2026-12-26: a window with a TextInput, a NativeHost with `grow` and a Button. The host held a page of the application's own, with a heading, a text field, a button that changes the page and a long body that scrolls.

- **GTK4:** a `WebView` of WebKitGTK 2.54.5 (crate `webkit6` 0.6.1, gtk4-rs 0.11.5) with GTK 4.18 on Debian trixie, aarch64, X11 on Xvfb with software rendering (`GSK_RENDERER=cairo`), input through XTEST. The image of `scripts/check.sh` with `libwebkitgtk-6.0-dev` on top; the trial is not in the repository. WebKit's sandbox (bubblewrap) does not work in a rootless container: WebKit says so and goes on without it. The container had no network. No variable of WebKit and no larger `/dev/shm` was needed.
- **Web:** an `<iframe>` with `srcdoc`, once of the origin of the page and once sandboxed (`sandbox="allow-scripts"`), so that the page cannot look into it. The headless Chromium 156 of Playwright 1.64.1. The specs are [iframe.spec.js](../crates/nativane-web/tests/browser/iframe.spec.js).

| Point | GTK4, `WebView` | Web, `<iframe>` |
|---|---|---|
| 1. The page shows at the frame | Yes, and follows it. | Yes, both kinds, and follows it. |
| 2. Pointer and keyboard | Click, typing, editing keys, the button and the wheel work. No handler of Nativane runs. | Click, typing, the button and the wheel work, and no handler of Nativane runs. The page around the `<iframe>` gets no pointer, key or wheel event from inside it. |
| 3. Focus, Tab and Shift+Tab | **Only with the line below:** without it the focus goes into the view and never comes out. With it: TextInput, the view, field, button, Button, and back. The host is `focused` while inside. | TextInput, field, button, Button, and back. The host is `focused` while inside. |
| 4. Resize, a sibling that grows, hidden, disabled, moved | The page keeps its document, text and scroll position, also when the host moves to a Row or to a second window. Hidden or disabled, it loses the focus and gets no input. | The same when the host moves within the window. Hidden, disabled or out of the tree, it kept the focus and what was typed: repaired in the web backend. |
| 5. The end | Detach and attach again keeps the page. Destroying the node releases the view and ends its web process. After the application had ended, by closing or destroying its window, also with a view that it still held, no process of WebKit was left. No warning or critical message of GTK. | Detach and attach again loads the document anew. Destroying the node releases the `<iframe>`; closing the window takes it off the page. |
| 6. Inspection | `content` is `WebKitWebView`, `focused` is true with the focus inside, `issues` reports nothing. `nativane screenshot` shows the page. | `content` is `iframe`, `focused` likewise, `issues` reports nothing. |

### Limits

- **GTK4, Tab is trapped.** The `WebView` has a hidden `GtkTextView` as a child, with which WebKit looks up the editing keys. Tab or Shift+Tab past the end of the page moves the focus into it, and every further one stays there. Plain GTK4 with the view in a `GtkBox` does the same, so it is not Nativane's doing. The application takes the focus away from that child (below).
- **GTK4, the view is a stop of its own:** the first Tab goes to the document, the next one to the first control. After the user has been in the page, Tab into the view can return to the control that was last in use.
- **GTK4, size:** a `WebView` asks for 0 x 0. Without `grow`, or a width and a height, the host is empty.
- **GTK4, looks:** a disabled `WebView` looks like an enabled one.
- **Web, size:** an `<iframe>` asks for 300 x 150 and its border. `grow` and `align` `stretch` give it more.
- **Web, focus:** an `<iframe>` takes the focus itself, also with nothing in it to focus.
- **Web, detached is loaded again:** a browser loads the document of an `<iframe>` whenever it comes into the page. Moving, hiding and disabling the node do not do that.
- **Both:** when this was tried, a NativeHost could not be given the focus through Nativane. Now `focus` in the application and through inspection does it (section 6 of the [architecture](architecture.md)); with a `WebView` this has not been tried again.

### What an application needs

GTK4, with `page` as HTML:

```rust
let web = webkit6::WebView::new();
web.load_html(page, None);
// Or Tab out of the page ends in this helper of the view, and stays there.
let mut child = web.first_child();
while let Some(widget) = child {
    if widget.is::<gtk4::TextView>() {
        widget.set_can_focus(false);
    }
    child = widget.next_sibling();
}
app.set(host, PropertyId::Grow, 1.0)?;
nativane_gtk::attach(app, host, &web)?;
```

This depends on how WebKitGTK is built inside, so try Tab again with another version.

Web:

```rust
let iframe = document.create_element("iframe")?;
iframe.set_attribute("srcdoc", page)?;
// For a page that shall not reach the application.
iframe.set_attribute("sandbox", "allow-scripts")?;
app.set(host, PropertyId::Grow, 1.0)?;
nativane_web::attach(app, host, &iframe)?;
```

### Not tried

A screen reader, an input method in the view, the clipboard, context menus, drop-down lists and file dialogs of the page, drag and drop, touch, Wayland, rendering with a graphics card, other browsers, moving a host to a second window on the web, and pages from the network.
