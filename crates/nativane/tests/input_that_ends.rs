//! A widget whose handler panics when it gets the input of an agent, which ends the program
//! as with a real mouse. The command `nativane` has to say which action has done it. GTK runs
//! on the main thread only, so this is a program of its own, which starts itself as the
//! application.

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[allow(clippy::unwrap_used)]
fn main() {
    match std::env::var(test::PANICS_IN) {
        Ok(panics_in) => test::application(&panics_in),
        Err(_) => {
            test::the_action_that_has_ended_the_program_is_named("widget", "drag");
            test::the_action_that_has_ended_the_program_is_named("interface", "press");
        }
    }
}

#[cfg(not(all(target_os = "linux", feature = "gtk")))]
fn main() {}

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[allow(clippy::unwrap_used)]
mod test {
    use std::path::Path;
    use std::process::{Child, Command, Output, Stdio};
    use std::time::{Duration, Instant};

    use nativane::App;
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::prelude::*;
    use nativane::gtk::gtk4::{DrawingArea, GestureClick, GestureDrag};

    /// Which handler of the application panics.
    pub const PANICS_IN: &str = "NATIVANE_TEST_PANICS_IN";

    /// A control that is right for a click, and for whoever asks the application.
    pub fn application(panics_in: &str) {
        let is_in_widget = panics_in == "widget";
        let running = App::new("dev.nativane.InputThatEnds").run(move |ui| {
            let level = ui.state(0);
            let area = DrawingArea::new();
            let click = GestureClick::new();
            click.connect_pressed(move |_, _, _, _| level.set(level.get() + 1));
            area.add_controller(click);
            let drag = GestureDrag::new();
            drag.connect_drag_update(move |_, _, _| {
                assert!(!is_in_widget, "the handler of the widget");
            });
            area.add_controller(drag);
            let host = ui.native_host().id("level").accessible_label("Level");
            let host = host.width(200).height(40).content(&area);
            let host = host.follow(level, move |level| {
                assert!(is_in_widget || *level == 0, "the handler of the interface");
            });
            ui.window().id("main").title("Level").child(host);
        });
        running.unwrap();
    }

    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn the_action_that_has_ended_the_program_is_named(panics_in: &str, ends: &str) {
        let place = tempfile::tempdir().unwrap();
        let this = std::env::current_exe().unwrap();
        let mut program = Command::new(&this);
        program
            .env(PANICS_IN, panics_in)
            .env("NATIVANE_INSPECT", "1")
            .env("XDG_RUNTIME_DIR", place.path())
            .stderr(Stdio::piped());
        let mut program = Running(program.spawn().unwrap());
        // Built before this test, by cargo build -p nativane-cli.
        let nativane = this.ancestors().nth(2).unwrap().join("nativane");
        let run = |words: &[&str]| nativane_says(&nativane, place.path(), words);

        let deadline = Instant::now() + Duration::from_secs(30);
        while !run(&["hover", "level", "10,10"]).status.success() {
            assert!(program.0.try_wait().unwrap().is_none(), "it has ended");
            assert!(Instant::now() < deadline, "it does not answer");
        }
        if panics_in == "widget" {
            let press = run(&["press", "level", "10,10"]);
            assert!(press.status.success(), "{press:?}");
        }
        let places = match ends {
            "drag" => &["10,10", "90,10"][..],
            _ => &["10,10"],
        };
        let output = run(&[&[ends, "level"], places].concat());
        assert_eq!(output.status.code(), Some(3), "{output:?}");
        let said = String::from_utf8(output.stderr).unwrap();
        assert!(said.contains(&format!("{ends} on level: ")), "{said}");
        assert!(said.contains("it may have ended"), "{said}");
        // By the handler, and by nothing else.
        let status = program.0.wait().unwrap();
        assert!(!status.success(), "{status}");
        let mut last_words = String::new();
        let stderr = program.0.stderr.take().unwrap();
        std::io::Read::read_to_string(&mut { stderr }, &mut last_words).unwrap();
        let handler = format!("the handler of the {panics_in}");
        assert!(last_words.contains(&handler), "{last_words}");
    }

    fn nativane_says(nativane: &Path, place: &Path, words: &[&str]) -> Output {
        let mut command = Command::new(nativane);
        command.args(words).env("XDG_RUNTIME_DIR", place);
        command.output().unwrap()
    }
}
