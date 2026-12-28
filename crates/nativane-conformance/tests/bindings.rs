//! Tests a binding from outside: it starts a program that was written with it,
//! once for each scenario, and checks it through the inspection. See section 9
//! of the architecture document. What a program has to do says
//! `src/bin/nativane-binding/main.rs`, the program in Rust.
//!
//! The program is that one, or with the variable `NATIVANE_BINDING` any other:
//! its command line, split at white space. The process that is started has to be
//! the one that runs the application, so a script ends with `exec`. The backend
//! has to be that of this test: GTK4 or Win32 with the default features, and
//! without a screen with `headless`.
//!
//! With `NATIVANE_BINDING_WITHOUT_LINES=1` an error need not tell the line of
//! its call, for a language that cannot.
//!
//! When all have passed without a screen and the program is that in Rust, the
//! interface `every` is broken in each way that the program offers, and the
//! check of it must fail then.
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[allow(dead_code)] // The pages of a browser are for the other test.
mod application;
mod binding_checks;

fn main() -> std::process::ExitCode {
    suite::main()
}

mod suite {
    use std::cell::RefCell;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::process::ExitCode;
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
    use std::time::Duration;

    use libtest_mimic::{Arguments, Completion, Failed, Trial};
    use nativane::untyped::{PropertyId, WidgetKind};
    use nativane_conformance::{Coverage, Driver, differences};

    use super::application::{Launcher, run_to_end};
    use super::binding_checks::{Check, SCENARIOS, Scenario, every};

    /// How long a platform may take to draw a change, on a busy machine.
    const PATIENCE: Duration = Duration::from_secs(10);
    /// The same for a broken program, which has no screen and shows every change
    /// before it answers.
    const SHORT_PATIENCE: Duration = Duration::ZERO;

    struct Suite {
        /// The command line of the program under test.
        program: Vec<String>,
        /// Whether that is the program in Rust.
        is_rust: bool,
        launcher: Launcher,
        /// The capabilities of the backend.
        capabilities: OnceLock<Vec<String>>,
        /// What the scenarios that have passed cover.
        covered: Mutex<Coverage>,
    }

    thread_local! {
        /// The last panic of this thread, with its place.
        static FAILURE: RefCell<String> = const { RefCell::new(String::new()) };
    }

    pub fn main() -> ExitCode {
        std::panic::set_hook(Box::new(|info| {
            let message = info.payload_as_str().unwrap_or("a panic without a text");
            let place = info.location().map(ToString::to_string);
            let failure = format!("{}:\n{message}", place.unwrap_or_default());
            FAILURE.with_borrow_mut(|last| *last = failure);
        }));
        let arguments = Arguments::from_args();
        let given = std::env::var("NATIVANE_BINDING").unwrap_or_default();
        let mut program: Vec<String> = given.split_whitespace().map(Into::into).collect();
        let is_rust = program.is_empty();
        if is_rust {
            program.push(env!("CARGO_BIN_EXE_nativane-binding").into());
        }
        let suite = Arc::new(Suite {
            launcher: Launcher::Programs(program.clone()),
            program,
            is_rust,
            capabilities: OnceLock::new(),
            covered: Mutex::default(),
        });
        let backend = suite.launcher.backend();
        let trials = SCENARIOS.iter().map(|scenario| {
            let suite = Arc::clone(&suite);
            let run = move || suite.run(scenario);
            Trial::ignorable_test(scenario.name, run).with_kind(backend)
        });
        let conclusion = libtest_mimic::run(&arguments, trials.collect());

        // Only the whole suite covers the whole spec.
        let is_whole = arguments.filter.is_none() && arguments.skip.is_empty();
        if !is_whole || arguments.list || arguments.ignored || conclusion.has_failed() {
            return conclusion.exit_code();
        }
        let mut trials = Vec::new();
        if suite.is_rust && backend == "headless" {
            for fault in every::faults() {
                let suite = Arc::clone(&suite);
                let name = format!("broken: {fault}");
                trials.push(Trial::test(name, move || suite.break_every(&fault)));
            }
        }
        let coverage = move || suite.compare_coverage();
        trials.push(Trial::test("the_binding_covers_the_spec", coverage));
        let trials = trials.into_iter().map(|trial| trial.with_kind(backend));
        libtest_mimic::run(&arguments, trials.collect()).exit_code()
    }

