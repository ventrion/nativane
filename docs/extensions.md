<!-- Generated from the API of Nativane. Do not edit. -->
# Write an extension

An extension is a library that makes a widget of the platform, and that applications in Rust, C++, Python, Go, TypeScript and C# use like a kind of node of Nativane. Write one for a widget that several applications need. For one application, a [control of its own](guides/own-control.md) in a NativeHost is less work.

This page goes from an empty directory to a control in Rust, C++, Python, Go, TypeScript and C#. The control is a number with two buttons, and its files are those of [extensions/sample](../extensions/sample). The checks run these commands with these files on Linux. What holds for every extension is in [section 11 of the architecture document](architecture.md#11-extensions).

**Before you begin:** you need what the [skill](../skills/nativane/SKILL.md) says for each language that you want to try, and the command `nativane`. A checkout of Nativane is in `../nativane`. The page shows the files of the sample; yours have other names, which you give once, in step 1.

## 1. Begin with the sample

Make an empty directory next to `../nativane`, and in it run this with three names of your own: that of the package, such as `acme-gauge`, that of the kind, such as `Gauge`, and that of the module for Go. The package for C# gets its name from the first, here `AcmeGauge`. Names that begin with `nativane` are for this project. On npm the package gets the first name too; to have it in a scope, such as `@acme/gauge`, change it in `extension.toml`, in `typescript/package.json` and in the program.

```sh
../nativane/scripts/extension-new.sh acme-gauge Gauge github.com/acme/widgets/go
```

It copies all that is written by hand, and writes your names where the sample has `nativane-sample`, `nativane_sample`, `NATIVANE_SAMPLE`, `Stepper`, `stepper`, `Nativane.Sample` and its module for Go. No command below has a name in it. Without the SDK of .NET 10 it leaves out C#, and says so.

Everything that an application sees is in one file, `extension.toml`. Make it describe your widget:

```toml
# The sample of docs/extensions.md. `cargo xtask gen` makes the files from it.
[extension]
name = "nativane-sample"
doc = "A number with two buttons."
version = { major = 0, minor = 1 }
go = "github.com/ventrion/nativane/extensions/sample/go"
npm = "@nativane/sample"
csharp = "Nativane.Sample"

[[property]]
name = "amount"
type = "f64"
default = 0
doc = "The number."

[[event]]
name = "change"
doc = "The number is another one now, by the user or by `reset`."

[[call]]
name = "reset"
doc = "Goes back to the number that it began with."

[[kind]]
name = "Stepper"
doc = "A number that the user changes with two buttons."
properties = ["amount"]
events = [{ name = "change", property = "amount" }]
calls = ["reset"]
value = "amount"
parts = true
```

The types are `f64`, `bool`, `string` and enums of your own, which are written as in [this description](../bindings/extension-test/extension.toml). Name an event together with its `property` if it tells of a new value of that. `value` and `parts` are for agents, which then read and set the value, and click the parts. `go`, `npm` and `csharp` are the names for Go, TypeScript and C#, the last a namespace; without one of them nothing is made for its language. No part of the namespace may be the name of a kind or an enum, or C# would find the namespace where an application means the kind. For a widget that shows a drawing of the application there are `[[shape]]`s, as in the same description.

## 2. Generate

```sh
cargo run --manifest-path ../nativane/Cargo.toml -p nativane-bindgen -- extension.toml .
```

This writes the C header, the bindings of all languages, `src/generated.rs` with the trait `library::Stepper` for you to implement, and `skills/nativane-sample/SKILL.md`, a page for coding agents that use the extension. Never edit these files: change the description and run the command again. With `--check` it only says which files are out of date.

## 3. Implement it

`Cargo.toml`:

