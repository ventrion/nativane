//! What is special to macOS, through the public interface and with real windows. The
//! rest is in the conformance suite.
//!
//! The windows stay behind those of others, and the input is sent within the
//! process, so whoever runs the tests can go on with their work.
#![allow(clippy::expect_used, clippy::unwrap_used, unsafe_code)]

#[cfg(target_os = "macos")]
mod input;
#[cfg(target_os = "macos")]
mod layout;
#[cfg(target_os = "macos")]
mod lifecycle;
#[cfg(target_os = "macos")]
mod looks;
#[cfg(target_os = "macos")]
mod resize;
#[cfg(target_os = "macos")]
mod support;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    use libtest_mimic::{Arguments, Trial};

    // SAFETY: there is no other thread yet.
    unsafe { std::env::set_var("NATIVANE_BACKGROUND", "1") };
    let mut arguments = Arguments::from_args();
    // Then they run on this thread, which is the main one.
    arguments.test_threads = Some(1);
    let all = [
        input::TESTS,
        layout::TESTS,
        lifecycle::TESTS,
        looks::TESTS,
        resize::TESTS,
    ];
    let trials = all.into_iter().flatten().map(|(name, test)| {
        Trial::test(*name, move || {
            objc2::rc::autoreleasepool(|_| test());
            Ok(())
        })
    });
    libtest_mimic::run(&arguments, trials.collect()).exit_code()
}