    /// Whether an entry of the spec is only of a Table and its columns. `every` leaves
    /// them out: nothing in them can be operated without records, which the programs of
    /// the other languages do not have yet.
    fn needs_records(entry: &str) -> bool {
        let is_part = |kind: &WidgetKind| {
            let is_around = |other: &WidgetKind| other.only_in() == Some(*kind);
            kind.only_in().is_some() || WidgetKind::ALL.iter().any(is_around)
        };
        let is_of = |kind: &WidgetKind| entry.contains(&format!(" {}.", kind.name()));
        let (parts, others): (Vec<&WidgetKind>, Vec<&WidgetKind>) =
            WidgetKind::ALL.iter().partition(|k| is_part(k));
        let is_shared =
            |property: &PropertyId| others.iter().any(|k| k.properties().contains(property));
        let properties = parts.iter().flat_map(|kind| kind.properties());
        let is_value = properties
            .filter(|property| !is_shared(property))
            .any(|property| entry.starts_with(&format!("value {}.", property.name())));
        is_value || parts.into_iter().any(is_of)
    }

    impl Suite {
        fn run(&self, scenario: &'static Scenario) -> Result<Completion, Failed> {
            if self.is_rust && !scenario.in_rust {
                return Ok(Completion::ignored_with("a handler in Rust cannot fail"));
            }
            // Asked before the program starts, as its interface may not even be
            // possible without them.
            let missing = scenario.needs.iter().find(|needed| {
                let has = self.capabilities();
                !has.iter().any(|name| name == needed.name())
            });
            if let Some(capability) = missing {
                let reason = format!("the backend has no {}", capability.name());
                return Ok(Completion::ignored_with(reason));
            }
            let backend = self.launcher.backend();
            let fail = |reason: String| -> Failed {
                format!("backend {backend}, scenario {}, {reason}", scenario.name).into()
            };
            match scenario.check {
                Check::Application(check) => {
                    let covered = self
                        .attempt(scenario.name, |mut driver| {
                            // `every` has all kinds, and leaves out what it cannot do.
                            if scenario.name != "every"
                                && let Some(kind) = driver.unfinished()
                            {
                                return Err(kind);
                            }
                            check(&mut driver);
                            Ok(driver.finish())
                        })
                        .map_err(fail)?;
                    match covered {
                        Ok(covered) => self.covered().add(&covered),
                        Err(kind) => {
                            let reason = format!("the backend has no {} yet", kind.name());
                            return Ok(Completion::ignored_with(reason));
                        }
                    }
                }
                Check::Failure(check) => {
                    let (status, printed) =
                        run_to_end(&self.program, scenario.name).map_err(fail)?;
                    let checked = catch_unwind(AssertUnwindSafe(|| check(status, &printed)));
                    checked.map_err(|_| {
                        let failure = FAILURE.take();
                        fail(format!(
                            "{failure}\nthe program has ended with {status} and printed:\n{printed}"
                        ))
                    })?;
                }
            }
            Ok(Completion::Completed)
        }

        /// Starts a scenario and works with it. A panic becomes a failure.
        fn attempt<T>(&self, name: &str, work: impl FnOnce(Driver) -> T) -> Result<T, String> {
            let backend = self.launcher.backend();
            let attempt = || {
                let application = self.launcher.start(name, None);
                let application = application.unwrap_or_else(|reason| panic!("{reason}"));
                let mut driver = Driver::new(Box::new(application), backend, PATIENCE);
                // How an interface looks is for the other suite.
                driver.ignore_issues();
                work(driver)
            };
            catch_unwind(AssertUnwindSafe(attempt)).map_err(|_| FAILURE.take())
        }

        /// The check of `every` must notice that the program is broken in this
        /// way.
        fn break_every(&self, fault: &str) -> Result<(), Failed> {
            let application = self.launcher.start("every", Some(fault))?;
            let backend = self.launcher.backend();
            let mut driver = Driver::new(Box::new(application), backend, SHORT_PATIENCE);
            driver.ignore_issues();
            let check = move || {
                every::check(&mut driver);
                driver.finish();
            };
            match catch_unwind(AssertUnwindSafe(check)) {
                Err(_) => Ok(()),
                Ok(()) => Err(format!("the suite does not notice `{fault}`").into()),
            }
        }

        /// Starts a scenario that needs none, to ask it.
        fn capabilities(&self) -> &[String] {
            self.capabilities.get_or_init(|| {
                let asked = self.attempt("signals", |driver| driver.capabilities().to_vec());
                asked.unwrap_or_else(|failure| panic!("{failure}"))
            })
        }

        /// Every property, event and value of an enum of the spec. Actions and
        /// capabilities are those of the backend, which the other suite covers.
        fn compare_coverage(&self) -> Result<(), Failed> {
            let mut differences = differences(
                &self.covered(),
                self.launcher.backend(),
                self.capabilities(),
            );
            differences.retain(|d| !d.starts_with("action ") && !d.starts_with("capability "));
            differences.retain(|d| !needs_records(d));
            if differences.is_empty() {
                return Ok(());
            }
            let lines = differences.join("\n  ");
            Err(format!("the program against the spec:\n  {lines}").into())
        }

        fn covered(&self) -> MutexGuard<'_, Coverage> {
            self.covered.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }
}
