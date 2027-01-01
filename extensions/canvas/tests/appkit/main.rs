//! What the canvas of macOS shows and does, with real windows. AppKit works on the main thread
//! only, so this has a harness of its own. The windows stay behind those of others, and all
//! input is sent within the process, so whoever runs this can go on with their work.
#![allow(unsafe_code, clippy::unwrap_used)]

#[cfg(all(target_os = "macos", feature = "widget"))]
mod support;
#[cfg(all(target_os = "macos", feature = "widget"))]
mod tests;

#[cfg(not(all(target_os = "macos", feature = "widget")))]
fn main() {}

#[cfg(all(target_os = "macos", feature = "widget"))]
fn main() -> std::process::ExitCode {
    use libtest_mimic::{Arguments, Trial};

    // SAFETY: there is no other thread yet.
    unsafe { std::env::set_var("NATIVANE_BACKGROUND", "1") };
    support::replace_what_the_user_has_set();
    let mut arguments = Arguments::from_args();
    // Then they run on this thread, which is the main one.
    arguments.test_threads = Some(1);
    let trials = tests::ALL.iter().map(|(name, test)| {
        Trial::test(*name, move || {
            objc2::rc::autoreleasepool(|_| test());
            Ok(())
        })
    });
    libtest_mimic::run(&arguments, trials.collect()).exit_code()
}
