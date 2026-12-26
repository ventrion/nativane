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

The example that they repaired had been started once before they saw it, and `run-example.sh` waited for the first picture of GTK4. Without that wait `issues` would have reported a dozen defects that do not exist (ticket swg6qq). One run per platform shows that it can be done, not how often it succeeds.

What they stumbled over:

| Stumble | What came of it |
|---|---|
| `nativane screenshot shot.png` takes the path for the target and says that no node has this id | The message names `-o`: swg6qq |
| "The text needs 64 x 35 but the Label is 280 x 20": 64 is the longest word, not what is missing | The message names the height at the width that the Label has: swg6qq |
| `nativane screenshot` on the web is refused with "This control or backend cannot do that; `nativane tree` shows the kind of each node", which does not help when it is the backend | The message says so and names what works: swg6qq |
| The Window asks for a width of 320 and the page gives it 1280: the agent could not tell whether this is a defect | The answer tells it: swg6qq |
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

- **Startup:** median of 10 runs (minimum–maximum), after one run that is not counted. For the counter, from the start of the process to the first answer of `tree` in which the content of the window has a size, asked through the socket every 0.5 ms (before its first picture GTK shows every node as 0 x 0). The baseline has no inspection: its time ends when it has printed a line after painting its first frame (`GdkFrameClock::after-paint`). The two ends are not the same event, so a difference of a few milliseconds says nothing.
- **Memory:** `Pss` and `Private_Clean + Private_Dirty` of `/proc/<pid>/smaps_rollup`, 2 s after that, median of the same runs. The counter has three controls in its window, the baseline none.

### Web

| Build | wasm (bytes) | wasm, gzip -9 | JavaScript (bytes) | JavaScript, gzip -9 | Startup (ms) | JavaScript heap (MiB) | wasm memory (MiB) |
|---|---|---|---|---|---|---|---|
| release | 526,757 | 160,061 | 34,550 | 6,732 | | | |
| release, with inspection | 831,828 | 254,863 | 38,965 | 7,233 | 76 (74–78) | 1.28 | 1.19 |
| small | 263,180 | 110,314 | 34,096 | 6,654 | | | |
| small, with inspection | 404,242 | 166,401 | 37,247 | 7,078 | 73 (69–75) | 1.29 | 1.13 |

- The files are those of `wasm-bindgen --target web`. `wasm-opt` was not run, and the JavaScript is not minified.
- **Startup:** median of 10 runs, each in a new browser context with an empty cache, after one run that is not counted. From the start of the navigation (`performance.now()`) to the first answer of `tree` in which the content of the window has a size. The files come from a server on the same machine, so no network is in it.
- **Memory:** the used JavaScript heap after a garbage collection (`Runtime.getHeapUsage`) and the size of the application's `WebAssembly.Memory`. What the browser itself takes for the page is not in either.
