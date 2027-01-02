//! The control of each kind: how it is made, how its properties are written, what
//! the user has changed in it and what it measures.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;

use nativane_core::{
    BackendError, MeasureRequest, PropertyId, Scale as Steps, ScrollAxis, Size, Strings, TextStyle,
    Value, WidgetKind, progress_shown,
};
use windows::Win32::Foundation::HWND;

use crate::scale::Scale;
use crate::sys::{self, Area, Font, FontKey, Names, Numbers, Sort, Styles, Theme};

/// What a control is to show, apart from its place and what the user can edit.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub text: String,
    pub placeholder: String,
    pub wraps: bool,
    /// Of a Label.
    pub style: TextStyle,
    /// Of a Button.
    pub is_primary: bool,
    /// Of a Separator: its container puts it upright.
    pub is_upright: bool,
    pub is_enabled: bool,
    /// Of a Slider or a ProgressBar.
    pub range: Range,
    /// Of a ScrollView.
    pub axis: ScrollAxis,
    pub label: String,
    pub description: String,
    /// Of a Select.
    pub options: Strings,
}

impl Look {
    /// The place of this option of a Select, if it has it.
    pub fn option(&self, value: &Value) -> Option<usize> {
        match value {
            Value::String(value) => self.options.iter().position(|option| option == value),
            _ => None,
        }
    }
}

/// The numbers of a Slider or a ProgressBar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Range {
    pub number: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
    pub indeterminate: bool,
}

/// The positions of the trackbar of a Slider whose steps cannot be counted.
const FINE_POSITIONS: u32 = 10_000;

/// The numbers of a node that none were set for: those of the properties.
impl Default for Range {
    fn default() -> Range {
        let number = |property: PropertyId| match property.default_value() {
            Value::F64(number) => number,
            _ => 0.0,
        };
        Range {
            number: number(PropertyId::Number),
            minimum: number(PropertyId::Minimum),
            maximum: number(PropertyId::Maximum),
            step: number(PropertyId::Step),
            indeterminate: false,
        }
    }
}

impl Range {
    pub fn steps(&self) -> Steps {
        Steps::new(self.minimum, self.maximum, self.step)
    }

    /// What a Slider shows.
    pub fn shown(&self) -> f64 {
        self.steps().shown(self.number)
    }

    /// The positions of the trackbar of a Slider above its first: one for each
    /// step where the steps can be counted.
    pub fn positions(&self) -> u32 {
        self.steps().count().unwrap_or(FINE_POSITIONS)
    }

    /// Where the trackbar is for a value.
    pub fn position(&self, value: f64) -> u32 {
        (self.steps().fraction(value) * f64::from(self.positions())).round() as u32
    }

    /// The value at a position that the user has moved the trackbar to.
    pub fn at(&self, position: u32) -> f64 {
        let fraction = f64::from(position) / f64::from(self.positions().max(1));
        self.steps().at(fraction)
    }

    /// What a Slider tells of itself.
    fn numbers(&self) -> Numbers {
        let steps = self.steps();
        let (minimum, maximum) = steps.limits();
        let arrow = steps.arrow();
        Numbers {
            value: self.shown(),
            minimum,
            maximum,
            arrow,
            page: (maximum / 10.0 - minimum / 10.0).max(arrow),
        }
    }

    /// What an arrow and a page move the trackbar by, for the mouse.
    fn strides(&self) -> (u32, u32) {
        let positions = self.positions();
        let line = match self.steps().count() {
            Some(_) => 1,
            None => {
                let range = self.steps().limits().1 / 2.0 - self.minimum / 2.0;
                let part = self.steps().arrow() / 2.0 / range;
                (part * f64::from(positions)).round().max(1.0) as u32
            }
        };
        (line, (positions / 10).max(line))
    }
}

