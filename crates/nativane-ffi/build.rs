//! What the linker has to know about the shared library.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        // GTK keeps the types that this library registers, so its code must stay
        // when a program closes it.
        println!("cargo::rustc-cdylib-link-arg=-Wl,-z,nodelete");
    }
}
