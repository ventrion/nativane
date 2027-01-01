//! What is special to macOS, through the public interface and with real windows. The
//! rest is in the conformance suite.
//!
//! The windows stay behind those of others, and the input is sent within the
//! process, so whoever runs the tests can go on with their work.
#![allow(clippy::expect_used, clippy::unwrap_used, unsafe_code)]

#[cfg(target_os = "macos")]
mod checkbox;
#[cfg(target_os = "macos")]
mod clipboard;
#[cfg(target_os = "macos")]
mod context_menu;
#[cfg(target_os = "macos")]
mod dialog;
#[cfg(target_os = "macos")]
mod embedded;
#[cfg(target_os = "macos")]
mod files;
#[cfg(target_os = "macos")]
mod image;
#[cfg(target_os = "macos")]
mod input;
#[cfg(target_os = "macos")]
mod layout;
#[cfg(target_os = "macos")]
mod lifecycle;
#[cfg(target_os = "macos")]
mod list;
#[cfg(target_os = "macos")]
mod list_times;
#[cfg(target_os = "macos")]
mod looks;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod message;
#[cfg(target_os = "macos")]
mod native_host;
#[cfg(target_os = "macos")]
mod radio_group;
#[cfg(target_os = "macos")]
mod resize;
#[cfg(target_os = "macos")]
mod scale;
#[cfg(target_os = "macos")]
mod scrolling;
#[cfg(target_os = "macos")]
mod select;
#[cfg(target_os = "macos")]
mod slider;
#[cfg(target_os = "macos")]
mod support;
#[cfg(target_os = "macos")]
mod table;
#[cfg(target_os = "macos")]
mod tabs;
#[cfg(target_os = "macos")]
mod text_area;
#[cfg(target_os = "macos")]
mod text_input;
#[cfg(target_os = "macos")]
mod toggle;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    use libtest_mimic::{Arguments, Trial};

    support::use_a_clipboard_of_its_own();
    if let Some(name) = std::env::var_os(support::CHILD) {
        // A function that does not return ends the process.
        let (_alive, end) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            if end.recv_timeout(std::time::Duration::from_secs(30))
                == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            {
                std::process::abort();
            }
        });
        let name = name.to_str().unwrap();
        let mut all = lifecycle::CHILDREN
            .iter()
            .chain(embedded::CHILDREN)
            .chain(files::CHILDREN)
            .chain(message::CHILDREN)
            .chain(clipboard::CHILDREN)
            .chain(context_menu::CHILDREN)
            .chain(scale::CHILDREN)
            .chain(image::CHILDREN)
            .chain(menu::CHILDREN);
        let (_, run) = all.find(|(found, _)| *found == name).expect("a function");
        objc2::rc::autoreleasepool(|_| run());
        println!("{}", support::DONE);
        return std::process::ExitCode::SUCCESS;
    }
    // SAFETY: there is no other thread yet.
    unsafe { std::env::set_var("NATIVANE_BACKGROUND", "1") };
    support::use_bars_that_take_no_room();
    support::use_the_button_of_the_tests();
    let mut arguments = Arguments::from_args();
    // Then they run on this thread, which is the main one.
    arguments.test_threads = Some(1);
    let all = [
        checkbox::TESTS,
        clipboard::TESTS,
        context_menu::TESTS,
        dialog::TESTS,
        embedded::TESTS,
        files::TESTS,
        image::TESTS,
        input::TESTS,
        layout::TESTS,
        lifecycle::TESTS,
        list::TESTS,
        list_times::TESTS,
        looks::TESTS,
        menu::TESTS,
        message::TESTS,
        native_host::TESTS,
        radio_group::TESTS,
        resize::TESTS,
        scale::TESTS,
        scrolling::TESTS,
        select::TESTS,
        slider::TESTS,
        table::TESTS,
        tabs::TESTS,
        text_area::TESTS,
        text_input::TESTS,
        toggle::TESTS,
    ];
    // These bring a window to the front, use the clipboard, open a menu, need a permission
    // or add a screen, so they run on their own only where nobody is disturbed: where `CI` is
    // set, and the one with a screen where the variable says that macOS gives it one.
    let is_left_out = |name: &str| {
        // Where macOS has no clipboard for the process, an application cannot have one either.
        if clipboard::WITH_A_SERVER.contains(&name) && support::clipboard_of_the_tests().is_none() {
            return true;
        }
        let needs = match name {
            "an_application_of_a_user_comes_to_the_front"
            | "the_edit_menu_has_the_keys_for_the_clipboard"
            | "the_keys_of_a_menu_reach_an_application_in_front"
            | "pasted_line_breaks_become_spaces"
            | "a_pasted_text_is_plain_and_is_taken_back_at_once"
            | "another_program_can_write_a_text"
            | "a_menu_changes_while_it_is_open"
            | "a_real_menu_opens_changes_and_goes_with_its_node" => "CI",
            // It measures, which takes a while.
            "times_of_a_list" | "times_of_a_text" => "NATIVANE_MEASURE",
            "a_screen_with_two_pixels_for_a_point_has_half_points" => scale::VIRTUAL_SCREEN,
            _ => return false,
        };
        !std::env::var(needs).is_ok_and(|value| !value.is_empty())
    };
    let trials = all.into_iter().flatten().map(|(name, test)| {
        Trial::test(*name, move || {
            objc2::rc::autoreleasepool(|_| test());
            Ok(())
        })
        .with_ignored_flag(is_left_out(name))
    });
    libtest_mimic::run(&arguments, trials.collect()).exit_code()
}