/// A control as it is.
#[derive(Clone, Debug)]
pub(crate) struct Control {
    pub handle: HWND,
    /// The window it is in, or the control of a ScrollView.
    pub inside: HWND,
    /// The window around a row, if it was made in one. Some controls tell the window that
    /// they were made in what the user does, also when they are in another since.
    pub made_in_row: Option<HWND>,
    /// The scale of its font.
    pub dpi: u32,
    /// In that window, or in what the ScrollView, the page or the row shows. `origin` is
    /// where its group begins there, if it is in one.
    pub place: Area,
    pub origin: (i32, i32),
    /// Where it is in the content of a ScrollView, whatever that shows of it.
    pub in_content: Area,
    /// Whether it is out of view in a ScrollView, and so only somewhere there.
    pub is_beyond: bool,
    pub is_visible: bool,
    /// Of a ProgressBar that runs: its timer is going.
    pub runs: bool,
    pub look: Look,
}

/// The space beside the text of a Button, in logical pixels. The control itself
/// leaves next to none.
const BUTTON_MARGIN: f64 = 8.0;

/// The least natural size of a Button, in logical pixels, from the guidelines for
/// the layout of dialogs.
const BUTTON_SIZE: (f64, f64) = (75.0, 23.0);

/// The box of a Checkbox in a contrast theme, in logical pixels.
const BOX_SIZE: f64 = 13.0;

/// Between the buttons of a RadioGroup, in logical pixels: 4 dialog units, as
/// between related controls.
const RADIO_GAP: f64 = 7.0;

/// The thickness of the line that Windows etches, in physical pixels at every
/// scale.
const LINE: i32 = 2;

/// The natural width of a TextInput or a TextArea, in logical pixels, whatever is in it.
const INPUT_WIDTH: f64 = 160.0;

/// What a TextInput has above and below its line in all, in logical pixels, so
/// that it is as high as a Button.
const INPUT_SPACE: f64 = 4.0;

/// The natural height of a Slider, in logical pixels, and the length of its
/// thumb.
const SLIDER_HEIGHT: f64 = 23.0;
const THUMB_LENGTH: f64 = 20.0;

/// The natural height of a ProgressBar, in logical pixels, from the guidelines
/// for the layout of dialogs.
const PROGRESS_HEIGHT: f64 = 15.0;

/// The height that the control of a Slider or a ProgressBar has at most, in
/// logical pixels. In a higher frame it is in the middle.
pub(crate) fn centered_height(kind: WidgetKind) -> Option<f64> {
    match kind {
        WidgetKind::Slider => Some(SLIDER_HEIGHT),
        WidgetKind::ProgressBar => Some(PROGRESS_HEIGHT),
        _ => None,
    }
}

/// Writes the numbers of a Slider into its trackbar.
fn show_slider(handle: HWND, range: &Range, names: &Names) {
    let (line, page) = range.strides();
    sys::set_positions(handle, range.positions(), line, page);
    show_position(handle, range, names);
}

/// Puts the thumb of a Slider where its value is, and has that read out.
pub(crate) fn show_position(handle: HWND, range: &Range, names: &Names) {
    let shown = range.shown();
    sys::set_position(handle, range.position(shown));
    names.set_numbers(handle, range.numbers());
}

/// Writes the numbers of a ProgressBar into its control.
fn show_progress(handle: HWND, range: &Range) {
    let position = (!range.indeterminate).then(|| {
        let part = progress_shown(range.number, range.maximum);
        (part * f64::from(sys::PROGRESS_STEPS)).round() as u32
    });
    sys::set_progress(handle, position);
}

/// The font of a scale.
pub(crate) struct FontSet {
    pub key: FontKey,
    pub font: Font,
    /// That of the question in a Message.
    pub title: Font,
    /// Those of a Label that is a heading and of one that is a title.
    headings: [Font; 2],
    pub line_height: i32,
    /// What Windows has said of short texts, as many controls have the same one, and the
    /// core asks for each more than once.
    sizes: RefCell<HashMap<(Asked, String), (i32, i32)>>,
}

/// What a size was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Asked {
    Button,
    Checkbox,
    /// The size of a text that is broken at this width, if there is one.
    Label(TextStyle, Option<i32>),
}

impl FontSet {
    pub fn new(key: FontKey) -> FontSet {
        let font = Font::new(&key);
        FontSet {
            key,
            title: Font::new(&key.larger()),
            headings: [key, key.larger()].map(|key| Font::new(&key.semibold())),
            line_height: sys::line_height(&font),
            font,
            sizes: RefCell::default(),
        }
    }

