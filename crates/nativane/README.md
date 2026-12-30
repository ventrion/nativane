# nativane

Native applications, written as code. One API drives each platform's own controls: GTK4 on Linux, those of Win32 on Windows, those of AppKit on macOS, and HTML elements in the browser.

**This is an alpha.** The API still changes, and a new version may break an application: name the exact version that you use.

```rust,no_run
//! A counter.

use nativane::{Align, App, Justify, RunError};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Counter").run(|ui| {
        let count = ui.state(0);

        ui.window().id("main").title("Counter").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.label()
                        .id("count")
                        .text(count.map(|n| format!("Count: {n}"))),
                )
                .child(
                    ui.row()
                        .gap(8)
                        .justify(Justify::End)
                        .child(
                            ui.button()
                                .id("reset")
                                .text("Reset")
                                .on_click(move || count.set(0)),
                        )
                        .child(
                            ui.button()
                                .id("increment")
                                .text("Increment")
                                .on_click(move || count.update(|n| *n += 1)),
                        ),
                ),
        );
    })
}
```

On Linux it needs the development files of GTK 4.14 or later (`libgtk-4-dev` on Debian). On Windows and macOS nothing has to be installed besides Rust.

With the feature `inspect`, a coding agent or a test can look at the running application and operate it, with the command of [`nativane-cli`](https://crates.io/crates/nativane-cli).

[nativane.dev](https://nativane.dev) has the guides, every control with pictures, and what is not there yet.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
