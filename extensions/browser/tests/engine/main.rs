//! What pages try with the engine of the platform: to get at the messages of the
//! application, out of the view, and at what the user has. All of them come from the test
//! or from its own server on the loopback address. The library is used as a binding uses
//! it, without Nativane. The engines run on the main thread only, so this is a program with
//! a harness of its own.
#![allow(clippy::unwrap_used)]

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod cases;
#[cfg_attr(target_os = "linux", path = "gtk.rs")]
#[cfg_attr(target_os = "macos", path = "appkit.rs")]
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod desk;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod server;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn main() {
    // With a home of its own, in which the tests look for what the pages have left. A
    // program can only give that to another one.
    const HOME: &str = "NATIVANE_BROWSER_HOME";
    if std::env::var_os(HOME).is_some() {
        return cases::run();
    }
    let home = tempfile::tempdir().unwrap();
    let mut program = std::process::Command::new(std::env::current_exe().unwrap());
    program.args(std::env::args_os().skip(1)).env(HOME, "1");
    // The last is that of macOS, which does not look at the first.
    for name in ["HOME", "CFFIXED_USER_HOME"] {
        program.env(name, home.path());
    }
    for name in [
        "XDG_CACHE_HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
    ] {
        program.env_remove(name);
    }
    let status = program.status().unwrap();
    drop(home);
    std::process::exit(status.code().unwrap_or(1));
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn main() {}