    /// That of a control which looks like this.
    pub fn of(&self, look: &Look) -> &Font {
        match look.style {
            TextStyle::Body => &self.font,
            TextStyle::Heading => &self.headings[0],
            TextStyle::Title => &self.headings[1],
        }
    }

    /// The answer to a question that was asked before, or that of `measure`.
    fn size(&self, asked: Asked, text: &str, measure: impl FnOnce() -> (i32, i32)) -> (i32, i32) {
        /// So many as a List with a full screen of rows can have use for.
        const MOST: usize = 2_000;
        /// Those of the controls in a row are short. A long one is not kept, as one that
        /// wraps is asked for with each width that its window has while it is resized.
        const LONGEST: usize = 256;
        if text.len() > LONGEST {
            return measure();
        }
        let key = (asked, text.to_owned());
        if let Some(size) = self.sizes.borrow().get(&key) {
            return *size;
        }
        let size = measure();
        let mut sizes = self.sizes.borrow_mut();
        if sizes.len() >= MOST {
            sizes.clear();
        }
        sizes.insert(key, size);
        size
    }

    /// The controls have another look.
    pub fn forget_sizes(&self) {
        self.sizes.borrow_mut().clear();
    }
}

/// What the control of a kind is, if it has one.
pub(crate) fn sort(kind: WidgetKind, wraps: bool) -> Option<Sort> {
    match kind {
        WidgetKind::Label => Some(Sort::Label { wraps }),
        WidgetKind::Button => Some(Sort::Button),
        WidgetKind::Checkbox => Some(Sort::Checkbox),
        WidgetKind::Toggle => Some(Sort::Toggle),
        WidgetKind::Separator => Some(Sort::Separator),
        WidgetKind::Slider => Some(Sort::Slider),
        WidgetKind::ProgressBar => Some(Sort::ProgressBar),
        WidgetKind::TextInput => Some(Sort::TextInput),
        WidgetKind::TextArea => Some(Sort::TextArea { wraps }),
        WidgetKind::Select => Some(Sort::Select),
        WidgetKind::NativeHost => Some(Sort::Host),
        WidgetKind::ScrollView => Some(Sort::View),
        WidgetKind::Table => Some(Sort::Table),
        WidgetKind::Tabs => Some(Sort::Tabs),
        WidgetKind::Tab => Some(Sort::Page),
        // Its heading is a part of the control of the Table.
        WidgetKind::TableColumn => None,
        WidgetKind::List => Some(Sort::List),
        WidgetKind::RadioGroup => Some(Sort::Group),
        // The backend lays out what is in its window.
        WidgetKind::Message => None,
        // Windows makes them, see `crate::files`.
        WidgetKind::OpenDialog | WidgetKind::SaveDialog => None,
        // They are entries in the menu of the window, see `crate::menu`.
        WidgetKind::Menu | WidgetKind::MenuItem => None,
        WidgetKind::Image => Some(Sort::Image),
        WidgetKind::Window
        | WidgetKind::Dialog
        | WidgetKind::Column
        | WidgetKind::Row
        | WidgetKind::Grid => None,
    }
}

/// What the user can edit in a new control.
pub(crate) fn first_content(kind: WidgetKind) -> Option<Value> {
    match kind {
        WidgetKind::TextInput
        | WidgetKind::TextArea
        | WidgetKind::Select
        | WidgetKind::RadioGroup => Some(Value::String(String::new())),
        WidgetKind::Checkbox | WidgetKind::Toggle => Some(Value::Bool(false)),
        _ => None,
    }
}

/// What the user can edit, as the control has it. `None` too for a text that ends
/// at the caret with the first half of a character: Windows gives a text control
/// each half as a letter of its own, and the other follows.
pub(crate) fn content(kind: WidgetKind, handle: HWND) -> Option<Value> {
    match kind {
        WidgetKind::TextInput | WidgetKind::TextArea => {
            let text = sys::content(handle);
            let typed = sys::caret(handle).checked_sub(1);
            let is_half = typed
                .and_then(|typed| text.get(typed..))
                .and_then(|rest| char::decode_utf16(rest.iter().copied()).next())
                .is_some_and(|c| c.is_err_and(|half| half.unpaired_surrogate() < 0xdc00));
            (!is_half).then(|| {
                Value::String(match kind {
                    WidgetKind::TextArea => sys::area_value(&text),
                    _ => String::from_utf16_lossy(&text),
                })
            })
        }
        WidgetKind::Checkbox | WidgetKind::Toggle => Some(Value::Bool(sys::is_checked(handle))),
        _ => None,
    }
}

