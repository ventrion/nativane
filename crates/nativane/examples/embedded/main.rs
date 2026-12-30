//! An application that exists already takes one page from Nativane: `program.rs`, for
//! GTK4. In a page of the web every application is in an element of it already.

#[cfg(target_os = "linux")]
mod program;

#[cfg(target_os = "linux")]
fn main() -> nativane::gtk::gtk4::glib::ExitCode {
    program::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("This example needs GTK4.");
}
