//! One file for each scenario, or for a few that belong together.

// They are tests, although they are in a library.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod answers;
mod checkbox;
mod chosen;
mod closing;
mod containers;
mod dialogs;
mod items;
mod native_host;
mod progress_bar;
mod quit;
mod resizing;
mod row;
mod rows;
mod screenshot;
mod scrolling;
mod select;
mod separator;
mod slider;
mod text;
mod text_input;
mod toggle;
mod turns;
mod visibility;
mod windows;

use crate::Scenario;

/// All scenarios.
pub static SCENARIOS: &[Scenario] = &[
    answers::ANSWERS,
    answers::WINDOW_ANSWERS,
    checkbox::CHECKBOX,
    chosen::CHOSEN,
    toggle::TOGGLE,
    select::SELECT,
    separator::SEPARATOR,
    slider::SLIDER,
    progress_bar::PROGRESS_BAR,
    closing::CLOSING,
    dialogs::DIALOGS,
    quit::QUIT,
    resizing::RESIZING,
    containers::CONTAINERS,
    items::COLUMN,
    items::ROW,
    items::SCROLL_VIEW,
    items::LABEL,
    items::BUTTON,
    items::TEXT_INPUT,
    items::CHECKBOX,
    items::TOGGLE,
    items::SELECT,
    items::SEPARATOR,
    items::SLIDER,
    items::PROGRESS_BAR,
    items::NATIVE_HOST,
    native_host::EMPTY_HOST,
    native_host::HOSTED_WIDGET,
    native_host::FOCUSED_HOST,
    row::ROW,
    rows::ROWS,
    screenshot::SCREENSHOT,
    screenshot::SCROLLED,
    scrolling::SCROLLING,
    scrolling::VIEWS,
    scrolling::KINDS,
    text::LABEL_TEXT,
    text_input::TEXT_INPUT,
    turns::DESTRUCTION,
    turns::ECHO,
    turns::FOCUS,
    turns::POSTED,
    visibility::HIDDEN_WINDOW,
    visibility::VISIBILITY,
    windows::WINDOW,
    windows::WINDOWS,
];