```toml
[package]
name = "nativane-sample"
version = "0.1.0"
edition = "2024"
# What goes into the crate: not the other languages, or what has been built here.
include = ["/src", "/examples/*.rs", "/extension.toml", "/LICENSE*", "/README.md"]

[lib]
# For applications in Rust, and for all others.
crate-type = ["rlib", "cdylib"]

[features]
default = ["nativane", "widget"]
# The binding for Rust.
nativane = ["dep:nativane"]
# The functions for the other languages.
c-abi = []
# The controls of the platform, and without it the stand-in for tests.
widget = ["dep:gtk4", "dep:windows", "dep:objc2", "dep:objc2-app-kit", "dep:objc2-foundation"]

[dependencies]
nativane = { version = "0.2.0", path = "../nativane/crates/nativane", optional = true }

# In the versions that Nativane has, so that both have the same type of widget. Keep all three
# also if you leave a platform out: `widget` names them, and only that of the target is built.
[target.'cfg(target_os = "linux")'.dependencies]
gtk4 = { version = "0.11", features = ["v4_14"], optional = true }

[target.'cfg(windows)'.dependencies]
windows = { version = "0.101", features = [
    "Win32_Graphics_Gdi",
    "Win32_System_SystemServices",
    "Win32_UI_Controls",
    "Win32_UI_HiDpi",
    "Win32_UI_Input_KeyboardAndMouse",
    "Win32_UI_Shell",
    "Win32_UI_WindowsAndMessaging",
], optional = true }

[target.'cfg(target_os = "macos")'.dependencies]
objc2 = { version = "0.6.5", optional = true }
objc2-app-kit = { version = "0.3.2", default-features = false, features = [
    "std",
    "NSButton",
    "NSControl",
    "NSLayoutAnchor",
    "NSLayoutConstraint",
    "NSResponder",
    "NSStackView",
    "NSText",
    "NSTextField",
    "NSView",
    "objc2-core-foundation",
], optional = true }
objc2-foundation = { version = "0.3.2", default-features = false, features = [
    "std",
    "NSArray",
    "NSGeometry",
    "NSString",
    "objc2-core-foundation",
], optional = true }

[dev-dependencies]
# So that `nativane` can look at the program.
nativane = { path = "../nativane/crates/nativane", features = ["inspect"] }

[[example]]
name = "number"
```

`src/lib.rs` chooses the controls of the platform:

```rust
//! A number with two buttons: the sample of an extension of Nativane.
//! docs/extensions.md goes through it file by file.

mod generated;
pub use generated::*;

/// The library, which is the same on every platform.
mod platform;

/// The controls of the platform. A build without the feature `widget`, and a platform that
/// has no line here, takes `view.rs`, which shows nothing: deleting its line is all it takes
/// to leave a platform out.
#[cfg_attr(all(feature = "widget", target_os = "linux"), path = "gtk.rs")]
#[cfg_attr(all(feature = "widget", windows), path = "win32.rs")]
#[cfg_attr(all(feature = "widget", target_os = "macos"), path = "appkit.rs")]
mod view;
```

`src/platform.rs` implements the trait `library::Stepper` of `src/generated.rs`. A method gets a property of the type `string` as `&str`, and one of an enum as that enum, which is in `src/generated.rs` too. Nothing in `src/platform.rs` depends on the platform:

