//! One file for each scenario, or for a few that belong together.

// They are tests, although they are in a library.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod checkbox;
mod closing;
mod native_host;
mod row;
mod text_input;
mod visibility;

use crate::Scenario;

/// All scenarios.
pub static SCENARIOS: &[Scenario] = &[
    checkbox::CHECKBOX,
    closing::CLOSING,
    native_host::EMPTY_HOST,
    native_host::HOSTED_WIDGET,
    row::ROW,
    text_input::TEXT_INPUT,
    visibility::HIDDEN_WINDOW,
    visibility::VISIBILITY,
];