/// Where the caret goes when a new text replaces the old one, both counted in
/// UTF-16 units: rule 5 of the architecture document, which counts in characters.
pub(crate) fn caret_after(old: &[u16], caret: usize, new: &str) -> usize {
    let before = match old.get(..caret) {
        Some(before) if caret < old.len() => before,
        _ => return new.encode_utf16().count(),
    };
    // The core has removed the line breaks that the user has put in.
    let characters = char::decode_utf16(before.iter().copied())
        .filter(|character| !matches!(character, Ok('\r' | '\n')))
        .count();
    new.chars().take(characters).map(char::len_utf16).sum()
}

/// The text of a control as Windows takes it.
pub(crate) fn window_text(kind: WidgetKind, text: &str) -> String {
    match kind {
        // An `&` marks the letter after it as a shortcut.
        WidgetKind::Button | WidgetKind::Checkbox | WidgetKind::Toggle => text.replace('&', "&&"),
        _ => text.to_owned(),
    }
}

/// The name for a screen reader if it is not the text of the control. UI Automation
/// leaves out an `&`, also that of a `STATIC` that shows it.
fn name(look: &Look) -> &str {
    if look.label.is_empty() && look.text.contains('&') {
        &look.text
    } else {
        &look.label
    }
}

/// Which heading a Label is.
fn heading_level(style: TextStyle) -> Option<u8> {
    match style {
        TextStyle::Body => None,
        TextStyle::Heading => Some(2),
        TextStyle::Title => Some(1),
    }
}

/// Whether the control has to be told of the line breaks in its text.
fn has_lines(kind: WidgetKind, look: &Look) -> bool {
    matches!(kind, WidgetKind::Button | WidgetKind::Checkbox) && look.text.contains(['\n', '\r'])
}

/// What controls have in common.
pub(crate) struct Common<'a> {
    pub styles: &'a Styles,
    pub theme: &'a Theme,
    pub names: &'a Names,
    pub fonts: &'a FontSet,
    pub dpi: u32,
}

/// Gives a control the dark look or the normal one, as the theme has it.
pub(crate) fn dress(handle: HWND, kind: WidgetKind, theme: &Theme) {
    if kind == WidgetKind::ProgressBar {
        return sys::color_progress(handle, theme.colors.progress());
    }
    if kind == WidgetKind::Table {
        return sys::dress_table(handle, theme);
    }
    if matches!(kind, WidgetKind::Tabs | WidgetKind::Tab) {
        // Windows has no dark look for them, so they are drawn here.
        return sys::repaint(handle);
    }
    if kind == WidgetKind::RadioGroup {
        for button in sys::radios(handle) {
            sys::add_styles(button, false, theme.is_dark);
        }
        return;
    }
    let has_field = matches!(kind, WidgetKind::TextInput | WidgetKind::Select);
    sys::add_styles(handle, has_field, theme.is_dark);
    if kind == WidgetKind::Select {
        sys::style_list(handle, theme.is_dark);
    }
}

