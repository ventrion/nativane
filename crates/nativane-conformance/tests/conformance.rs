//! Runs the scenarios, each as one test and against an application of its own.
//! See section 9 of the architecture document.
//!
//! The backend is the one that the application under test is built with. With
//! `NATIVANE_WEB_PKG`, the directory with that application for a browser, it is
//! the web instead; `scripts/check.sh web` sets it.
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[cfg(unix)]
mod application;

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    suite::main()
}

/// The inspection has no transport there yet.
#[cfg(not(unix))]
fn main() -> std::process::ExitCode {
    eprintln!("the conformance suite cannot reach an application on this platform yet");
    std::process::ExitCode::FAILURE
}

#[cfg(unix)]
mod suite {
    use std::cell::RefCell;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::process::ExitCode;
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};

    use libtest_mimic::{Arguments, Completion, Failed, Trial};
    use nativane::untyped::Capability;
    use nativane_conformance::{Coverage, Driver, SCENARIOS, Scenario, differences};

    use super::application::Launcher;

    struct Suite {
        launcher: Launcher,
        /// The capabilities of the backend.
        capabilities: OnceLock<Vec<String>>,
        covered: Mutex<Coverage>,
    }

    pub fn main() -> ExitCode {
        std::panic::set_hook(Box::new(|info| {
            let message = info.payload_as_str().unwrap_or("a panic without a text");
            let place = info.location().map(ToString::to_string);
            let failure = format!("{}:\n{message}", place.unwrap_or_default());
            FAILURE.with_borrow_mut(|last| *last = failure);
        }));
        let arguments = Arguments::from_args();
        let suite = Arc::new(Suite {
            launcher: Launcher::new(),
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
        let coverage = move || suite.compare_coverage();
        let trial = Trial::test("the_scenarios_cover_the_spec", coverage).with_kind(backend);
        libtest_mimic::run(&arguments, vec![trial]).exit_code()
    }

    thread_local! {
        /// The last panic of this thread, with its place.
        static FAILURE: RefCell<String> = const { RefCell::new(String::new()) };
    }

    impl Suite {
        fn run(&self, scenario: &'static Scenario) -> Result<Completion, Failed> {
            // Asked before the scenario starts, as its interface may not even
            // be possible without them.
            let missing = scenario.needs.iter().find(|needed| !self.has(**needed));
            if let Some(capability) = missing {
                let reason = format!("the backend has no {}", capability.name());
                return Ok(Completion::ignored_with(reason));
            }
            let mut covered = self.attempt(scenario, |mut driver| {
                (scenario.check)(&mut driver);
                driver.finish()
            })?;
            scenario.needs.iter().for_each(|c| covered.capability(*c));
            let mut all = self.covered.lock().unwrap_or_else(PoisonError::into_inner);
            all.add(covered);
            Ok(Completion::Completed)
        }

        /// Starts a scenario and works with it. A panic becomes a failure that
        /// names the backend and the scenario.
        fn attempt<T>(
            &self,
            scenario: &Scenario,
            work: impl FnOnce(Driver) -> T,
        ) -> Result<T, Failed> {
            let backend = self.launcher.backend();
            let attempt = || {
                let application = self.launcher.start(scenario.name);
                let application = application.unwrap_or_else(|reason| panic!("{reason}"));
                work(Driver::new(Box::new(application), backend))
            };
            catch_unwind(AssertUnwindSafe(attempt)).map_err(|_| {
                let failure = FAILURE.take();
                format!("backend {backend}, scenario {}, {failure}", scenario.name).into()
            })
        }

        fn has(&self, capability: Capability) -> bool {
            let capabilities = self.capabilities();
            capabilities.iter().any(|name| name == capability.name())
        }

        /// Starts a scenario that needs none, to ask it.
        fn capabilities(&self) -> &[String] {
            self.capabilities.get_or_init(|| {
                let mut scenarios = SCENARIOS.iter();
                let plain = scenarios.find(|scenario| scenario.needs.is_empty());
                let plain = plain.expect("a scenario that needs no capability");
                let asked = self.attempt(plain, |driver| driver.capabilities().to_vec());
                asked.unwrap_or_else(|failed| panic!("{}", failed.message().unwrap_or_default()))
            })
        }

        fn compare_coverage(&self) -> Result<(), Failed> {
            let covered = self.covered.lock().unwrap_or_else(PoisonError::into_inner);
            let differences = differences(&covered, self.capabilities());
            if differences.is_empty() {
                return Ok(());
            }
            let backend = self.launcher.backend();
            let lines = differences.join("\n  ");
            Err(format!("backend {backend}, scenarios against the spec:\n  {lines}").into())
        }
    }
}
