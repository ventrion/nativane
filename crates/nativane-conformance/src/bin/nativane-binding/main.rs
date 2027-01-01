//! The Rust program of the suite for bindings, and the reference for the same
//! program in every other language. Section 9 of the architecture document says
//! how the suite runs it; this says what a program does.
//!
//! # Start and end
//!
//! It is started with the name of a scenario as its last argument, builds the
//! interface of it with its binding, and runs the application. It ends as the
//! application does: with a failure if the application could not start, and
//! successfully otherwise. It prints nothing of its own to stdout or stderr.
//! What the binding prints is checked: a line that starts with `nativane` fails
//! a scenario that does not expect it.
//!
//! # The interfaces
//!
//! | Scenario | Interface |
//! |---|---|
//! | `every` | generated from the spec by the generator of the binding, `every.rs` |
//! | `signals`, `children`, `records`, `list`, `windows`, `scrolling`, `context_menu`, `clipboard`, `quit` | in `scenarios.rs` |
//! | `errors`, `no_window`, `later_errors`, `failing_handler` | in `errors.rs` |
//! | `content`, `post`, `flood` | in `platform.rs` |
//!
//! Each comment there says what the interface has to do. A program written in
//! another language uses the same ids and texts, as the driver goes by them.
//!
//! # The log
//!
//! A handler that says `log.event("save", "click")` adds the line `save.click`
//! to the log, and `log.event_with("name", "change", value)` adds
//! `name.change: <value>`: `true` or `false` for a truth value, and a text as
//! it is. The log is the text of a Label with the id `log` that is not visible,
//! each line with a line feed after it; see `nativane_conformance::Log`. Only
//! events of the spec are written to it.
//!
//! # Errors that are printed
//!
//! An error is printed, or given to the error handler, as a text that has
//! `<Type>.<method>: <message>` in one line, such as `Row.gap: property "gap"
//! takes numbers >= 0, not -8`. The type is that of section 10, and the method
//! is spelled as the language does it. Before the type stands the place of the
//! call, `<file>:<line>` or `<file>:<line>:<column>`, unless the language cannot
//! tell it. In TypeScript it stands after the message instead, as
//! `(<file>:<line>)`.
//!
//! # What is for Rust alone
//!
//! A second argument breaks the program in one way, see `faults.rs`, which shows
//! that the suite notices. No other program has it.

#[cfg(not(target_arch = "wasm32"))]
mod errors;
#[cfg(not(target_arch = "wasm32"))]
mod every;
#[cfg(not(target_arch = "wasm32"))]
mod faults;
#[cfg(not(target_arch = "wasm32"))]
mod platform;
#[cfg(not(target_arch = "wasm32"))]
mod scenarios;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let scenario = arguments.next().ok_or("name a scenario")?;
    let fault = arguments.next();
    let app = nativane::App::new("dev.nativane.Binding");
    match scenario.as_str() {
        "every" => app.run(move |ui| {
            every::every(ui);
            fault.map_or(Ok(()), |fault| faults::apply(ui, &fault))
        })?,
        "signals" => app.run(scenarios::signals)?,
        "children" => app.run(scenarios::children)?,
        "records" => app.run(scenarios::records)?,
        "list" => app.run(scenarios::list)?,
        "windows" => app.run(scenarios::windows)?,
        "scrolling" => app.run(scenarios::scrolling)?,
        "context_menu" => app.run(scenarios::context_menu)?,
        "clipboard" => app.run(scenarios::clipboard)?,
        "quit" => app.run(scenarios::quit)?,
        "errors" => app.run(errors::errors)?,
        "no_window" => app.run(errors::no_window)?,
        "later_errors" => errors::later_errors(app)?,
        // A handler of a Rust application returns nothing, and one that panics
        // ends it. So there is no `failing_handler`.
        "content" => app.run(platform::content)?,
        "post" => app.run(platform::post)?,
        "flood" => app.run(platform::flood)?,
        _ => return Err(format!("there is no scenario {scenario:?}").into()),
    }
    Ok(())
}

/// The suite does not run on the web.
#[cfg(target_arch = "wasm32")]
fn main() {}
