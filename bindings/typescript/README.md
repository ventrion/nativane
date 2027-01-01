# Nativane for TypeScript

[Nativane](https://nativane.dev/) builds native user interfaces from code: one API drives the controls of the platform itself, which is GTK 4 on Linux, Win32 on Windows and AppKit on macOS.

**This is an alpha.** The API still changes, and a new version may break an application: name the exact version that you use.

```ts
// A counter.

import { run } from "nativane";

await run("dev.nativane.Counter", (ui) => {
  const count = ui.state(0);

  ui.window().id("main").title("Counter").width(280).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(ui.label().id("count").text(count.map((n) => `Count: ${n}`)))
      .child(
        ui.row()
          .gap(8)
          .justify("end")
          .child(ui.button().id("reset").text("Reset").onClick(() => count.set(0)))
          .child(
            ui.button()
              .id("increment")
              .text("Increment")
              .onClick(() => count.update((n) => n + 1)),
          ),
      ),
  );
});
```

`run` starts an application and gives a promise of its end, `ui` makes its nodes and states, and the methods of a node build and change it. Everything is typed. Node goes on while the application runs, so a handler may be `async`.

## What it needs

- Node 24 or later, which runs TypeScript as it is. No other package.
- On Linux, GTK 4.14 or later from the system. On Windows and macOS nothing else.
- There is no function for a widget of the platform in a `NativeHost` yet.

The package is not published yet. It loads the library through an addon in C, which [scripts/binding-tests.sh](../../scripts/binding-tests.sh) builds; `NATIVANE_ADDON` names the file of the addon.

## Examples

[counter.ts](examples/counter.ts), [form.ts](examples/form.ts) and [tasks.ts](examples/tasks.ts).
