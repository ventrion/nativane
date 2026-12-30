# Nativane for Blood

**Experimental.** It is tested with [Blood](https://github.com/anomalyco/blood) 0.0.28 alone, on Linux, and may change with every version of Blood, which itself promises nothing before 1.0. It does not support Windows. The bindings for [C++](../cpp/README.md), [Python](../python/README.md) and [Go](../go/README.md) are the ones to build on.

```blood
namespace counter

struct State { count: i64 = 0 }

enum Msg { Reset, Increment }

fn build(mut ui: nativane.Ui<State, Msg>) needs { nativane.Lib } {
    let _ = ui.window().id("main").title("Counter").width(280.0).child(
        ui.column().padding(16.0).gap(12.0).align(.Stretch)
            .child(ui.label().id("count").bind_text(mut ui, { s => "Count: ${s.count}" }))
            .child(
                ui.row().gap(8.0).justify(.End)
                    .child(ui.button().id("reset").text("Reset").on_click(mut ui, .Reset))
                    .child(ui.button().id("increment").text("Increment").on_click(mut ui, .Increment))
            )
    )
}

fn on(mut ui: nativane.Ui<State, Msg>, move msg: Msg) {
    match msg {
        .Reset => ui.state.count = 0
        .Increment => ui.state.count += 1
    }
}

pub fn main() -> u8 {
    provide { nativane.Lib } { nativane.run("dev.nativane.Counter", State {}, build, on) }
}
```

An application has a **state**, a struct of its own, and **messages**, an enum of its own. `build` makes the interface once. An event sends a message, `on` gets it and changes the state, and what is bound with `bind_...` follows.

That is another shape than in the other languages, whose handlers are functions that remember what they need. Blood cannot keep such a function yet; [ADR 0034](../../docs/adr/0034-blood-binding.md) has the reasons.

| For | Write |
|---|---|
| a property | `label.text("Hello")` |
| a property that follows the state | `label.bind_text(mut ui, { s => s.name.clone() })` |
| an event | `button.on_click(mut ui, .Save)` |
| an event with a value | `input.on_change(mut ui, { move text => Msg.Named(text) })` |
| the same for one of many rows | `box.on_change_for(mut ui, key, { move key, is_on => Msg.Ticked { key, is_on } })`, and `bind_..._for` |
| a node to change later | keep it in the state, as an `Option<nativane.Label>` |
| a message to oneself, or from another thread | `ui.send(.Next)`, or `nativane.send(inbox, .Loaded(data))` with `Options.inbox` |
| an error of your own | `ui.report("no such file")` |

[nativane.blood](nativane.blood) says how it works, and `blood map --sig 'nativane.Button.*'` lists what a kind of node has. [examples/form](examples/form/main.blood) has text fields, and [examples/tasks](examples/tasks/main.blood) rows that come and go.

## Use it

It needs Blood 0.0.28, Clang, and the shared library of Nativane. Nothing is published yet. From a checkout, on Linux with Rust and the development files of GTK 4.14 or later:

```sh
cargo build --release -p nativane-ffi
export LIBRARY_PATH=$PWD/target/release LD_LIBRARY_PATH=$PWD/target/release
cd bindings/blood
blood run counter.main
```

`LIBRARY_PATH` is for the linker, and `LD_LIBRARY_PATH` lets the program find the library when it runs.

Another package names it in its `package.blood`, with the commit that it wants:

```text
deps: [
    Dep {
        name: "nativane"
        source: .Git { url: "https://github.com/ventrion/nativane.git", rev: "<commit>", path: "bindings/blood" }
        allow_ffi: true
    }
]
```

## What to know

- **A trap ends the program,** in a message as anywhere else: an index out of range, or a number that overflows. No error handler hears of it. What fails with `fails` can be caught, and given to `ui.report`.
- **Errors have no line.** They name the method, such as `Row.gap`.
- **All that follows the state is computed after each message.** The library shows only what has changed. So a function for `bind_...` should be quick, and a long list belongs in a Table or a List, which ask only for the records in view.
- **Building is a further check.** `blood check` accepts some code of a binding that `blood build` refuses.
- **Widgets of the platform** cannot be put into a NativeHost yet.

`scripts/binding-tests.sh blood headless` runs the tests.
