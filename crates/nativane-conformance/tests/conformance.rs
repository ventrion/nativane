//! Runs the scenarios, each as one test and against an application of its own.
//! See section 9 of the architecture document.
//!
//! The backend is the one that the application under test is built with. With
//! `NATIVANE_WEB_PKG`, the directory with that application for a browser, it is
//! the web instead; `scripts/check.sh web` sets it.
//!
//! When all have passed without a screen, each property they cover is broken in
//! turn, in two ways: the backend ignores it, or only its changes. A scenario
//! that has read it must fail then.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod application;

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
    use nativane::untyped::Capability;
    use nativane_conformance::{Coverage, Driver, SCENARIOS, Scenario, differences, no_effect};

    use super::application::Launcher;

    /// How long a platform may take to draw a change, on a busy machine.
    const PATIENCE: Duration = Duration::from_secs(10);
    /// The same for a broken backend, which has no screen and shows every
    /// change before it answers.
    const SHORT_PATIENCE: Duration = Duration::ZERO;
    /// The defects, as the application under test is told them.
    const DEFECTS: [&str; 2] = ["without", "only at first"];

    struct Suite {
        launcher: Launcher,
        /// The capabilities of the backend.
        capabilities: OnceLock<Vec<String>>,
        /// What each scenario that has passed covers.
        covered: Mutex<Vec<(&'static Scenario, Coverage)>>,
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
        let mut trials = Vec::new();
        if backend == "headless" {
            for pair in suite.all_covered().properties() {
                for defect in DEFECTS {
                    let (suite, pair) = (Arc::clone(&suite), pair.clone());
                    let name = format!("{defect} {pair}");
                    let run = move || suite.break_property(defect, &pair);
                    trials.push(Trial::test(name, run));
                }
            }
            for value in suite.all_covered().values() {
                let suite = Arc::clone(&suite);
                let name = format!("without value {value}");
                trials.push(Trial::test(name, move || suite.break_value(&value)));
            }
            let suite = Arc::clone(&suite);
            let run = move || suite.break_nothing();
            trials.push(Trial::test("with_the_backend_that_can_be_broken", run));
        }
        let name = "the_scenarios_cover_the_spec";
        trials.push(Trial::test(name, move || suite.compare_coverage()));
        let trials = trials.into_iter().map(|trial| trial.with_kind(backend));
        libtest_mimic::run(&arguments, trials.collect()).exit_code()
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
            let covered = self.attempt(scenario, |mut driver| {
                if let Some(kind) = driver.unfinished() {
                    return Err(kind);
                }
                (scenario.check)(&mut driver);
                Ok(driver.finish())
            })?;
            let mut covered = match covered {
                Ok(covered) => covered,
                Err(kind) => {
                    let reason = format!("the backend has no {} yet", kind.name());
                    return Ok(Completion::ignored_with(reason));
                }
            };
            scenario.needs.iter().for_each(|c| covered.capability(*c));
            self.covered().push((scenario, covered));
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
                let application = self.launcher.start(scenario.name, None);
                let application = application.unwrap_or_else(|reason| panic!("{reason}"));
                work(Driver::new(Box::new(application), backend, PATIENCE))
            };
            catch_unwind(AssertUnwindSafe(attempt)).map_err(|_| {
                let failure = FAILURE.take();
                format!("backend {backend}, scenario {}, {failure}", scenario.name).into()
            })
        }

        /// What a scenario finds wrong with a broken backend. `Err` if it could
        /// not start, which proves nothing.
        fn find_fault(&self, scenario: &Scenario, fault: &str) -> Result<Option<String>, String> {
            let application = self.launcher.start(scenario.name, Some(fault))?;
            let backend = self.launcher.backend();
            let mut driver = Driver::new(Box::new(application), backend, SHORT_PATIENCE);
            let check = move || {
                (scenario.check)(&mut driver);
                driver.finish();
            };
            let failed = catch_unwind(AssertUnwindSafe(check)).is_err();
            Ok(failed.then(|| format!("scenario {}, {}", scenario.name, FAILURE.take())))
        }

        /// The scenarios must judge the broken backend by its defect alone.
        fn break_nothing(&self) -> Result<(), Failed> {
            let failure = self.first_to_fail("none", |_| true)?;
            failure.map_or(Ok(()), |failure| Err(failure.into()))
        }

        /// A scenario that has read this property must notice that the backend
        /// ignores it.
        fn break_property(&self, defect: &str, pair: &str) -> Result<(), Failed> {
            let fault = format!("{defect} {pair}");
            let failure = self.first_to_fail(&fault, |covered| covered.has_property(pair))?;
            let difference = match (failure, no_effect(defect, pair)) {
                (Some(_), None) | (None, Some(_)) => return Ok(()),
                (None, None) => format!(
                    "no scenario that reads {pair} fails with a backend {fault}: \
                     check an effect that it has, at first and after a change"
                ),
                (Some(failure), Some(_)) => {
                    format!("{pair} has an effect, so take it off the list NO_EFFECT: {failure}")
                }
            };
            Err(difference.into())
        }

        /// The same for one value of an enum, which has an effect unless its
        /// property has none.
        fn break_value(&self, value: &str) -> Result<(), Failed> {
            let fault = format!("without value {value}");
            let failure = self.first_to_fail(&fault, |covered| covered.has_value(value))?;
            let property = value.split('.').next().unwrap_or_default();
            let difference = match (failure, no_effect("without", property)) {
                (Some(_), None) | (None, Some(_)) => return Ok(()),
                (None, None) => format!("no scenario that reads {value} fails {fault}"),
                (Some(failure), Some(_)) => format!(
                    "{value} has an effect, so take {property} off the list NO_EFFECT: {failure}"
                ),
            };
            Err(difference.into())
        }

        /// What the first of the scenarios that `is_meant` chooses by what they
        /// cover finds wrong with the broken backend.
        fn first_to_fail(
            &self,
            fault: &str,
            is_meant: impl Fn(&Coverage) -> bool,
        ) -> Result<Option<String>, String> {
            let passed = self.covered().clone();
            let meant = passed.iter().filter(|(_, covered)| is_meant(covered));
            let mut failures = meant.map(|(scenario, _)| self.find_fault(scenario, fault));
            let first = failures.find(|failure| !matches!(failure, Ok(None)));
            first.unwrap_or(Ok(None))
        }

        fn covered(&self) -> MutexGuard<'_, Vec<(&'static Scenario, Coverage)>> {
            self.covered.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn all_covered(&self) -> Coverage {
            let mut all = Coverage::default();
            self.covered().iter().for_each(|(_, one)| all.add(one));
            all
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
            let differences = differences(
                &self.all_covered(),
                self.launcher.backend(),
                self.capabilities(),
            );
            if differences.is_empty() {
                return Ok(());
            }
            let backend = self.launcher.backend();
            let lines = differences.join("\n  ");
            Err(format!("backend {backend}, scenarios against the spec:\n  {lines}").into())
        }
    }
}
