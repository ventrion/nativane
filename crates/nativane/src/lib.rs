//! Native user interfaces, written in plain Rust: every control is the
//! platform's own. There is no markup, no macro and no build step.
//!
#![doc = concat!("```no_run\n", include_str!("../examples/counter.rs"), "```")]
//!
//! The same source runs with GTK4 on Linux, with the controls of Windows, as
//! HTML in a browser and, with the first kinds of nodes, with the controls of
//! macOS; see [`App::run`] for how the backend is chosen. `examples/form.rs` has text
//! fields and checks what the user enters.
//!
//! # How it works
//!
//! - **[`Ui`] makes everything.** It has a method for each kind of node, and
//!   [`Ui::state`] for the values that change.
//! - **A node is a handle with a method for each property.** `label.text("a")`
//!   sets the text, whether the interface is being built or a handler runs an
//!   hour later. Each such method returns the handle, so that calls can be
//!   chained. The handle is `Copy`, and each copy refers to the same node.
//! - **A signal computes from others.** [`Signal::map`] and
//!   [`Signal::combine`] return the new one, to go on with or to give to a
//!   property.
//! - **Many items are [`Records`].** [`Ui::records`] makes them for a [`Table`],
//!   which shows each as a row. One of them changes without a copy of the others.
//! - **A property takes a value or a signal.** With a [`State`], or a
//!   [`Signal`] derived from it, it follows the changes. See [`IntoProperty`]
//!   for what can be passed.
//! - **Handlers get what the event carries**, and nothing else. They change
//!   states and nodes, which a `move` closure takes with it: [`Ui`], states and
//!   nodes are `Copy`, so any number of handlers can use the same one. A handler
//!   can be replaced but not added to; it lives as long as its node.
//! - **Other threads send values.** Nodes and states stay on the thread of the
//!   application. [`Ui::sender`] gives a thread, or a future in a browser, a
//!   [`Sender`] whose values a handler of the application gets.
//!   `examples/progress.rs` shows the progress of work and cancels it.
//! - **Errors need no `?`.** A wrong value, or the use of a node that was
//!   destroyed, never panics. [`App::run`] returns all [`Error`]s made while
//!   the interface is built, with file, line and method; [`App::on_error`] gets
//!   those made later.
//!
//! # Changing the interface later
//!
//! What depends on a value follows a signal. Nodes that come and go are added
//! and destroyed through the handles:
//!
//! ```
//! # fn build(ui: nativane::Ui) {
//! let list = ui.column().gap(4);
//! let add = move || {
//!     let item = ui.row().gap(8);
//!     let remove = ui.button().text("Remove").on_click(move || item.destroy());
//!     list.child(item.child(ui.label().text("An item")).child(remove));
//! };
//! ui.window().child(
//!     ui.column()
//!         .child(ui.button().text("Add").on_click(add))
//!         .child(list),
//! );
//! # }
//! ```
//!
//! A [`State`] is never freed, so do not make one for each row that comes and
//! goes. Keep the data of all rows in one state, with an id for each. A node only
//! shows values, they cannot be read back from it. So what removes a row changes
//! both:
//!
//! ```
//! # use std::collections::BTreeMap;
//! # fn build(ui: nativane::Ui) {
//! let made = ui.state(0);
//! // Whether each entry is done, by its id.
//! let entries = ui.state(BTreeMap::new());
//! let list = ui.column().gap(4);
//! let add = move || {
//!     let id = made.get();
//!     made.set(id + 1);
//!     entries.update(|all| {
//!         all.insert(id, false);
//!     });
//!     let row = ui.row().gap(8);
//!     let done = ui.checkbox().text(format!("Entry {id}"));
//!     done.on_change(move |is_done| {
//!         entries.update(|all| {
//!             all.insert(id, is_done);
//!         });
//!     });
//!     let remove = ui.button().text("Remove").on_click(move || {
//!         entries.update(|all| {
//!             all.remove(&id);
//!         });
//!         row.destroy();
//!     });
//!     list.child(row.child(done).child(remove));
//! };
//! let open = entries.map(|all| all.values().filter(|is_done| !**is_done).count());
//! ui.window().child(
//!     ui.column()
//!         .child(ui.label().text(open.map(|open| format!("{open} open"))))
//!         .child(ui.button().text("Add").on_click(add))
//!         .child(list),
//! );
//! # }
//! ```
//!
//! The line in an error is that of the call. So write
//! `labels.iter().for_each(|label| label.destroy())`: a method passed by its
//! name, as in `for_each(Label::destroy)`, is called in the standard library,
//! and the error names a line there.
//!
//! # Widgets of the platform
//!
//! What no kind of node offers, such as a browser view, a map or a drawing of
//! one's own, is a widget of the platform in a [`NativeHost`]. The layout, the
//! tab order and the inspection treat it like any other node. The widget itself
//! is written for one platform, so the method that takes it is in the module
//! for that platform, and the rest of the interface stays portable:
//!
//! ```ignore
//! #[cfg(target_os = "linux")]
//! use nativane::gtk::HostContent;
//! #[cfg(target_arch = "wasm32")]
//! use nativane::web::HostContent;
//! #[cfg(windows)]
//! use nativane::win32::HostContent;
//! #[cfg(target_os = "macos")]
//! use nativane::appkit::HostContent;
//!
//! // A `gtk4::Widget` on Linux, a `web_sys::Element` in a browser, an `HWND` on
//! // Windows, an `NSView` on macOS.
//! let host = ui.native_host().grow(1).content(&my_chart());
//! ```
//!
//! `examples/dots.rs` draws on each.
//!
//! # What the compiler finds
//!
//! Each kind has only the methods for its own properties and events. A label
//! has a text, but no title:
//!
//! ```
//! # fn build(ui: nativane::Ui) {
//! ui.label().text("Hello");
//! # }
//! ```
//! ```compile_fail,E0599
//! # fn build(ui: nativane::Ui) {
//! ui.label().title("Hello");
//! # }
//! ```
//!
//! A column has children, a button has none, and a window is in no other node:
//!
//! ```
//! # fn build(ui: nativane::Ui) {
//! ui.column().child(ui.label());
//! # }
//! ```
//! ```compile_fail,E0599
//! # fn build(ui: nativane::Ui) {
//! ui.button().child(ui.label());
//! # }
//! ```
//! ```compile_fail,E0277
//! # fn build(ui: nativane::Ui) {
//! ui.column().child(ui.window());
//! # }
//! ```
//!
//! A value, or that of a signal, has the type of the property:
//!
//! ```
//! # fn build(ui: nativane::Ui) {
//! ui.label().text("12");
//! ui.label().text(ui.state(12).map(|n| n.to_string()));
//! # }
//! ```
//! ```compile_fail,E0277
//! # fn build(ui: nativane::Ui) {
//! ui.label().text(12);
//! # }
//! ```
//! ```compile_fail,E0277
//! # fn build(ui: nativane::Ui) {
//! ui.label().text(ui.state(12));
//! # }
//! ```
//!
//! # Below this API
//!
//! [`untyped`] has the API of the core, on which this one stands, for tools and
//! tests. An application does not need it.

mod app;
#[cfg(all(target_os = "macos", feature = "appkit"))]
pub mod appkit;
mod error;
pub mod extension;
mod generated;
#[cfg(all(target_os = "linux", feature = "gtk"))]
pub mod gtk;
mod host;
mod node;
mod platform;
mod property;
mod records;
mod sender;
mod signal;
mod sorted;
mod ui;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub mod web;
#[cfg(all(windows, feature = "win32"))]
pub mod win32;

pub use nativane_core as untyped;
#[cfg(feature = "headless")]
pub use nativane_headless as headless;

#[cfg(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
))]
pub use app::Running;
pub use app::{App, BuildResult, RunError};
pub use error::Error;
pub use generated::*;
pub use nativane_core::{
    ApplicationGone, Bytes, Insets, InvalidValue, Length, Part, Rect, TurnError, UsageError,
    WidgetKind,
};
pub use node::{Child, Owner};
pub use property::{IntoProperty, IntoValue};
pub use records::Records;
pub use sender::Sender;
pub use signal::{Signal, State};
pub use ui::Ui;

/// So that the code of the README compiles.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