```rust
//! What is the same on every platform: the number, and who hears of it. The controls are
//! in the module `view`.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use crate::library::{self, Error, Part};
use crate::view::{View, Widget};

/// An instance. When it is dropped, the controls lose what they call, so nobody is
/// called any more.
pub struct Stepper(pub(crate) Rc<Number>);

type Tell = Box<dyn Fn(f64)>;

pub(crate) struct Number {
    view: View,
    now: Cell<f64>,
    /// The first that it was given.
    began: OnceCell<f64>,
    tell: RefCell<Option<Tell>>,
    /// The user has changed it, and nobody was told yet.
    is_new: Cell<bool>,
}

impl Number {
    fn show(&self, amount: f64) {
        self.now.set(amount);
        self.view.show(&amount.to_string());
    }

    /// What the user does. By 0 it only tells what has waited.
    pub(crate) fn step(&self, by: f64) {
        self.change(self.now.get() + by);
    }

    fn change(&self, amount: f64) {
        if amount != self.now.get() {
            self.show(amount);
            self.is_new.set(true);
        }
        if let Some(tell) = &*self.tell.borrow()
            && self.is_new.take()
        {
            tell(amount);
        }
    }
}

fn finite(amount: f64) -> Result<f64, Error> {
    match amount.is_finite() {
        true => Ok(amount),
        false => Err(Error::Value(format!("{amount} is no number to count from"))),
    }
}

impl library::Stepper for Stepper {
    type Widget = Widget;

    fn new() -> Result<Stepper, Error> {
        let number = Rc::new(Number {
            view: View::new()?,
            now: Cell::default(),
            began: OnceCell::new(),
            tell: RefCell::default(),
            is_new: Cell::default(),
        });
        number.show(0.0);
        let of = Rc::downgrade(&number);
        number.view.connect(move |by| {
            if let Some(number) = of.upgrade() {
                number.step(by);
            }
        });
        Ok(Stepper(number))
    }

    fn widget(&self) -> Widget {
        self.0.view.widget()
    }

    fn widget_address(&self) -> *mut c_void {
        self.0.view.address()
    }

    fn set_amount(&self, amount: f64) -> Result<(), Error> {
        let amount = finite(amount)?;
        self.0.began.get_or_init(|| amount);
        self.0.show(amount);
        // Nobody hears later of what was there before.
        self.0.is_new.set(false);
        Ok(())
    }

    fn on_change(&self, tell: Box<dyn Fn(f64)>) -> Result<(), Error> {
        self.0.tell.replace(Some(tell));
        if self.0.is_new.get() {
            // Not here, but once the loop comes back to the library.
            self.0.view.later();
        }
        Ok(())
    }

    fn reset(&self) -> Result<(), Error> {
        self.0.change(*self.0.began.get_or_init(|| 0.0));
        Ok(())
    }

    fn enter(&self, text: &str) -> Result<(), Error> {
        let amount = text.trim().parse();
        let amount = amount.map_err(|_| Error::Value(format!("{text:?} is no number")))?;
        self.0.change(finite(amount)?);
        Ok(())
    }

    fn parts(&self) -> Vec<Part> {
        let frames = ["less", "more"].into_iter().zip(self.0.view.frames());
        frames
            .map(|(name, [x, y, width, height])| Part {
                name: name.into(),
                text: String::new(),
                x,
                y,
                width,
                height,
            })
            .collect()
    }

    fn click_part(&self, name: &str) -> Result<(), Error> {
        match name {
            "less" => self.0.view.click(0),
            "more" => self.0.view.click(1),
            _ => return Err(Error::Value(format!("there is no part {name:?}"))),
        }
        Ok(())
    }
}
```

The rules that this file keeps, and yours has to keep too:

- `set_...` calls no handler, and no handler hears later of what was there before it. Only what the user does, a call, `enter` and `click_part` do.
- An agent reads what `set_...` was given last, or a later event has told. If your widget goes on from there by itself, and then keeps what it shows when it is given the same value again, write `keeps = true` at the property. The method then returns `Given::Taken` or `Given::Kept`.
- An event is handled in a later turn. If your widget has to wait for that, write `heard = true` at the event in the list of the kind, such as `{ name = "change", property = "amount", heard = true }`. Your library then has the method `change_heard`, which is called once for each event, in their order, when the application has handled it and your widget has been given what the application has made of it.
- What cannot be done is an `Error`, and changes nothing. Do not panic.
- What happens before `on_...` was called waits, and is told from the loop, not within `on_...`.
- When the instance is dropped, nobody is called any more.

`src/gtk.rs` has the controls for Linux:

