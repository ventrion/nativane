//! A drawing that panics, in a program of its own, as a panic may end the process. macOS has
//! these tests in its own program, `appkit`.
#![allow(clippy::unwrap_used)]

/// With the controls of the platform.
#[cfg(all(any(target_os = "linux", windows), feature = "widget"))]
fn run_with_a_drawing_that_panics() -> Result<(), nativane::RunError> {
    use nativane::App;
    use nativane_canvas::{Pen, canvas};

    App::new("dev.nativane.Panics").run(|ui| {
        let main = ui.window().title("Fails").width(300).height(200);
        let draw = |_: &mut Pen, _: &()| panic!("the drawing has failed");
        main.child(canvas(ui, ui.state(()), draw));
    })
}

#[cfg(all(windows, feature = "widget"))]
#[test]
fn a_panic_in_a_drawing_comes_out_of_run() {
    let run = std::panic::catch_unwind(run_with_a_drawing_that_panics);
    let panic = run.expect_err("`run` has returned without the panic");
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"the drawing has failed")
    );
}

/// With GTK4 a panic in a turn ends the process, as it cannot go through GLib, and so does
/// this one, which goes on in a turn. The test runs once more, in a process that may end.
#[cfg(all(target_os = "linux", feature = "widget"))]
#[test]
fn a_panic_in_a_drawing_ends_the_process_as_one_in_a_turn_does() {
    use std::os::unix::process::ExitStatusExt;

    if std::env::var_os("NATIVANE_PANICS").is_some() {
        let _ = run_with_a_drawing_that_panics();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture"])
        .arg("a_panic_in_a_drawing_ends_the_process_as_one_in_a_turn_does")
        .env("NATIVANE_PANICS", "1")
        .env("RUST_BACKTRACE", "0")
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stderr);
    // SIGABRT.
    assert_eq!(output.status.signal(), Some(6), "{printed}");
    assert!(printed.contains("the drawing has failed"), "{printed}");
}

/// Without a screen: the panic comes out of the turns, as that of a handler does, the canvas
/// draws again, and its end is that of any other.
#[cfg(not(feature = "widget"))]
#[test]
fn a_panic_in_a_drawing_comes_out_of_a_turn_and_the_canvas_draws_again() {
    use std::cell::{Cell, RefCell};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::rc::Rc;

    use nativane::App;
    use nativane_canvas::{Pen, canvas};

    let panics = Rc::new(Cell::new(false));
    // What the canvas holds, so it tells whether that has ended.
    let drawn = Rc::new(Cell::new(0));
    let errors = Rc::new(RefCell::new(Vec::new()));
    let (mut made, log) = (None, Rc::clone(&errors));
    let (failing, count) = (Rc::clone(&panics), Rc::clone(&drawn));
    let (app, headless) = App::new("dev.nativane.Panics")
        .on_error(move |error| log.borrow_mut().push(error.to_string()))
        .start_headless(|ui| {
            let level = ui.state(1.0);
            let new = canvas(ui, level, move |_: &mut Pen, _| {
                count.set(count.get() + 1);
                assert!(!failing.get(), "the drawing has failed");
            });
            ui.window().child(new);
            made = Some(level);
        })
        .unwrap();
    let level = made.unwrap();
    headless.run().unwrap();

    panics.set(true);
    level.set(2.0);
    let run = catch_unwind(AssertUnwindSafe(|| {
        // The turn that draws, and that in which the panic goes on.
        headless.run().unwrap();
        headless.run().unwrap();
    }));
    let panic = run.expect_err("no turn has ended with the panic");
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"the drawing has failed")
    );

    panics.set(false);
    let before = drawn.get();
    level.set(3.0);
    headless.run().unwrap();
    assert!(drawn.get() > before);

    // Nothing of it is left over.
    assert_eq!(*errors.borrow(), Vec::<String>::new());
    drop((app, headless));
    assert_eq!(Rc::strong_count(&drawn), 1);
}
