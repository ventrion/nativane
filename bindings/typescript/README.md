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

```sh
npm install nativane
node counter.ts
```

## What it needs

- Node 24 or later, which runs TypeScript as it is. No other package.
- On Linux, GTK 4.14 or later from the system. On Windows and macOS nothing else.
- It cannot yet show a widget of the platform in a `NativeHost`, a page in a program that exists already, or an extension such as the canvas.

npm brings the library along, in a package for the platform. There is one for Linux with glibc 2.39 or later, as in Ubuntu 24.04, on x86-64 and ARM, one for macOS 11 or later and one for Windows 10 or later on x86-64. Nothing is compiled when you install it.

From a checkout, [scripts/typescript-addon.sh](../../scripts/typescript-addon.sh) compiles the addon through which Node reaches the library, and `NATIVANE_ADDON` names its file.

## Examples

[counter.ts](examples/counter.ts), [form.ts](examples/form.ts) and [tasks.ts](examples/tasks.ts).