```rust
use std::cell::OnceCell;
use std::ffi::c_void;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation, glib};

use crate::library::Error;

pub use gtk4::Widget;

pub struct View {
    all: gtk4::Box,
    buttons: [Button; 2],
    number: Label,
    step: OnceCell<Rc<dyn Fn(f64)>>,
}

impl View {
    pub fn new() -> Result<View, Error> {
        // The shared library has a `gtk4` of its own, which does not know that the
        // application has done this already.
        gtk4::init().map_err(|e| Error::Platform(e.to_string()))?;
        let buttons = [Button::with_label("Less"), Button::with_label("More")];
        // As wide as four digits, so that it does not change its size with each number.
        let number = Label::builder().width_chars(4).build();
        let all = gtk4::Box::new(Orientation::Horizontal, 6);
        all.append(&buttons[0]);
        all.append(&number);
        all.append(&buttons[1]);
        Ok(View {
            all,
            buttons,
            number,
            step: OnceCell::new(),
        })
    }

    /// What a click on a button calls.
    pub fn connect(&self, step: impl Fn(f64) + 'static) {
        let step = self.step.get_or_init(|| Rc::new(step));
        for (button, by) in self.buttons.iter().zip([-1.0, 1.0]) {
            let step = Rc::clone(step);
            button.connect_clicked(move |_| step(by));
        }
    }

    /// Calls that with 0 from the loop.
    pub fn later(&self) {
        if let Some(step) = self.step.get().cloned() {
            glib::idle_add_local_once(move || step(0.0));
        }
    }

    pub fn widget(&self) -> Widget {
        self.all.clone().upcast()
    }

    pub fn address(&self) -> *mut c_void {
        self.all.as_ptr().cast()
    }

    pub fn show(&self, number: &str) {
        self.number.set_text(number);
    }

    /// Where the buttons are: x, y, width and height.
    pub fn frames(&self) -> [[f64; 4]; 2] {
        self.buttons.each_ref().map(|button| {
            let frame = button.compute_bounds(&self.all).unwrap_or_default();
            [frame.x(), frame.y(), frame.width(), frame.height()].map(f64::from)
        })
    }

    pub fn click(&self, button: usize) {
        self.buttons[button].emit_clicked();
    }
}
```

`frames` are in logical pixels from the top left corner of the widget. `gtk4::init` comes first: the shared library has a copy of `gtk4` of its own, which otherwise takes GTK for not started.

The others have the same functions with other controls:

- [src/win32.rs](../extensions/sample/src/win32.rs) for Windows. The buttons are in a window of their own, a child of `HWND_MESSAGE` that has its natural size from the start. Its procedure hears of the clicks, passes the font on to what is in it, and asks the window around it for the colours. The buttons look as those of today without you doing anything, except within a program with a loop of its own, where Nativane gives the thread that look only while `start` builds the interface and in its turns, so that what is made at another time has the look that the program's manifest asks for. When the node is disabled, Nativane disables the window around yours and has it painted anew, of which Windows tells nobody in it: a control of Windows looks disabled only if you disable it, as the sample does on `WM_PAINT` after asking each window around with `IsWindowEnabled`. All calls of Win32 are `unsafe`: say above each why it holds.
- [src/appkit.rs](../extensions/sample/src/appkit.rs) for macOS. A class of Objective-C, defined with `define_class!`, is what the buttons call. AppKit counts from the bottom, so `frames` turns the places around.

[src/view.rs](../extensions/sample/src/view.rs) is for tests without a screen, and for a platform that you leave out. To leave one out, delete its line in `src/lib.rs`, and its file if you like.

## 4. Show it in Rust

`examples/number.rs`:

