//! An application whose main loop is never idle, as GTK's is while a layout never settles:
//! the inspection still answers, and what other threads send arrives. GTK runs on the main
//! thread only, so this is a program of its own, which starts itself as the application.

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[allow(clippy::unwrap_used)]
fn main() {
    match std::env::var_os(test::APPLICATION) {
        Some(_) => test::application(),
        None => test::a_loop_that_is_never_idle_still_answers(),
    }
}

#[cfg(not(all(target_os = "linux", feature = "gtk")))]
fn main() {}

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[allow(clippy::unwrap_used)]
mod test {
    use std::path::Path;
    use std::process::{Child, Command, Output};
    use std::thread;
    use std::time::{Duration, Instant};

    use nativane::App;
    use nativane::gtk::gtk4::{gdk, glib};

    /// Set in the program that is the application.
    pub const APPLICATION: &str = "NATIVANE_TEST_NEVER_IDLE";

    pub fn application() {
        let running = App::new("dev.nativane.NeverIdle").run(|ui| {
            let said = ui.state(String::from("nothing"));
            let clicks = ui.state(0);
            let sender = ui.sender(move |words: &'static str| said.set(words.to_owned()));
            let column = ui
                .column()
                .child(ui.label().id("said").text(said))
                .child(
                    ui.button()
                        .id("count")
                        .text("Count")
                        .on_click(move || clicks.set(clicks.get() + 1)),
                )
                .child(
                    ui.label()
                        .id("clicks")
                        .text(clicks.map(|clicks| clicks.to_string())),
                );
            ui.window().id("main").title("Never idle").child(column);
            // A source that is always ready, before which only what has a higher priority
            // comes.
            let priority = glib::Priority::from(i32::try_from(gdk::PRIORITY_REDRAW).unwrap());
            glib::idle_add_local_full(priority, || glib::ControlFlow::Continue);
            thread::spawn(move || sender.send("from a thread").unwrap());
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

    pub fn a_loop_that_is_never_idle_still_answers() {
        let place = tempfile::tempdir().unwrap();
        let this = std::env::current_exe().unwrap();
        let mut program = Command::new(&this);
        program
            .env(APPLICATION, "1")
            .env("NATIVANE_INSPECT", "1")
            .env("XDG_RUNTIME_DIR", place.path());
        let mut program = Running(program.spawn().unwrap());
        // Built before this test, by cargo build -p nativane-cli.
        let nativane = this.ancestors().nth(2).unwrap().join("nativane");
        let run = |words: &[&str]| nativane_says(&nativane, place.path(), words);
        let shows = |node: &str, value: &str| {
            let output = run(&["node", node]);
            let said = String::from_utf8_lossy(&output.stdout).into_owned();
            output.status.success() && said.contains(value)
        };

        let deadline = Instant::now() + Duration::from_secs(20);
        while !shows("said", "from a thread") {
            assert!(program.0.try_wait().unwrap().is_none(), "it has ended");
            assert!(Instant::now() < deadline, "what was sent does not arrive");
        }
        let click = run(&["click", "count"]);
        assert!(click.status.success(), "{click:?}");
        assert!(shows("clicks", "1"), "the click has not arrived");
    }

    fn nativane_says(nativane: &Path, place: &Path, words: &[&str]) -> Output {
        let mut command = Command::new(nativane);
        command.args(words).env("XDG_RUNTIME_DIR", place);
        command.output().unwrap()
    }
}
