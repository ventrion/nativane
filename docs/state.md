# The state of Nativane

What works, what is not there, what was not tried and what comes next. The README and the skill for coding agents take these words from here: after a change, run `cargo xtask gen`.

## Works

- Applications in Rust, on Linux with GTK4, on Windows with the controls of Win32, on macOS with those of AppKit, and as WebAssembly in the browser, where the controls are HTML elements.
- The same in C++20, Python 3.11 and Go 1.24 or later, on Linux with GTK4, on Windows and on macOS: [bindings/cpp](../bindings/cpp/README.md), [bindings/python](../bindings/python/README.md), [bindings/go](../bindings/go/README.md). They stand on a C ABI, which other languages and programs in C can use too.
- Windows, dialogs, questions to the user and the platform's dialogs for files; columns, rows, grids, scroll views and tabs; labels, buttons, one-line and multi-line text fields, check boxes, switches, radio buttons, selects, sliders and progress bars; images from PNG and JPEG files; tables and lists of 100,000 records; menus, context menus and shortcuts; copying and pasting texts. A NativeHost takes a widget of the platform, such as a browser view. [examples/contacts.rs](../crates/nativane/examples/contacts.rs) is an address book that uses most of them.
- One command, `nativane skill install`, puts the skill for coding agents into the project of an application, and `nativane skill` says when that one is older than the command.

## Not there

- No tree view, password field, spin box, chooser of dates or colors, or field that both takes text and offers options, and no pictures in buttons, Menus or Tables.
- No tooltips, timers, drag and drop or notifications, and only texts on the clipboard. No way to read or set how far a ScrollView is scrolled, only to scroll to a node. No way to ask whether the platform has menus or dialogs for files.
- No drawing, and no styling: no fonts, colors or borders. Controls look as the platform draws them.
- The browser has only Rust, and shows no Menus, also no context menus: the same program runs without them there, so give what matters a Button too.
- Nothing is published in a registry: depend on a checkout or the repository, `https://github.com/ventrion/nativane`.

## Not tried

This is an early version: the API still changes. It is tested with GTK 4.18 on a virtual display, with Chromium, on Windows Server 2025 and on macOS 15 and 26. Real window managers, Wayland and screen readers have not been tried, and of input methods only those of Windows for Chinese and Korean and those of macOS for Chinese, Japanese and Korean.

## Next

- A browser view.
- A guide for controls and drawing of your own.
- A small canvas.
- Nativane inside other applications.