```rust
use nativane::{App, RunError};
use nativane_sample::stepper;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Sample").run(|ui| {
        let amount = ui.state(3.0);
        let number = stepper(ui)
            .id("number")
            .accessible_label("Number")
            .amount(amount)
            .on_change(move |now| amount.set(now));
        let text = amount.map(|now| format!("The number is {now}"));

        ui.window().id("main").title("Sample").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(number)
                .child(ui.label().id("shown").text(text))
                .child(
                    ui.button()
                        .id("ten")
                        .text("Ten")
                        .on_click(move || amount.set(10.0)),
                )
                .child(
                    ui.button()
                        .id("reset")
                        .text("Reset")
                        .on_click(move || _ = number.reset()),
                ),
        );
    })
}
```

Start it with the inspection:

```sh
NATIVANE_INSPECT=1 cargo run --example number
```

In another terminal, look at it and operate it as an agent does:

```text
$ nativane tree
main  Window  "Sample"  0,0 280x188
  'main/column[0]'  Column  0,0 280x188
    number  Stepper  "Number"  value="3"  16,16 186x34  focused
      part "less": ""  0,0 67x34
      part "more": ""  115,0 71x34
    shown  Label  "The number is 3"  16,62 120x18
    ten  Button  "Ten"  16,92 59x34
    reset  Button  "Reset"  16,138 75x34
$ nativane set-value number 7
number  Stepper  "Number"  value="7"  16,16 186x34  focused
$ nativane click number more
number  Stepper  "Number"  value="8"  16,16 186x34  focused
$ nativane click reset
reset  Button  "Reset"  16,138 75x34
$ nativane issues
```

If `issues` finds something, or `set-value` does not change the number, correct that before you go on: the other languages use the same code.

## 5. Build the libraries

C++, Python, Go, TypeScript and C# load your extension as a shared library, next to that of Nativane:

```sh
cargo build --release --lib --no-default-features --features "c-abi widget"
(cd ../nativane && cargo build -p nativane-ffi)
```

