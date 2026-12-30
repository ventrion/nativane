//! The conformance suite: section 9 of the architecture document.
//!
//! A [`Scenario`] is one interface and one check of it. The interface is built
//! with the crate `nativane` in the application under test, which is the program
//! of this crate. The check runs outside that application, in the test
//! `conformance`, and has nothing but a [`Driver`], which reaches the
//! application through the inspection. So neither knows the backend.
//!
//! To add a scenario, write a file like the others in `src/scenarios/`, or one
//! more in one of them, and add it to [`SCENARIOS`]. Next to the value of each
//! property, check an effect that it has, at first and after a change.

mod coverage;
mod driver;
mod log;
mod scenarios;
mod widget;

pub use coverage::{Coverage, differences, enum_values, is_unfinished, no_effect};
pub use driver::{CallError, Driver, Layout, Transport};
pub use log::Log;
pub use scenarios::SCENARIOS;

use nativane::Ui;
use nativane::untyped::Capability;

/// One interface and one check of it.
pub struct Scenario {
    /// By which the application is told what to build.
    pub name: &'static str,
    /// The capabilities without which the scenario makes no sense. The only
    /// reason not to run it.
    pub needs: &'static [Capability],
    /// Builds the interface.
    pub build: fn(Ui),
    /// Operates the interface and compares what the inspection reports. It
    /// panics at the first difference.
    pub check: fn(&mut Driver),
}

/// The scenario with this name.
pub fn scenario(name: &str) -> Option<&'static Scenario> {
    SCENARIOS.iter().find(|scenario| scenario.name == name)
}
