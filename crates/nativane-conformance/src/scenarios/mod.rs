//! One file for each scenario, or for a few that belong together.

// They are tests, although they are in a library.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod answers;
mod checkbox;
mod chosen;
mod clipboard;
mod closing;
mod containers;
mod dialogs;
mod files;
mod grid;
mod image;
mod items;
mod list;
mod menus;
mod messages;
mod names;
mod native_host;
mod progress_bar;
mod quit;
mod radio_group;
mod resizing;
mod row;
mod rows;
mod screenshot;
mod scrolling;
mod select;
mod separator;
mod slider;
mod table;
mod tabs;
mod text;
mod text_area;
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
    chosen::CHOSEN_TEXT,
    chosen::CHOSEN_ROWS,
    toggle::TOGGLE,
    menus::MENUS,
    menus::MENUS_ANYWHERE,
    menus::MENUS_CHANGING,
    menus::CONTEXT_MENUS,
    menus::CONTEXT_MENUS_ANYWHERE,
    select::SELECT,
    radio_group::RADIO_GROUP,
    tabs::TABS,
    separator::SEPARATOR,
    slider::SLIDER,
    table::TABLE,
    table::TABLE_SELECTION,
    table::TABLE_COLUMNS,
    table::TABLE_LARGE,
    table::TABLE_FAILING,
    table::TABLE_REST,
    image::IMAGE,
    progress_bar::PROGRESS_BAR,
    closing::CLOSING,
    dialogs::DIALOGS,
    dialogs::DIALOG_SCROLLING,
    dialogs::DIALOG_TABLE,
    messages::MESSAGES,
    files::FILES,
    files::FILES_OR_NOT,
    clipboard::CLIPBOARD,
    quit::QUIT,
    resizing::RESIZING,
    containers::CONTAINERS,
    items::COLUMN,
    items::ROW,
    items::GRID,
    items::SCROLL_VIEW,
    grid::GRID,
    items::LABEL,
    items::BUTTON,
    items::TEXT_INPUT,
    items::TEXT_AREA,
    items::CHECKBOX,
    items::TOGGLE,
    items::SELECT,
    items::RADIO_GROUP,
    items::TABS,
    table::TABLE_ITEMS,
    items::SEPARATOR,
    items::SLIDER,
    items::PROGRESS_BAR,
    items::IMAGE,
    items::NATIVE_HOST,
    native_host::EMPTY_HOST,
    native_host::HOSTED_WIDGET,
    native_host::FOCUSED_HOST,
    native_host::TOLD_HOST,
    native_host::INPUT_FOR_HOST,
    row::ROW,
    rows::ROWS,
    screenshot::SCREENSHOT,
    screenshot::SCROLLED,
    list::LIST,
    list::LIST_ITEMS,
    list::LIST_HEIGHT,
    list::LIST_LARGE,
    list::LIST_DIALOG,
    list::LIST_REST,
    list::LIST_MENUS,
    scrolling::SCROLLING,
    scrolling::VIEWS,
    scrolling::KINDS,
    scrolling::NESTED,
    text::LABEL_TEXT,
    text::HEADINGS,
    names::NAMES,
    text_input::TEXT_INPUT,
    text_area::TEXT_AREA,
    turns::DESTRUCTION,
    turns::ECHO,
    turns::FOCUS,
    turns::POSTED,
    visibility::HIDDEN_WINDOW,
    visibility::VISIBILITY,
    windows::WINDOW,
    windows::WINDOWS,
];