The commands of this page are for Linux. On macOS the libraries end in `.dylib` instead of `.so`, and `DYLD_LIBRARY_PATH` takes the place of `LD_LIBRARY_PATH`. For Windows see [below](#on-windows).

## 6. Show it in C++

`CMakeLists.txt` and `examples/number.cpp` are there already. An application of others adds your directory with `add_subdirectory` and links `nativane-sample::nativane-sample`.

```sh
cmake -S ../nativane/bindings/cpp -B build-nativane \
    -DNATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
cmake --install build-nativane --prefix "$PWD/nativane-installed"
cmake -B build -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
cmake --build build
```

```sh
NATIVANE_INSPECT=1 ./build/number
```

## 7. Show it in Python

`python/src/nativane_sample/__init__.py` is the package, and `examples/number.py` its program:

```python
"""A number with two buttons."""

from ._generated import *
```

```sh
export PYTHONPATH="$PWD/python/src:$PWD/../nativane/bindings/python/src"
export NATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
# Where the library of the extension is.
export LD_LIBRARY_PATH="$PWD/target/release"
NATIVANE_INSPECT=1 python3 examples/number.py
```

## 8. Show it in Go

`go/examples/number/main.go` is the program, and `go/go.mod` takes Nativane from the checkout.

```sh
cd go
libraries="$PWD/../target/release" nativane="$PWD/../../nativane/target/debug"
# Go splits it at spaces, but not what is in quotes of its own.
export CGO_LDFLAGS="'-L$libraries' '-Wl,-rpath,$libraries' '-L$nativane' '-Wl,-rpath,$nativane'"
NATIVANE_INSPECT=1 go run ./examples/number
```

## 9. Show it in TypeScript

`typescript/` is the package, with its program in `examples`, which imports the package by its name. Node runs the files as they are:

```sh
# The addon with which Node calls Nativane.
(cd ../nativane && scripts/typescript-addon.sh target/debug)
export NATIVANE_ADDON="$PWD/../nativane/target/debug/nativane.node"
# Where the package looks for the library of the extension.
mkdir -p typescript/lib
ln -sfn ../../target/release "typescript/lib/linux-$(node -p process.arch)"
cd typescript
npm install --no-save ../../nativane/bindings/typescript
NATIVANE_INSPECT=1 node examples/number.ts
```

The library is called with [koffi](https://koffi.dev), which npm installs with its own compiled parts, so you need no compiler for it, and its script does not have to run. Only the generated `src/ffi.ts` names it. On macOS the directory in `lib` is `darwin-universal`.

## 10. Show it in C#

The binding for C# is experimental, and needs the SDK of .NET 10. `csharp/Nativane.Sample.csproj` is the project of the package, with the class of each kind in `csharp/Generated.g.cs`, and `csharp/examples/number` its program. The file of the project has the name of the namespace, and so has the package: if you change the key `csharp`, rename the file too. The program:

```csharp
using Nativane;
using Nativane.Sample;

new App("dev.nativane.Sample").Run(ui =>
{
    var amount = ui.State(3.0);
    var number = new Stepper(ui)
        .Id("number")
        .AccessibleLabel("Number")
        .Amount(amount)
        .OnChange(amount.Set);

    ui.Window().Id("main").Title("Sample").Width(280).Child(
        ui.Column().Padding(16).Gap(12).Children(
            number,
            ui.Label().Id("shown").Text(amount.Map(now => $"The number is {now}")),
            ui.Button().Id("ten").Text("Ten").OnClick(() => amount.Value = 10),
            ui.Button().Id("reset").Text("Reset").OnClick(() => { number.Reset(); })));
});
```

Build and start it:

```sh
dotnet build csharp/examples/number -o build-csharp
# A program takes the libraries that are beside it.
cp ../nativane/target/debug/libnativane_ffi.so target/release/libacme_gauge.so build-csharp
NATIVANE_INSPECT=1 ./build-csharp/number
```

In each language, the commands of step 4 print the same.

What you write by hand beside the generated files, as the canvas does for its pen, has these of the binding for Go, and no application needs them: `ExtensionHear` and `ExtensionHearEvent` set the function of an event that your package hears itself, which runs at once, within your library, and only computes; `NewComputed` makes a function of the application that you run when you choose, with the value of a signal; `ExtensionHere` is the place of the call that is under way, and `ExtensionReport` reports what the application has done wrong there; `ExtensionSize` is the size that the layout of Nativane has given the node. In TypeScript they are `_hear` and `_computedSize` of a handle, and `Computed`, `Call` and `report` of `nativane/extension`. In C# they are `Hear`, `Report` and `Size` of the `Instance` of a handle, and `ExtensionComputed<T>`, in the namespace `Nativane.Extensions`.

## 11. Make the packages

To give your extension to others, run this in its directory, in Git Bash on Windows:

```sh
../nativane/scripts/release/extension.sh build
```

The licences of the standard library of Rust, which go with the library, come from your toolchain, which needs its sources for them: `rustup component add rust-src`.

It publishes nothing. `target/packages/<name>/` then has, for the platform that you are on:

- `<name>-<version>.crate`, the crate, which it has built from what is in it.
- `<name>-<version>-<platform>.tar.gz`, on Windows `.zip`: the shared library, the headers and a CMake package, for `find_package(<name>)` and the target `<name>::<name>`, which brings Nativane's along.
- the wheel, with the library in it, which needs the wheel `nativane` of the minor version that you built with.
- `<name>-<version>-<platform>.tgz`, the package for npm with the files as JavaScript, as Node runs no TypeScript from below `node_modules`, and with the library for this platform. On npm an extension is one package with the libraries of all platforms. Make it of those of each, in the directory of the extension: `../nativane/scripts/release/extension.sh join <file>...`
- `go-proxy/`, your module as a proxy of Go serves it, to try it with `GOPROXY=file://...` before you tag it. Its library is the one in the archive, as with Nativane: whoever uses it names that directory in `CGO_LDFLAGS`.
- `nuget/`, the package for C#, such as `AcmeGauge`, and that of its symbols. It needs the package `Nativane` of the minor version that you built with. It has the library in `runtimes/` beside it, which is that of this platform alone. To make one for all platforms, build on each, put their directories `runtimes` together on one computer, and run `../nativane/scripts/release/extension.sh nuget` there.

You need what Nativane's own release needs: CMake, uv, Node, and on Linux GTK 4.14 or later with `patchelf`, so that the packages are those of one platform: build on each that you support. The version is that of `Cargo.toml`; `python/pyproject.toml` has to have the same and `nativane~=<version of Nativane>`, `typescript/package.json` the same and `~<version of Nativane>` of `nativane` as a peer dependency, and `go/go.mod` has to require that version of Nativane, as a `replace` does not count for those who use your module. The package for C# has the version of `Cargo.toml` too, with the suffix `-alpha` as long as that of Nativane has it; its description, `PackageLicenseExpression` and `Authors`, where you write your name in place of that of the package, are in the project in `csharp/`, and a `README.md` beside that is shown on nuget.org. Without an SDK of .NET 10 it is left out, and already the command of step 1 leaves the files for C# out. The files `LICENSE*` in your directory go into the packages; the crate has what the `include` of your `Cargo.toml` names. If your widget is not there on a system yet, name the others in `Cargo.toml`, as `platforms = ["linux", "macos"]` under `[package.metadata.nativane]`: on a system that is not named, `build` and `test` make and try nothing.

Then try them: build those of Nativane with `../nativane/scripts/release/library.sh build`, and run `../nativane/scripts/release/extension.sh test`. It builds your programs in an empty directory from the packages alone, starts each, and runs `examples/operate.sh` on it, a script of commands of `nativane`. It needs a display, Go and Node, and for C# Clang, or on Windows the compiler of Visual Studio, as it also tries your program compiled ahead of time.

## On Windows

Run the command of step 1 in Git Bash, which has the `perl` that it needs, and those of steps 2, 4 and 5 as they are. The libraries are `nativane_sample.dll` and `nativane_ffi.dll`. What differs in PowerShell:

```powershell
# C++
cmake -S ..\nativane\bindings\cpp -B build-nativane `
    "-DNATIVANE_LIBRARY=$PWD\..\nativane\target\debug\nativane_ffi.dll"
cmake --install build-nativane --prefix "$PWD\nativane-installed"
cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-installed"
cmake --build build --config Release
# Run .\build\Release\number.exe

# Python: both libraries are named.
$env:PYTHONPATH = "$PWD\python\src;$PWD\..\nativane\bindings\python\src"
$env:NATIVANE_LIBRARY = "$PWD\..\nativane\target\debug\nativane_ffi.dll"
$env:ACME_GAUGE_LIBRARY = "$PWD\target\release\acme_gauge.dll"
# Run python examples\number.py

# Go, which needs a GCC: both libraries in a directory of their own, where the
# linker and Windows look for them.
mkdir lib
copy ..\nativane\target\debug\nativane_ffi.dll lib
copy target\release\acme_gauge.dll lib
$env:CGO_LDFLAGS = "`"-L$PWD\lib`""
$env:PATH = "$PWD\lib;$env:PATH"
# Run go -C go run ./examples/number

# TypeScript: Git Bash makes the addon, and the package finds the library in `lib`.
& "$env:ProgramFiles\Git\bin\bash.exe" ../nativane/scripts/typescript-addon.sh ../nativane/target/debug
$env:NATIVANE_ADDON = "$PWD\..\nativane\target\debug\nativane.node"
mkdir typescript\lib\win32-x64
copy target\release\acme_gauge.dll typescript\lib\win32-x64
cd typescript
npm install --no-save ..\..\nativane\bindings\typescript
cd ..
# Run node typescript\examples\number.ts

# C#: both libraries beside the program.
dotnet build csharp\examples\number -o build-csharp
copy ..\nativane\target\debug\nativane_ffi.dll build-csharp
copy target\release\acme_gauge.dll build-csharp
# Run .\build-csharp\number.exe
```