/// Makes a control. It has no size yet.
pub(crate) fn create(
    kind: WidgetKind,
    sort: Sort,
    look: &Look,
    value: Option<&Value>,
    inside: HWND,
    is_visible: bool,
    common: &Common,
) -> Result<HWND, BackendError> {
    let handle = sys::create_shown(common.styles, inside, sort, look.is_enabled, is_visible);
    let handle = handle.map_err(|error| {
        let name = kind.name();
        BackendError::new(format!(
            "Windows cannot make the control of a {name}: {error}"
        ))
    })?;
    if kind == WidgetKind::Table {
        sys::prepare_table(handle);
    }
    if common.theme.is_dark || kind == WidgetKind::Table {
        dress(handle, kind, common.theme);
    }
    rescale(kind, handle, common.fonts.of(look), common.dpi);
    if kind == WidgetKind::Label && !look.is_enabled {
        sys::draw_when_disabled(handle);
    }
    if has_lines(kind, look) {
        sys::show_lines(handle, true);
    }
    if matches!(kind, WidgetKind::TextInput | WidgetKind::TextArea) {
        sys::allow_long_texts(handle);
    }
    if kind == WidgetKind::TextInput {
        sys::set_placeholder(handle, &look.placeholder);
    }
    match kind {
        WidgetKind::Slider => show_slider(handle, &look.range, common.names),
        WidgetKind::ProgressBar => show_progress(handle, &look.range),
        WidgetKind::ScrollView => sys::set_axis(handle, look.axis),
        WidgetKind::List => common.names.set_list(handle),
        WidgetKind::Image => common.names.set_picture(handle),
        WidgetKind::Tab => common.names.set_page(handle),
        _ => {}
    }
    if !look.text.is_empty() {
        sys::set_text(handle, &window_text(kind, &look.text));
    }
    if kind == WidgetKind::Select {
        show_options(handle, &look.options);
        sys::choose(handle, value.and_then(|value| look.option(value)));
    }
    if kind == WidgetKind::RadioGroup {
        common.names.set_group(handle);
        show_radios(handle, look, common)?;
        sys::mark_radios(handle, value.and_then(|value| look.option(value)));
    }
    match value {
        _ if matches!(kind, WidgetKind::Select | WidgetKind::RadioGroup) => {}
        Some(Value::String(text)) if !text.is_empty() => sys::set_text(handle, text),
        Some(Value::Bool(true)) => sys::set_checked(handle, true),
        _ => {}
    }
    if look.style != TextStyle::Body {
        common
            .names
            .set_heading_level(handle, heading_level(look.style));
    }
    if !name(look).is_empty() || !look.description.is_empty() {
        common.names.set_new(handle, name(look), &look.description);
    }
    Ok(handle)
}

/// An option as Windows can hold it: without U+0000.
pub(crate) fn shown(option: &str) -> Cow<'_, str> {
    match option.contains('\0') {
        true => option.replace('\0', "\u{fffd}").into(),
        false => option.into(),
    }
}

/// Gives a Select its options. None of them is chosen then.
fn show_options(handle: HWND, options: &Strings) {
    let options: Vec<_> = options.iter().map(|option| shown(option)).collect();
    sys::fill_list(handle, options.iter().map(|option| &**option));
}

/// Gives a RadioGroup a button for each of its options. The buttons that it has
/// stay, so that the one with the focus keeps it; which is marked and where they
/// are is not said here.
pub(crate) fn show_radios(group: HWND, look: &Look, common: &Common) -> Result<(), BackendError> {
    let mut buttons = sys::radios(group);
    for button in buttons.split_off(look.options.len().min(buttons.len())) {
        forget_radio(button, common.names);
        sys::destroy(button);
    }
    while buttons.len() < look.options.len() {
        let button = sys::create_control(common.styles, group, Sort::Radio, look.is_enabled);
        let button = button.map_err(|error| {
            BackendError::new(format!("Windows cannot make a radio button: {error}"))
        })?;
        sys::append_radio(button);
        if common.theme.is_dark {
            sys::add_styles(button, false, true);
        }
        common.fonts.font.give_to(button);
        // Whether it shows the focus follows its window.
        sys::copy_cues(button, group);
        buttons.push(button);
    }
    let count = buttons.len();
    for (place, (button, option)) in buttons.into_iter().zip(look.options.iter()).enumerate() {
        let option = shown(option);
        sys::set_text(button, &window_text(WidgetKind::Checkbox, &option));
        sys::enable(button, look.is_enabled);
        // As `name` says of a control with an `&` in its text.
        let named = if option.contains('&') { &option } else { "" };
        common.names.set(button, named, "");
        common.names.set_place(button, place + 1, count);
    }
    Ok(())
}

/// Windows wants what was said of a button back before it goes.
pub(crate) fn forget_radio(button: HWND, names: &Names) {
    names.forget(button);
    names.forget_in_group(button);
}

