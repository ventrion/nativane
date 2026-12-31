//! What a handle of the backend gives on a thread that has no views. A program of its own, as
//! it says something with AppKit only, which `scripts/check.sh macos` runs it with.

#[cfg(all(target_os = "macos", feature = "appkit"))]
fn main() {
    use nativane::appkit::EmbeddedWindow;
    use nativane::{App, RunError};

    // As an application without a screen in a test: not on the main thread.
    let build = || {
        let mut had_one = None;
        let result = App::new("dev.nativane.Test").start_headless(|ui| {
            had_one = Some(ui.window().widget().is_some());
        });
        assert_eq!(had_one, Some(false));
        let Err(RunError::Interface { errors, .. }) = result else {
            panic!("no error");
        };
        assert_eq!((errors[0].receiver, errors[0].method), ("Window", "widget"));
    };
    std::thread::spawn(build).join().unwrap();
}

#[cfg(not(all(target_os = "macos", feature = "appkit")))]
fn main() {}
