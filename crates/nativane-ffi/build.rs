//! What the linker has to know about the shared library.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        // GTK keeps the types that this library registers, so its code must stay
        // when a program closes it.
        Ok("linux") => println!("cargo::rustc-cdylib-link-arg=-Wl,-z,nodelete"),
        // A program notes the name that the library has for itself, and finds it by
        // that when it starts. Without this it is the path of the build directory.
        Ok("macos") => {
            let name = "@rpath/libnativane_ffi.dylib";
            println!("cargo::rustc-cdylib-link-arg=-Wl,-install_name,{name}");
        }
        _ => {}
    }
}