/// The height of the button of one option, and what is between two of them.
fn radio_row(dpi: u32, fonts: &FontSet) -> (i32, i32) {
    let scale = Scale::of(dpi);
    (
        fonts.line_height.max(scale.up(BOX_SIZE)),
        scale.up(RADIO_GAP),
    )
}

/// What the widest option of a RadioGroup needs, and all of them one below the
/// other. A group without options needs nothing.
fn radio_group_size(control: &Control, fonts: &FontSet) -> (i32, i32) {
    let buttons = sys::radios(control.handle);
    let (row, gap) = radio_row(control.dpi, fonts);
    let count = i32::try_from(buttons.len()).unwrap_or(i32::MAX);
    let width = buttons.into_iter().zip(control.look.options.iter());
    let width = width.map(|(button, option)| {
        if option.is_empty() {
            let side = Scale::of(control.dpi).up(BOX_SIZE);
            return sys::box_size(button).map_or(side, |size| size.0);
        }
        sys::ideal_size(button)
            .unwrap_or_else(|| sys::text_size(&fonts.font, option, None))
            .0
    });
    let width = width.max().unwrap_or(0);
    let height = count
        .saturating_mul(row)
        .saturating_add(count.saturating_sub(1).max(0).saturating_mul(gap));
    (width, height)
}

/// Puts the buttons of a RadioGroup where they belong in it.
pub(crate) fn arrange_radios(group: HWND, dpi: u32, fonts: &FontSet) {
    let (row, gap) = radio_row(dpi, fonts);
    sys::arrange_radios(group, row, gap);
}

/// The width of the longest option of a Select.
pub(crate) fn options_width(look: &Look, fonts: &FontSet) -> i32 {
    let options: Vec<_> = look.options.iter().map(|option| shown(option)).collect();
    sys::widest(&fonts.font, options.iter().map(|option| &**option))
}

/// Gives a control the font of a scale, and what else depends on it.
pub(crate) fn rescale(kind: WidgetKind, handle: HWND, font: &Font, dpi: u32) {
    font.give_to(handle);
    match kind {
        WidgetKind::RadioGroup => {
            for button in sys::radios(handle) {
                font.give_to(button);
            }
        }
        WidgetKind::Button => sys::set_margins(handle, Scale::of(dpi).edge(BUTTON_MARGIN)),
        WidgetKind::Tabs => {
            sys::set_tab_padding(handle, dpi);
            // Its tabs get their size from this.
            font.give_to(handle);
        }
        WidgetKind::Slider => sys::set_thumb_length(handle, Scale::of(dpi).up(THUMB_LENGTH)),
        // Its bar has another width.
        WidgetKind::ScrollView | WidgetKind::List => sys::frame_anew(handle),
        _ => {}
    }
}

/// Writes what has changed into a control.
pub(crate) fn update(kind: WidgetKind, handle: HWND, old: &Look, new: &Look, names: &Names) {
    if old == new {
        return;
    }
    if old.text != new.text {
        if has_lines(kind, old) != has_lines(kind, new) {
            sys::show_lines(handle, has_lines(kind, new));
        }
        sys::set_text(handle, &window_text(kind, &new.text));
    }
    // Those of a RadioGroup are buttons, see [`show_radios`].
    if old.options != new.options && kind == WidgetKind::Select {
        // Its rows would change under the pointer.
        sys::close_list(handle);
        show_options(handle, &new.options);
    }
    if old.range != new.range {
        match kind {
            WidgetKind::Slider => show_slider(handle, &new.range, names),
            WidgetKind::ProgressBar => show_progress(handle, &new.range),
            _ => {}
        }
    }
    if old.axis != new.axis {
        sys::set_axis(handle, new.axis);
    }
    if old.placeholder != new.placeholder {
        sys::set_placeholder(handle, &new.placeholder);
    }
    if old.is_enabled != new.is_enabled {
        if kind == WidgetKind::Label && !new.is_enabled {
            sys::draw_when_disabled(handle);
        }
        sys::enable(handle, new.is_enabled);
        if kind == WidgetKind::NativeHost {
            // Windows tells nobody in it, so one that draws itself could not fade.
            sys::repaint_all(handle);
        }
    }
    if old.is_primary != new.is_primary {
        sys::mark_as_default(handle, new.is_primary || sys::focus() == handle);
    }
    if kind == WidgetKind::Label && old.wraps != new.wraps {
        sys::style_label(handle, new.wraps);
    }
    if old.style != new.style {
        names.set_heading_level(handle, heading_level(new.style));
    }
    if kind == WidgetKind::Separator && old.is_upright != new.is_upright {
        sys::repaint(handle);
    }
    if name(old) != name(new) || old.description != new.description {
        names.set(handle, name(new), &new.description);
    }
}

