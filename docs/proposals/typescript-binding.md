# A binding for TypeScript

Accepted by the owner on 2027-01-01: for a version after 0.2.0, with Node 24 and 26 first. Bun and Deno are left out at first, the browser is a decision of its own for later, and the owner takes the names on npm. This stays as the reason, with the trials before it. Written on 2027-01-01 against Node 24.24 and the branch `extensions`; the trials ran on Linux, macOS 15 and 26, and Windows Server 2025. Terms are those of [CONTEXT.md](../../CONTEXT.md).

## In short

**Recommendation: build it, for Node, as a binding like the others.**

- **The shape of section 10 of the [architecture](../architecture.md#10-bindings) fits.** The [few differences](#the-shape-in-typescript) come from the language. TypeScript refuses a wrong name or type, and a handler may be `async`.
- **`run` gives a promise**, `await run(id, build)`. If it blocked, as in Python and Go, nothing that a handler awaits would ever finish.
- **The C ABI needs one more function**, `nva_app_step`, so that Node can keep its own loop. It only adds to what is there. A trial of it runs with all four backends.
- **Node first.** Bun can only look for events every 16 ms. The browser is work of its own.

```ts
import { run } from "nativane";

await run("org.example.Counter", ui => {
  const count = ui.state(0);

  ui.window().title("Counter").child(
    ui.column().gap(12).children(
      ui.label().text(count.map(n => `Count: ${n}`)),
      ui.button().text("Add").onClick(() => count.update(n => n + 1)),
      ui.button().text("Load").onClick(async () => {
        const answer = await fetch("https://example.org/count");
        count.set(Number(await answer.text()));
      }),
    ),
  );
});
```

**Questions to the owner:**

1. **Build it now, for Node 24 and 26?** I recommend yes, as the next binding after 0.2.0. Node 22 ends in April 2027.
2. **Leave Bun and Deno out at first?** I recommend yes. Bun runs with the tick below; to call it supported would promise more than it does.
3. **The browser later, as a decision of its own?** I recommend yes. The same application could run there, but today only Rust reaches `nativane-web`.
4. **Will you take the name on npm?** `nativane` is free today. We need the package, and the organization `nativane` for the packages of each platform.

## The loop

JavaScript has one thread, and Node has a loop on it, as every platform has. Only one of them can wait.

| | What happened |
|---|---|
| `run` blocks, and the platform also drives the loop of Node | timers run, but **no promise goes on before `run` returns**, in CommonJS and in modules |
| Node has its loop, and looks for events every 16 ms | works everywhere; events are about 9 ms late, and the process never rests |
| **Node has its loop, and waits for the platform where it would wait anyway** | works, with the numbers below |

Slint came to the [same answer](https://slint.dev/blog/slint-and-the-nodejs-event-loop) for its binding, and Electron to a similar one.

A thread of the addon watches what Node waits for. When something is there, it wakes the platform with an empty task of `nva_app_post`, which works on every thread. The step returns, and Node goes on.

Median delay in ms, plain Node → with Nativane, on the same machine right after each other:

| | GTK4 | macOS 15 | macOS 26 | Windows |
|---|---|---|---|---|
| a timer | 0.2 → 0.1 | 1.1 → 1.5 | 1.2 → 1.6 | 1.1 → 1.2 |
| reading a file | 0.1 → 0.3 | 0.1 → 1.1 | 0.1 → 3.4 | 0.1 → 0.5 |
| a `fetch` that takes 20 ms | 1.5 → 1.6 | 3.3 → 3.6 | 2.8 → 4.4 | 3.8 → 5.3 |
| CPU in two idle seconds | 2.3 | 3.1 | 2.5 | 0.0 |

Two things had to be found for this, and the real addon needs both:

- **macOS puts timers off to save power.** With the usual ones a `fetch` of 20 ms came about 35 ms late. The thread needs one that is marked as critical (`NOTE_CRITICAL`).
- **Windows lets one thread at a time take from the port of libuv.** If the addon's thread is awake while Node looks, both get nothing, and the process turns in circles. So that thread sleeps until the next step.

### While the platform runs a loop of its own

macOS and Windows do so while a menu is open or the user drags the border of a window. The trial had such a loop run for 500 ms. Handlers run then, but the step does not return, so **timers and network of Node stand still until the user lets go**, for all of the 500 ms.

The addon can prevent it: a posted task runs in such a loop too, and can have Node do its waiting work from within. The longest pause was then at most 70 ms. But libuv, the loop of Node, [says](https://docs.libuv.org/en/v1.x/loop.html#c.uv_run) that `uv_run` must not be called from a callback, which this does. It worked in every trial.

**I recommend to do it**, only when a step has not returned for 8 ms, and with a test for it. Without it, a download stops while a menu is open.

## The function in the C ABI

```c
/* Does what nva_app_run does, in steps, for a program that has a loop of its own.
   Returns 1 if the application goes on, 0 if it has ended, or an error. */
int32_t nva_app_step(nva_app app, double timeout_ms);
```

`nva_app_run` keeps the loop until the end. `nva_app_start` is for a part of another program, so it leaves out what a program of its own needs: the `GtkApplication`, the place in the Dock and the menu bar, and the awareness of the scale on Windows. An addon that wrote these loops itself would have to copy ours for each platform, with the keys of Dialogs and shortcuts.

- **The first call** does what `nva_app_run` does before its loop, with the same errors.
- **Each call** waits for an event or a turn, at most for `timeout_ms`, handles what is there, and returns after a turn at the latest. So 10,000 waiting tasks do not keep Node from its work: without a screen, its timers were 3.4 ms late on average meanwhile.
- **Three answers, kept apart.** 1: call it again. 0: ended, everything is released. Negative: as `nva_app_run`, the application has ended with the first error of a turn, unless the call itself was refused. Errors of turns also go to the error handler at once.
- **Within a callback** of the application it is refused with `NVA_ERROR_STATE`.

| Backend | What it takes |
|---|---|
| headless | a wait with an end |
| GTK4 | registers and activates the `GtkApplication` itself. What GTK does when `run` ends has to be asked for, such as keeping the clipboard. Open: GLib warns at the end that the application "did not unregister from D-Bus" |
| Win32 | one round of the loop that is there |
| AppKit | `finishLaunching` once, then one event after the other. A turn does not end the wait for an event, so the step posts an empty event after each turn |

The trial needed 17 lines for headless, 42 for GTK4, 51 for Win32 and 97 for AppKit. Left for the real one: several applications in one process, since a step drives the loop of the whole thread; a panic in a turn; and "Quit" in the menu of macOS.

## The shape in TypeScript

What differs from section 10, each for a reason of the language:

- **An `async` handler is allowed.** If its promise fails, the error goes where those of handlers go, with the line: `Button.onClick: Error: no luck (counter.ts:14)`. What waits for a promise that is fulfilled goes on right after the handler.
- **A function that computes must not be `async`.** One given to `map` or `combine` that returns a promise is an error.
- **Calls after the end say nothing.** In the other languages they print an error. But here a user who closes the window while something loads would cause one each time, as the handler goes on after its `await`.
- **`post` is rarely needed.** A function cannot go to another thread in JavaScript. A worker sends a message, which arrives on the thread of the application by itself. `post` stays, for work in the next turn.
- **Values of an enum are texts,** `.align("stretch")`, as is usual in TypeScript: the compiler checks them, editors complete them, and nothing has to be imported.
- **Ctrl-C** ends Node at once, so the binding listens for it while `run` is under way and calls `quit`. Otherwise no handler of `closed` would save anything.
- **A signal that nobody uses any more** is released by a `FinalizationRegistry`, on the thread of the application. In the trial 20,000 were, without any code for it in the application.

| Tried with the real library | Result |
|---|---|
| seven mistakes: wrong type, property, event, child, payload, state | the compiler refuses each; a check takes 0.6 s |
| three errors in one interface | `run` fails with all three and their lines |
| reading a signal that is no input | the error of [ADR 0036](../adr/0036-what-a-signal-reads-is-its-input.md), with the line |
| on every platform: `quit`, the last window, `process.exit`, in a handler too, an exception and a promise that nobody catches | no crash; `closed` runs for the first two, and not where Node ends the process |
| the inspection: `tree` on macOS and Windows, `click` on a button with an `async` handler without a screen | as with any other application |

**Not tried:** a real mouse and keyboard, as the clicks came from the functions for tests; a real menu, in whose place the trial ran a loop of the platform; a Table or a List; widgets of the platform; and two applications at once.

## How it is made

**An addon in C over our library,** generated from the same list as the header, as Go has its [bridge](../adr/0015-go-binding.md). It uses Node-API, whose binary works with later versions of Node too. That promise does not cover libuv, which the addon needs for the loop, so each new version of Node has to be tested. `node:ffi` would need no addon, but is [experimental](https://nodejs.org/docs/latest-v26.x/api/ffi.html) and not in Node 24.

**The one weak place is Windows.** libuv has no function there for what it waits for. Electron and Slint read it from the structure of the loop, and so did the trial. If a later libuv moves that field, the binding has to notice, and fall back to the tick of 16 ms.

**On npm,** `nativane` has the TypeScript part and asks for one package for each platform with the addon and the library, such as `@nativane/darwin-arm64`. Nothing is compiled at installation. As with the wheels, GTK itself comes from the system.

**Extensions** such as the canvas need a generator for TypeScript too, with the key `heard` that the ticket 7gq4tk brings. Each has an addon of its own.

**What an application still lacks** is a single file to give to others. With Node, as with Python, that is the business of the application; on Windows, a program started with `node` has a console window.

## Bun, Deno and the browser

**Bun** runs the same addon, but has none of the functions of libuv by which one could wait: it [ends the process](https://bun.sh/docs/runtime/node-api) if they are called. With a look every 16 ms the trial worked without a screen on Linux. What it would lose, measured in Node with the same tick: an event comes about 9 ms late, a posted function 16 ms, and the process never rests. On Linux alone a thread can wait for GTK instead, which worked in Bun too. **Deno** was not tried; Slint has the same tick there.

**The browser** was not tried. An application would not change, as `run` gives a promise there too. But it needs a second way in: a WebAssembly module with the functions of the C ABI over `nativane-web`, a second generator, and the suite for bindings in a browser. This would also serve other languages that compile to WebAssembly, so it deserves a proposal of its own.

## If the answer is yes

1. `nva_app_step` in the architecture, the ABI and the four backends, with tests in C.
2. The generator `nativane_bindgen::typescript`: the addon and the typed handles.
3. By hand: `run`, signals, records, errors, the watcher and its fallback.
4. The examples `counter`, `form` and `tasks`, and the suite for bindings on all platforms.
5. The pages for the skill and the website, and the packages on npm.
6. Widgets of the platform, `start`, and extensions.

Go is the measure for the size: about 3,300 lines by hand, 5,300 of tests and examples, and 700 of generators.
