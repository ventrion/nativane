//! An application that exists already takes one page from Nativane: the page is in
//! `page.rs`, and the application around it, with GTK4 in `program.rs`, with Win32 in
//! `program_win32.rs` and with AppKit in `program_appkit.rs`. Elsewhere the same page is a program of its own.
#![cfg_attr(
    any(
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    ),
    allow(unsafe_code)
)]

mod page;
#[cfg(all(target_os = "linux", feature = "gtk"))]
mod program;
#[cfg(all(windows, feature = "win32"))]
#[path = "program_win32.rs"]
mod program;
#[cfg(all(target_os = "macos", feature = "appkit"))]
#[path = "program_appkit.rs"]
mod program;

#[cfg(all(target_os = "linux", feature = "gtk"))]
fn main() -> nativane::gtk::gtk4::glib::ExitCode {
    program::main()
}

#[cfg(any(
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    program::main()
}

#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
)))]
fn main() -> Result<(), nativane::RunError> {
    nativane::App::new("dev.nativane.Embedded").run(|ui| {
        page::appearance(ui);
    })
}