/// The size of the text of a Label in physical pixels, broken at a width or not
/// at all.
fn label_size(look: &Look, fonts: &FontSet, width: Option<i32>) -> (i32, i32) {
    let font = fonts.of(look);
    let measure = || sys::text_size(font, &look.text, width);
    let (width, height) = fonts.size(Asked::Label(look.style, width), &look.text, measure);
    // Windows does not count the line after a last line break, nor the one of an
    // empty text.
    let is_open = look.text.is_empty() || look.text.ends_with(['\n', '\r']);
    let more = if is_open { sys::line_height(font) } else { 0 };
    (width, height + more)
}

/// The width of the longest word, and that of the longest line.
fn label_widths(look: &Look, fonts: &FontSet) -> (i32, i32) {
    let natural = label_size(look, fonts, None).0;
    if look.wraps {
        // No word fits, so each is on a line of its own.
        (label_size(look, fonts, Some(1)).0.min(natural), natural)
    } else {
        (natural, natural)
    }
}

/// The answer to the core's question about a leaf.
pub(crate) fn measure(
    kind: WidgetKind,
    control: &Control,
    fonts: &FontSet,
    request: MeasureRequest,
) -> Size {
    let scale = Scale::of(control.dpi);
    let look = &control.look;
    let (width, height) = match (kind, request) {
        (WidgetKind::Label, MeasureRequest::MinContent) => (label_widths(look, fonts).0, 0),
        (WidgetKind::Label, MeasureRequest::MaxContent) => (label_widths(look, fonts).1, 0),
        (WidgetKind::Label, MeasureRequest::Width(width)) => {
            let width = look.wraps.then(|| scale.down(width).max(1));
            (0, label_size(look, fonts, width).1)
        }
        (WidgetKind::Checkbox, _) => checkbox_size(control, fonts),
        (WidgetKind::Toggle, _) => toggle_size(control, fonts),
        (WidgetKind::RadioGroup, _) => radio_group_size(control, fonts),
        (WidgetKind::Separator, _) => (LINE, LINE),
        // The row of tabs alone.
        (WidgetKind::Tabs, _) => {
            let [row, ..] = sys::tabs_insets(control.handle);
            (sys::tabs_width(control.handle), row)
        }
        (WidgetKind::Slider, _) => (scale.up(INPUT_WIDTH), scale.up(SLIDER_HEIGHT)),
        (WidgetKind::ProgressBar, _) => (scale.up(INPUT_WIDTH), scale.up(PROGRESS_HEIGHT)),
        (WidgetKind::TextInput, _) => {
            let space = scale.up(INPUT_SPACE);
            let height = input_height(control, fonts) + space;
            (scale.up(INPUT_WIDTH), height.max(scale.up(BUTTON_SIZE.1)))
        }
        (WidgetKind::TextArea, _) => {
            let lines = 4 * fonts.line_height + scale.up(INPUT_SPACE);
            let bar = sys::bar_sizes(control.dpi).1;
            let around = sys::input_border(control.dpi).1 + if look.wraps { 0 } else { bar };
            (scale.up(INPUT_WIDTH), lines + around)
        }
        (WidgetKind::Select, _) => {
            // As high as a TextInput, so that both fit in a Row.
            let height = input_height(control, fonts) + scale.up(INPUT_SPACE);
            let width = select_width(control, fonts);
            (width, height.max(scale.up(BUTTON_SIZE.1)))
        }
        _ => button_size(control.handle, &look.text, fonts, control.dpi),
    };
    Size {
        width: scale.logical(width),
        height: scale.logical(height),
    }
}

