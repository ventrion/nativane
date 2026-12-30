//! An application that exists already takes one page from Nativane: the page is in
//! `page.rs`, and the GTK4 application around it in `program.rs`. Elsewhere the same page
//! is a program of its own.

mod page;
#[cfg(all(target_os = "linux", feature = "gtk"))]
mod program;

#[cfg(all(target_os = "linux", feature = "gtk"))]
fn main() -> nativane::gtk::gtk4::glib::ExitCode {
    program::main()
}

#[cfg(not(all(target_os = "linux", feature = "gtk")))]
fn main() -> Result<(), nativane::RunError> {
    nativane::App::new("dev.nativane.Embedded").run(|ui| {
        page::appearance(ui);
    })
}