/// What the line of a TextInput needs, with the border.
fn input_height(control: &Control, fonts: &FontSet) -> i32 {
    fonts.line_height + sys::input_border(control.dpi).1
}

/// What a Checkbox needs. Windows says that one without a text needs nothing.
fn checkbox_size(control: &Control, fonts: &FontSet) -> (i32, i32) {
    if control.look.text.is_empty() {
        let side = Scale::of(control.dpi).up(BOX_SIZE);
        return sys::box_size(control.handle).unwrap_or((side, side));
    }
    let measure = || ideal_size(control, fonts);
    fonts.size(Asked::Checkbox, &control.look.text, measure)
}

/// What the longest option of a Select needs, with the arrow.
fn select_width(control: &Control, fonts: &FontSet) -> i32 {
    options_width(&control.look, fonts) + sys::select_width_around(control.dpi)
}

fn toggle_size(control: &Control, fonts: &FontSet) -> (i32, i32) {
    sys::toggle_size(&fonts.font, &control.look.text, control.dpi)
}

/// The natural size of a push button.
pub(crate) fn button_size(button: HWND, text: &str, fonts: &FontSet, dpi: u32) -> (i32, i32) {
    let scale = Scale::of(dpi);
    let measure =
        || sys::ideal_size(button).unwrap_or_else(|| sys::text_size(&fonts.font, text, None));
    let (width, height) = fonts.size(Asked::Button, text, measure);
    let least = (scale.up(BUTTON_SIZE.0), scale.up(BUTTON_SIZE.1));
    (width.max(least.0), height.max(least.1))
}

/// What the text of a Button or a Checkbox needs, with its box.
fn ideal_size(control: &Control, fonts: &FontSet) -> (i32, i32) {
    // Version 6 of the Common Controls always knows it.
    sys::ideal_size(control.handle)
        .unwrap_or_else(|| sys::text_size(&fonts.font, &control.look.text, None))
}

/// The size a leaf needs to be shown completely at its current width.
pub(crate) fn content_size(kind: WidgetKind, control: &Control, fonts: &FontSet) -> Size {
    let (width, height) = match kind {
        WidgetKind::Label => {
            let look = &control.look;
            let width = look.wraps.then_some(control.place.width.max(1));
            (
                label_widths(look, fonts).0,
                label_size(look, fonts, width).1,
            )
        }
        // It scrolls a text that is longer.
        WidgetKind::TextInput => (control.place.width, input_height(control, fonts)),
        WidgetKind::Select => (select_width(control, fonts), input_height(control, fonts)),
        WidgetKind::Checkbox => checkbox_size(control, fonts),
        WidgetKind::RadioGroup => radio_group_size(control, fonts),
        WidgetKind::Toggle => toggle_size(control, fonts),
        WidgetKind::Slider => (
            control.place.width,
            Scale::of(control.dpi).up(SLIDER_HEIGHT),
        ),
        WidgetKind::ProgressBar => (
            control.place.width,
            Scale::of(control.dpi).up(PROGRESS_HEIGHT),
        ),
        // They scroll what is larger, or cut it off.
        WidgetKind::Table | WidgetKind::List | WidgetKind::TextArea | WidgetKind::Tabs => {
            (control.place.width, control.place.height)
        }
        // Nothing of a line is cut off, and of a picture only what `fit` says.
        WidgetKind::Separator | WidgetKind::Image => (control.place.width, control.place.height),
        _ => ideal_size(control, fonts),
    };
    let scale = Scale::of(control.dpi);
    Size {
        width: scale.logical(width),
        height: scale.logical(height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Else a Label with much text adds a copy of it for each width that its window has
    /// while it is resized.
    #[test]
    fn a_long_text_is_not_remembered() {
        let fonts = FontSet::new(sys::font_key(96));
        let mut measured = 0;
        for text in ["short".to_owned(), "long ".repeat(1_000)] {
            for _ in 0..3 {
                fonts.size(Asked::Label(TextStyle::Body, Some(100)), &text, || {
                    measured += 1;
                    (0, 0)
                });
            }
        }
        assert_eq!(measured, 1 + 3);
    }
}
