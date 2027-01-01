//! The controls: how they are made, how their properties are written and what they
//! measure. What a TextInput and a TextArea do with their value is in [`crate::text`].

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;

use nativane_core::{
    MeasureRequest, NodeId, PropertyId, Rect, Scale as Steps, ScrollAxis, Size, Strings, TextStyle,
    Value, WidgetKind, progress_shown,
};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSBezelStyle, NSBox, NSBoxType, NSButton, NSCell, NSColor, NSControl,
    NSControlStateValue, NSControlStateValueOff, NSControlStateValueOn, NSLineBreakMode,
    NSPopUpButton, NSProgressIndicator, NSSwitch, NSTextAlignment, NSTextField,
    NSUserInterfaceLayoutDirection, NSView, NSWritingDirection,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::backend::{is_unfinished, retain};
use crate::menu::one_line;
use crate::scale::{MAX_SIZE, Scale};
use crate::sys::{
    self, AreaFrame, HostView, ImageView, Listener, PageView, RadioView, ScrollingView, SliderView,
    TableFrame, TabsView, TextField, ToggleView, new_radio,
};
use crate::text;

/// Higher than any text.
const ENDLESS: f64 = 1e6;

/// The natural width of a TextInput, whatever is in it.
const INPUT_WIDTH: f64 = 160.0;

/// Between the text of a Toggle and its switch.
const SPACING: f64 = 8.0;

/// The natural width of a Slider and a ProgressBar.
const BAR_WIDTH: f64 = 160.0;

/// The thickness of the line of a Separator.
const LINE: f64 = 1.0;

/// What a control is to show, apart from its place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub text: String,
    pub wraps: bool,
    /// Of a Label.
    pub style: TextStyle,
    /// Of a Button.
    pub is_primary: bool,
    /// Whether the window is that of a program, see [`Native::tint`].
    pub is_in_program: bool,
    /// Of a Separator: its container puts it upright.
    pub is_upright: bool,
    pub is_enabled: bool,
    /// Of a Slider or a ProgressBar.
    pub range: Range,
    /// Of a ScrollView.
    pub axis: ScrollAxis,
    pub placeholder: String,
    pub label: String,
    pub description: String,
    /// Of a Select or a RadioGroup.
    pub options: Strings,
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
}

/// The control itself.
#[derive(Clone)]
pub(crate) enum Native {
    Label(Retained<NSTextField>),
    Button(Retained<NSButton>),
    Checkbox(Retained<NSButton>),
    Toggle(Retained<ToggleView>),
    Separator(Retained<NSBox>),
    Slider(Retained<SliderView>),
    ProgressBar(Retained<NSProgressIndicator>),
    Image(Retained<ImageView>),
    TextInput(Retained<TextField>),
    /// The view that scrolls the text of a TextArea.
    TextArea(Retained<AreaFrame>),
    Select(Retained<NSPopUpButton>),
    RadioGroup(Retained<RadioView>),
    /// The view of a NativeHost.
    Host(Retained<HostView>),
    /// The view of a ScrollView or a List.
    View(Retained<ScrollingView>),
    /// The view that scrolls the table of a Table.
    Table(Retained<TableFrame>),
    /// The row of tabs with the box around the pages.
    Tabs(Retained<TabsView>),
    /// The view with what is on the page of a Tab.
    Page(Retained<PageView>),
}

impl Native {
    /// Gives a primary Button its colour, or takes it away. It has to be in its window:
    /// AppKit makes a button that comes with this key equivalent the only default button
    /// of the window, and takes the key from the others.
    pub fn color(&self, is_primary: bool) {
        if let Native::Button(button) = self {
            set_key(button, if is_primary { "\r" } else { "" });
        }
    }

    /// The same in a window of a program, which has a default button of its own.
    pub fn tint(&self, is_primary: bool) {
        if let Native::Button(button) = self {
            let color = is_primary.then(crate::embedded::primary_color);
            if button.bezelColor() != color {
                button.setBezelColor(color.as_deref());
            }
        }
    }

    pub fn view(&self) -> &NSView {
        match self {
            Native::Host(host) => host,
            Native::View(view) => view,
            Native::Table(table) => table,
            Native::Tabs(tabs) => tabs,
            Native::Page(page) => page,
            Native::Label(label) => label,
            Native::Button(button) | Native::Checkbox(button) => button,
            Native::Toggle(toggle) => toggle,
            Native::Separator(line) => line,
            Native::Slider(slider) => slider,
            Native::ProgressBar(bar) => bar,
            Native::Image(image) => image,
            Native::TextInput(field) => field,
            Native::TextArea(frame) => frame,
            Native::Select(select) => select,
            Native::RadioGroup(group) => group,
        }
    }

    /// The view by which the backend knows the control: that of the control, but of a
    /// Toggle the switch in it, of Tabs the row, and of a ScrollView, a List, a Table or a TextArea what it
    /// scrolls.
    pub fn told(&self) -> &NSView {
        match self {
            Native::Toggle(toggle) => toggle.switch(),
            Native::View(view) => view.content(),
            Native::Table(table) => table.table(),
            Native::TextArea(frame) => frame.area(),
            Native::Tabs(tabs) => tabs.row(),
            _ => self.view(),
        }
    }

    /// The view that gets the keys: the same, but of a RadioGroup the button where
    /// Tab stops in it.
    pub fn keyed(&self) -> Retained<NSView> {
        if let Native::RadioGroup(group) = self
            && let Some(button) = radio_stop(group)
        {
            return Retained::into_super(Retained::into_super(button));
        }
        retain(self.told())
    }

    /// Takes all its views out of the order of Tab.
    pub fn unchain(&self) {
        sys::chain(self.told(), None);
        if let Native::RadioGroup(group) = self {
            for button in group.all() {
                sys::chain(&button, None);
            }
        }
    }

    /// Has no view of it tell anybody any more.
    pub fn silence(&self) {
        if let Some(control) = self.control() {
            sys::silence(control);
        }
        if let Native::RadioGroup(group) = self {
            for button in group.all() {
                sys::silence(&button);
            }
        }
    }

    /// Whether the user can operate it.
    pub fn is_enabled(&self) -> bool {
        match self {
            Native::RadioGroup(group) => group.buttons().iter().any(|button| button.isEnabled()),
            Native::TextArea(frame) => frame.area().isEditable(),
            _ => self.control().is_some_and(NSControl::isEnabled),
        }
    }

    pub fn control(&self) -> Option<&NSControl> {
        match self {
            Native::Host(_)
            | Native::View(_)
            | Native::Separator(_)
            | Native::ProgressBar(_)
            | Native::Image(_)
            | Native::TextArea(_)
            | Native::Page(_)
            | Native::RadioGroup(_) => None,
            Native::Slider(slider) => Some(slider),
            Native::Label(label) => Some(label),
            Native::Button(button) | Native::Checkbox(button) => Some(button),
            Native::Toggle(toggle) => Some(toggle.switch()),
            Native::TextInput(field) => Some(field),
            Native::Select(select) => Some(select),
            Native::Table(table) => Some(table.table()),
            Native::Tabs(tabs) => Some(tabs.row()),
        }
    }

    /// Has a screen reader find the name of the control in the text of this Label, or in
    /// the label of its own again. One with a text of its own keeps the latter, as AppKit
    /// would take that text first.
    pub fn entitle(&self, label: &str, title: Option<&NSCell>) {
        let view: &NSView = match self {
            Native::Table(table) => table.table(),
            Native::TextArea(frame) => frame.area(),
            Native::View(view) if view.content().is_list() => view.content(),
            Native::ProgressBar(bar) => bar,
            Native::RadioGroup(group) => group,
            Native::TextInput(_) | Native::Select(_) | Native::Slider(_) => {
                if let Some(cell) = self.control().and_then(NSControl::cell) {
                    sys::set_title(&*cell, title);
                    let label = name(label).filter(|_| title.is_none());
                    cell.setAccessibilityLabel(label.as_deref());
                }
                return;
            }
            _ => return,
        };
        sys::set_title(view, title);
        let label = name(label).filter(|_| title.is_none());
        view.setAccessibilityLabel(label.as_deref());
    }

    /// Whether `focus` is for it, but for a NativeHost, whose content gets it.
    pub fn takes_focus(&self) -> bool {
        if let Native::RadioGroup(group) = self {
            // There is nothing in an empty one that could have it.
            return !group.buttons().is_empty();
        }
        if let Native::Tabs(tabs) = self {
            return tabs.chosen().is_some();
        }
        matches!(
            self,
            Native::Button(_)
                | Native::Checkbox(_)
                | Native::Toggle(_)
                | Native::Slider(_)
                | Native::TextInput(_)
                | Native::TextArea(_)
                | Native::Select(_)
                | Native::Table(_)
        )
    }

    /// Ends what the user drags in it, if they are.
    pub fn end_drag(&self) {
        match self {
            Native::Slider(slider) => slider.end_drag(),
            Native::Table(table) => table.table().end_drag(),
            _ => {}
        }
    }

    /// What the user has made of the value: the text of a TextInput or a TextArea, the mark of a
    /// Checkbox or the state of a Toggle. What is chosen in a Select the node has.
    pub fn value(&self) -> Option<Value> {
        match self {
            Native::TextInput(field) => Some(Value::String(text::content(field))),
            Native::TextArea(frame) => Some(Value::String(text::content_of_area(frame.area()))),
            Native::Checkbox(button) => Some(Value::Bool(is_checked(button))),
            Native::Toggle(toggle) => Some(Value::Bool(is_on(toggle.switch()))),
            Native::Slider(slider) => Some(Value::F64(slider.value())),
            _ => None,
        }
    }

    /// Writes a value, if the control has another one. That of a Select or a
    /// RadioGroup is looked up among its options.
    pub fn write(&self, value: &Value, options: &Strings) {
        match (self, value) {
            (Native::Select(select), Value::String(value)) => {
                let option = options.iter().position(|option| option == value);
                sys::choose(select, option);
            }
            (Native::RadioGroup(group), Value::String(value)) => {
                let option = options.iter().position(|option| option == value);
                choose_radio(group, option);
            }
            (Native::TextInput(field), Value::String(new)) => text::write(field, new),
            (Native::TextArea(frame), Value::String(new)) => text::write_area(frame.area(), new),
            (Native::Checkbox(button), Value::Bool(is_on)) if is_checked(button) != *is_on => {
                button.setState(state(*is_on));
            }
            (Native::Toggle(toggle), Value::Bool(value)) if is_on(toggle.switch()) != *value => {
                toggle.switch().setState(state(*value));
            }
            _ => {}
        }
    }
}

/// The place of the option that a RadioGroup shows as chosen.
pub(crate) fn chosen_radio(group: &RadioView) -> Option<usize> {
    group.buttons().iter().position(|button| is_checked(button))
}

/// Has a RadioGroup show one option as chosen, or none. It tells nobody.
fn choose_radio(group: &RadioView, option: Option<usize>) {
    for (place, button) in group.buttons().iter().enumerate() {
        let is_chosen = Some(place) == option;
        if is_checked(button) != is_chosen {
            button.setState(state(is_chosen));
        }
    }
}

/// The button of a RadioGroup that has the focus of its window.
pub(crate) fn focused_radio(group: &RadioView) -> Option<Retained<NSButton>> {
    let focus = group
        .window()?
        .firstResponder()?
        .downcast::<NSButton>()
        .ok()?;
    let is_own = |button: &Retained<NSButton>| std::ptr::eq(&**button, &*focus);
    group.buttons().into_iter().find(is_own)
}

/// Where Tab enters a RadioGroup: the button of the chosen option, or the first.
pub(crate) fn radio_target(group: &RadioView) -> Option<Retained<NSButton>> {
    let mut buttons = group.buttons();
    let place = chosen_radio(group).unwrap_or(0);
    (place < buttons.len()).then(|| buttons.swap_remove(place))
}

/// Where Tab stops in a RadioGroup: at the button with the focus, so that it leaves
/// the group from there, or else at [`radio_target`].
fn radio_stop(group: &RadioView) -> Option<Retained<NSButton>> {
    focused_radio(group).or_else(|| radio_target(group))
}

/// Gives a RadioGroup a button for each option. Those that it has stay, so that the
/// one with the focus keeps it.
fn show_radios(group: &RadioView, options: &Strings, is_enabled: bool, listener: &Listener) {
    let main = group.mtm();
    let mut all = group.all();
    while all.len() < options.len() {
        let button = new_radio(main, Some(listener));
        prepare_radio(&button);
        group.addSubview(&button);
        all.push(button);
    }
    group.set_count(options.len());
    for (button, option) in all.iter().zip(options.iter()) {
        button.setTitle(&NSString::from_str(option));
        button.setEnabled(is_enabled);
        button.setHidden(false);
    }
    for button in all.iter().skip(options.len()) {
        button.setState(state(false));
        button.setHidden(true);
    }
}

/// Between two radio buttons, as AppKit lays them out.
const RADIO_SPACING: f64 = 6.0;

/// Puts the buttons of a RadioGroup one below the other, each as wide as the group.
fn arrange_radios(group: &RadioView, width: f64, height: f64) {
    for (place, button) in group.buttons().iter().enumerate() {
        let top = place as f64 * (height + RADIO_SPACING);
        let area = NSRect::new(NSPoint::new(0.0, top), NSSize::new(width, height));
        button.setFrame(button.frameForAlignmentRect(area));
    }
}

/// A radio button for the buttons of a group to look like.
fn new_ruler_radio(main: MainThreadMarker) -> Retained<NSButton> {
    let radio = new_radio(main, None);
    prepare_radio(&radio);
    radio
}

/// What all radio buttons have.
fn prepare_radio(radio: &NSButton) {
    prepare(radio);
    // Like a Checkbox, at no other place than a line break.
    radio.setLineBreakMode(NSLineBreakMode::ByClipping);
}

/// Gives a button this key equivalent. It does not press it, see its class: with Return
/// it has the colour of a default button.
pub(crate) fn set_key(button: &NSButton, key: &str) {
    let key = NSString::from_str(key);
    if button.keyEquivalent() != key {
        button.setKeyEquivalent(&key);
    }
}

fn is_checked(button: &NSButton) -> bool {
    button.state() == NSControlStateValueOn
}

fn is_on(switch: &NSSwitch) -> bool {
    switch.state() == NSControlStateValueOn
}

fn state(is_on: bool) -> NSControlStateValue {
    match is_on {
        true => NSControlStateValueOn,
        false => NSControlStateValueOff,
    }
}

/// A control as it is.
pub(crate) struct Control {
    pub native: Native,
    /// The content view it is in.
    pub inside: Option<Retained<NSView>>,
    /// The frame of the node in that view.
    pub place: NSRect,
    /// The frame that AppKit was given for it.
    pub frame: NSRect,
    pub is_visible: bool,
    /// Of a ProgressBar that runs: its animation is going.
    pub runs: bool,
    pub look: Look,
    needs: Needs,
}

/// What the content of a control needs. AppKit is asked once for each text.
#[derive(Default)]
struct Needs {
    /// The widths of the longest word and of the longest line of a Label.
    widths: OnceCell<(f64, f64)>,
    /// The height of a Label at the width of the last question.
    height: Cell<Option<(f64, f64)>>,
    /// The natural size of any other control.
    natural: OnceCell<NSSize>,
}

/// Whether a kind has a control, and is not only a place for others.
pub(crate) fn has_control(kind: WidgetKind) -> bool {
    !is_unfinished(kind)
        && !matches!(
            kind,
            WidgetKind::Window
                | WidgetKind::Dialog
                | WidgetKind::Message
                | WidgetKind::OpenDialog
                | WidgetKind::SaveDialog
                | WidgetKind::Column
                | WidgetKind::Grid
                | WidgetKind::Row
                | WidgetKind::TableColumn
                | WidgetKind::Menu
                | WidgetKind::MenuItem
        )
}

/// A size of AppKit as the core has them.
pub(crate) fn logical(size: NSSize) -> Size {
    Size {
        width: size.width,
        height: size.height,
    }
}

/// Controls that nobody sees, to measure with.
pub(crate) struct Rulers {
    /// The longest word of a text is a line of its own in it.
    label: Retained<NSTextField>,
    /// A Button whose look does not depend on the frame that it got.
    button: Retained<NSButton>,
    checkbox: Retained<NSButton>,
    input: Retained<TextField>,
    slider: Retained<SliderView>,
    progress: Retained<NSProgressIndicator>,
    select: Retained<NSPopUpButton>,
    radio: Retained<NSButton>,
    /// What Tabs keep for the row of tabs and the edge of the page.
    tabs: Cell<Option<[f64; 4]>>,
    /// The natural sizes of Buttons and Checkboxes with these short texts: the rows of a
    /// List often have the same.
    sizes: RefCell<HashMap<(bool, String), NSSize>>,
    /// The widths of the longest word and of the longest line of Labels with these short
    /// texts.
    widths: RefCell<HashMap<(TextStyle, String), (f64, f64)>>,
}

/// What the size of a control is remembered by.
trait Key: Eq + Hash {
    fn text(&self) -> &str;
}

impl Key for (TextStyle, String) {
    fn text(&self) -> &str {
        &self.1
    }
}

impl Key for (bool, String) {
    fn text(&self) -> &str {
        &self.1
    }
}

/// Keeps what AppKit has said of a short text, of a thousand at most. A long one is not
/// kept, as a Label whose text grows would add a copy of it with each step.
fn remember<K: Key, T: Copy>(known: &RefCell<HashMap<K, T>>, key: K, size: T) -> T {
    /// Of a text, in bytes, as with Win32.
    const LONGEST: usize = 256;
    if key.text().len() > LONGEST {
        return size;
    }
    let mut known = known.borrow_mut();
    if known.len() >= 1000 {
        known.clear();
    }
    known.insert(key, size);
    size
}

impl Rulers {
    pub fn new(main: MainThreadMarker) -> Rulers {
        let label = new_label(main);
        wrap(&label, true);
        Rulers {
            label,
            button: new_button(main, None),
            checkbox: new_checkbox(main),
            input: new_input(main, None),
            slider: SliderView::new(main, None),
            progress: new_progress_bar(main),
            select: new_select(main, None),
            radio: new_ruler_radio(main),
            tabs: Cell::new(None),
            sizes: RefCell::default(),
            widths: RefCell::default(),
        }
    }

    /// The fonts have changed.
    pub fn forget_sizes(&self) {
        self.sizes.borrow_mut().clear();
        self.widths.borrow_mut().clear();
        self.tabs.set(None);
    }

    /// At the top, the right, the bottom and the left.
    pub fn tabs_insets(&self) -> [f64; 4] {
        let insets = self.tabs.get();
        let insets = insets.unwrap_or_else(|| sys::tabs_insets(self.label.mtm()));
        self.tabs.set(Some(insets));
        insets
    }

    /// The widths of the longest word and of the longest line of a Label that wraps.
    fn text_widths(&self, label: &NSTextField, look: &Look) -> (f64, f64) {
        let (key, text) = ((look.style, look.text.clone()), &look.text);
        if let Some(widths) = self.widths.borrow().get(&key) {
            return *widths;
        }
        let natural = text_size(label, MAX_SIZE).width;
        let words = sys::unbreakable(text).join("\n");
        sys::set_font(&self.label, look.style);
        self.label.setStringValue(&NSString::from_str(&words));
        let longest = text_size(&self.label, MAX_SIZE).width.min(natural);
        remember(&self.widths, key, (longest, natural))
    }

    /// The natural size of a Button, or of a Checkbox, with this text.
    fn button_size(&self, is_checkbox: bool, text: &str) -> NSSize {
        let key = (is_checkbox, text.to_owned());
        if let Some(size) = self.sizes.borrow().get(&key) {
            return *size;
        }
        let ruler = if is_checkbox {
            &self.checkbox
        } else {
            self.button.setBezelStyle(bezel(text, false));
            &self.button
        };
        ruler.setTitle(&NSString::from_str(text));
        remember(&self.sizes, key, ruler.intrinsicContentSize())
    }

    /// A new Button.
    fn new_button(&self, listener: &Listener) -> Retained<NSButton> {
        let button = sys::button_like(&self.button);
        button.setTitle(&NSString::new());
        prepare(&button);
        sys::tell_of(&button, listener, false);
        button
    }

    /// A new Checkbox.
    fn new_checkbox(&self, listener: &Listener) -> Retained<NSButton> {
        let checkbox = sys::button_like(&self.checkbox);
        checkbox.setTitle(&NSString::new());
        prepare(&checkbox);
        sys::tell_of(&checkbox, listener, true);
        checkbox
    }
}

fn prepare(control: &NSControl) {
    // Neither the locale nor the text decides on the direction.
    control.setUserInterfaceLayoutDirection(NSUserInterfaceLayoutDirection::LeftToRight);
    control.setBaseWritingDirection(NSWritingDirection::LeftToRight);
}

pub(crate) fn new_button(
    main: MainThreadMarker,
    listener: Option<&Listener>,
) -> Retained<NSButton> {
    let button = sys::new_button(main, listener);
    prepare(&button);
    button
}

fn new_checkbox(main: MainThreadMarker) -> Retained<NSButton> {
    let checkbox = sys::new_checkbox(main);
    prepare(&checkbox);
    checkbox.setAllowsMixedState(false);
    // Only at a line break in the text, like a Button.
    checkbox.setLineBreakMode(NSLineBreakMode::ByClipping);
    checkbox
}

fn new_select(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<NSPopUpButton> {
    let select = sys::new_select(main, listener);
    prepare(&select);
    select.setAlignment(NSTextAlignment::Left);
    select.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    select
}

/// The label and the switch of a Toggle, in one view.
fn new_toggle(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<ToggleView> {
    let label = new_label(main);
    wrap(&label, false);
    // The switch tells a screen reader of the text.
    if let Some(cell) = label.cell() {
        cell.setAccessibilityElement(false);
    }
    label.setHidden(true);
    let switch = sys::new_switch(main, listener);
    prepare(&switch);
    ToggleView::new(main, label, switch)
}

/// A line, across or upright as its frame is.
fn new_separator(main: MainThreadMarker) -> Retained<NSBox> {
    let line = NSBox::new(main);
    line.setBoxType(NSBoxType::Separator);
    line
}

/// A bar that shows how much of something is done, or that it goes on.
fn new_progress_bar(main: MainThreadMarker) -> Retained<NSProgressIndicator> {
    let bar = NSProgressIndicator::new(main);
    bar.setIndeterminate(false);
    bar.setMinValue(0.0);
    bar.setMaxValue(1.0);
    bar.setDisplayedWhenStopped(true);
    bar.setUserInterfaceLayoutDirection(NSUserInterfaceLayoutDirection::LeftToRight);
    bar
}

/// Writes the numbers of a Slider or a ProgressBar into its view.
fn show_numbers(native: &Native, range: Range) {
    match native {
        Native::Slider(slider) => slider.show(range.steps(), range.number),
        Native::ProgressBar(bar) => {
            bar.setIndeterminate(range.indeterminate);
            if !range.indeterminate {
                bar.setDoubleValue(progress_shown(range.number, range.maximum));
            }
        }
        _ => {}
    }
}

fn new_input(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<TextField> {
    let input = TextField::new(main, listener);
    prepare(&input);
    input.setAlignment(NSTextAlignment::Left);
    input.setUsesSingleLineMode(true);
    if let Some(cell) = input.cell() {
        // It goes along with the caret instead of beginning a new line.
        cell.setScrollable(true);
        // Its action is for Return alone, not for leaving it.
        cell.setSendsActionOnEndEditing(false);
    }
    input
}

pub(crate) fn new_label(main: MainThreadMarker) -> Retained<NSTextField> {
    let label = sys::new_label(main);
    prepare(&label);
    label.setAlignment(NSTextAlignment::Left);
    label
}

pub(crate) fn wrap(label: &NSTextField, wraps: bool) {
    if let Some(cell) = label.cell() {
        cell.setUsesSingleLineMode(false);
        cell.setWraps(wraps);
        cell.setLineBreakMode(match wraps {
            true => NSLineBreakMode::ByWordWrapping,
            false => NSLineBreakMode::ByClipping,
        });
    }
}

impl Control {
    /// Makes a control. It is in no window yet, and has no size.
    pub fn new(
        main: MainThreadMarker,
        kind: WidgetKind,
        node: NodeId,
        look: Look,
        listener: &Listener,
        rulers: &Rulers,
    ) -> Control {
        let native = match kind {
            WidgetKind::Button => Native::Button(rulers.new_button(listener)),
            WidgetKind::Checkbox => Native::Checkbox(rulers.new_checkbox(listener)),
            WidgetKind::Toggle => Native::Toggle(new_toggle(main, Some(listener))),
            WidgetKind::Separator => Native::Separator(new_separator(main)),
            WidgetKind::Slider => {
                let slider = SliderView::new(main, Some(listener));
                prepare(&slider);
                Native::Slider(slider)
            }
            WidgetKind::ProgressBar => Native::ProgressBar(new_progress_bar(main)),
            WidgetKind::Image => Native::Image(ImageView::new(main)),
            WidgetKind::TextInput => Native::TextInput(new_input(main, Some(listener))),
            WidgetKind::TextArea => Native::TextArea(AreaFrame::new(main, Some(listener))),
            WidgetKind::Select => Native::Select(new_select(main, Some(listener))),
            WidgetKind::RadioGroup => Native::RadioGroup(RadioView::new(main)),
            WidgetKind::NativeHost => Native::Host(HostView::new(main)),
            WidgetKind::ScrollView => Native::View(ScrollingView::new(main, listener)),
            WidgetKind::List => Native::View(ScrollingView::new_list(main, listener)),
            WidgetKind::Table => Native::Table(TableFrame::new(main, listener, node)),
            WidgetKind::Tabs => Native::Tabs(TabsView::new(main, listener)),
            WidgetKind::Tab => Native::Page(PageView::new(main, listener, node)),
            _ => Native::Label(new_label(main)),
        };
        native.view().setHidden(true);
        let mut control = Control {
            native,
            inside: None,
            place: NSRect::ZERO,
            frame: NSRect::ZERO,
            is_visible: false,
            runs: false,
            look: Look {
                text: String::new(),
                wraps: false,
                style: TextStyle::Body,
                is_primary: false,
                is_in_program: false,
                is_upright: false,
                is_enabled: true,
                range: Range::default(),
                axis: ScrollAxis::Vertical,
                placeholder: String::new(),
                label: String::new(),
                description: String::new(),
                options: Strings::default(),
            },
            needs: Needs::default(),
        };
        if let Native::Label(label) = &control.native {
            wrap(label, false);
        }
        if let Native::TextArea(frame) = &control.native {
            frame.set_wrap(false);
        }
        control.update(look, listener);
        control
    }

    /// Writes what has changed into the control.
    pub fn update(&mut self, new: Look, listener: &Listener) {
        let old = std::mem::replace(&mut self.look, new);
        let new = &self.look;
        // Each time, as the user moves a Slider without the old look knowing of it.
        show_numbers(&self.native, new.range);
        if old == *new {
            return;
        }
        if old.text != new.text
            || old.wraps != new.wraps
            || old.options != new.options
            || old.style != new.style
        {
            self.needs = Needs::default();
        }
        if old.text != new.text {
            let text = NSString::from_str(&new.text);
            match &self.native {
                Native::Label(label) => label.setStringValue(&text),
                Native::Button(button) | Native::Checkbox(button) => button.setTitle(&text),
                Native::Toggle(toggle) => {
                    toggle.label().setStringValue(&text);
                    toggle.label().setHidden(new.text.is_empty());
                }
                Native::TextInput(_)
                | Native::TextArea(_)
                | Native::Select(_)
                | Native::RadioGroup(_)
                | Native::Host(_)
                | Native::View(_)
                | Native::Table(_)
                | Native::Tabs(_)
                | Native::Page(_)
                | Native::Separator(_)
                | Native::Slider(_)
                | Native::Image(_)
                | Native::ProgressBar(_) => {}
            }
        }
        if old.is_primary != new.is_primary && self.inside.is_some() {
            match new.is_in_program {
                true => self.native.tint(new.is_primary),
                false => self.native.color(new.is_primary),
            }
        }
        if let Native::Select(select) = &self.native
            && old.options != new.options
        {
            // Its items would change under the pointer.
            sys::close_menu(select);
            sys::fill_menu(select, &new.options);
        }
        if let Native::RadioGroup(group) = &self.native
            && (old.options != new.options || old.is_enabled != new.is_enabled)
        {
            show_radios(group, &new.options, new.is_enabled, listener);
        }
        if let Native::TextInput(input) = &self.native
            && old.placeholder != new.placeholder
        {
            input.setPlaceholderString(Some(&NSString::from_str(&new.placeholder)));
        }
        if let Native::Label(label) = &self.native
            && old.wraps != new.wraps
        {
            wrap(label, new.wraps);
        }
        if let Native::Label(label) = &self.native
            && old.style != new.style
        {
            sys::set_style(label, new.style);
        }
        if let Native::TextArea(frame) = &self.native
            && old.wraps != new.wraps
        {
            frame.set_wrap(new.wraps);
        }
        if let Native::View(view) = &self.native
            && old.axis != new.axis
        {
            view.set_axis(new.axis);
        }
        if old.is_enabled != new.is_enabled {
            if let Some(control) = self.native.control() {
                control.setEnabled(new.is_enabled);
            }
            match &self.native {
                // It would keep its colour otherwise.
                Native::Label(label) => colour(label, new.is_enabled),
                Native::Toggle(toggle) => colour(toggle.label(), new.is_enabled),
                Native::Host(host) => host.set_enabled(new.is_enabled),
                Native::Table(table) => table.table().show_cells(None),
                Native::TextArea(frame) => frame.area().set_enabled(new.is_enabled),
                Native::View(view) if view.content().is_list() => {
                    view.content().set_takes_focus(new.is_enabled);
                }
                _ => {}
            }
        }
        if let Native::Host(host) = &self.native
            && (&old.label, &old.description) != (&new.label, &new.description)
        {
            // A group around what the view of the application tells, if it has a name.
            let is_named = !(new.label.is_empty() && new.description.is_empty());
            sys::make_group(host, is_named);
            host.setAccessibilityLabel(name(&new.label).as_deref());
            host.setAccessibilityHelp(name(&new.description).as_deref());
        }
        if let Native::Image(image) = &self.native {
            image.name(&new.label, &new.description);
        }
        if let Native::Page(page) = &self.native {
            // As its tab. What that is described with is said there.
            let text = if new.label.is_empty() {
                one_line(&new.text)
            } else {
                new.label.clone()
            };
            page.setAccessibilityLabel(name(&text).as_deref());
        }
        // The switch of a Toggle has its text for a name.
        if let Native::Toggle(toggle) = &self.native {
            if (&old.label, &old.text) != (&new.label, &new.text) {
                let text = if new.label.is_empty() {
                    &new.text
                } else {
                    &new.label
                };
                toggle.switch().setAccessibilityLabel(name(text).as_deref());
            }
            if old.description != new.description {
                let help = name(&new.description);
                toggle.switch().setAccessibilityHelp(help.as_deref());
            }
        } else if let Native::ProgressBar(_)
        | Native::View(_)
        | Native::Table(_)
        | Native::TextArea(_)
        | Native::RadioGroup(_) = &self.native
        {
            let view: &NSView = match &self.native {
                Native::Table(table) => table.table(),
                Native::TextArea(frame) => frame.area(),
                Native::View(view) if view.content().is_list() => view.content(),
                _ => self.native.view(),
            };
            if old.label != new.label {
                view.setAccessibilityLabel(name(&new.label).as_deref());
            }
            if old.description != new.description {
                view.setAccessibilityHelp(name(&new.description).as_deref());
            }
        } else if let Some(cell) = self.native.control().and_then(NSControl::cell) {
            // What a screen reader gets to see of such a control is its cell.
            if old.label != new.label {
                cell.setAccessibilityLabel(name(&new.label).as_deref());
            }
            if old.description != new.description {
                cell.setAccessibilityHelp(name(&new.description).as_deref());
            }
        }
    }

    /// Has a ProgressBar that is indeterminate move while it can be seen, and
    /// stops it else.
    pub fn animate(&mut self, is_window_shown: bool) {
        let Native::ProgressBar(bar) = &self.native else {
            return;
        };
        let is_seen = is_window_shown && self.is_visible && self.inside.is_some();
        let runs = self.look.range.indeterminate && is_seen;
        if runs != self.runs {
            self.runs = runs;
            sys::animate(bar, runs);
        }
    }

    /// Forgets what AppKit has said of the size.
    pub fn measure_again(&mut self, rulers: &Rulers) {
        self.needs = Needs::default();
        if let Native::Label(label) = &self.native
            && self.look.style != TextStyle::Body
        {
            sys::set_font(label, self.look.style);
        }
        self.place(self.place, rulers);
    }

    /// Puts the control at the frame of its node.
    pub fn place(&mut self, place: NSRect, rulers: &Rulers) {
        self.place = place;
        let mut shown = place;
        match &self.native {
            // What does not fit is shown beyond the frame of the node, for which
            // the control has to be larger. The text begins at the same place.
            Native::Label(_) => {
                let (least, natural) = self.widths(rulers);
                let needed = if self.look.wraps { least } else { natural };
                shown.size.width = shown.size.width.max(needed);
                shown.size.height = shown
                    .size
                    .height
                    .max(self.label_height(place.size.width, rulers));
            }
            // AppKit draws the line along the longer side of the box, so a box
            // that is thicker than the line would have it lie the wrong way.
            Native::Separator(_) => shown = line_in(place, self.look.is_upright),
            // A bar of one height, in the middle of a higher frame.
            Native::ProgressBar(_) => {
                let height = self.natural_size(rulers).height.min(place.size.height);
                shown.origin.y += ((place.size.height - height) / 2.0).floor();
                shown.size.height = height;
            }
            Native::Button(button) => {
                let is_high = place.size.height > self.natural_size(rulers).height + 0.5;
                let bezel = bezel(&self.look.text, is_high);
                if button.bezelStyle() != bezel {
                    button.setBezelStyle(bezel);
                }
            }
            // What is beyond its frame is not to lie over a neighbour. A group that
            // has room is not cut, which would take from the ring of the focus.
            Native::RadioGroup(group) => {
                let natural = self.natural_size(rulers);
                let is_cut = natural.width > place.size.width || natural.height > place.size.height;
                group.setClipsToBounds(is_cut);
            }
            Native::Select(select) => {
                let is_high = place.size.height > self.natural_size(rulers).height + 0.5;
                select.setBezelStyle(bezel(&self.look.text, is_high));
            }
            _ => {}
        }
        let view = self.native.view();
        let mut frame = view.frameForAlignmentRect(shown);
        if view.frame() != frame {
            view.setFrame(frame);
        }
        // The margins of a box depend on the way its line lies, which its frame has
        // just decided, so they are asked for again.
        if matches!(self.native, Native::Separator(_)) {
            frame = view.frameForAlignmentRect(shown);
            view.setFrame(frame);
        }
        if let Native::Toggle(toggle) = &self.native {
            arrange(toggle, shown.size);
        }
        if let Native::TextArea(area) = &self.native {
            area.fill();
        }
        if let Native::RadioGroup(group) = &self.native {
            arrange_radios(group, shown.size.width, radio_height(&rulers.radio));
        }
        if let Native::Tabs(tabs) = &self.native {
            tabs.arrange();
        }
        self.frame = frame;
    }

    /// Where the control is, as the frame of its node: with what AppKit has, not
    /// with what it was asked for.
    pub fn seen(&self) -> NSRect {
        let view = self.native.view();
        let frame = view.frame();
        if frame == self.frame {
            self.place
        } else {
            view.alignmentRectForFrame(frame)
        }
    }

    /// The answer to the core's question about a leaf.
    pub fn measure(&self, request: MeasureRequest, scale: Scale, rulers: &Rulers) -> Size {
        let width = match (&self.native, request) {
            // Only the row of tabs: the core knows the pages.
            (Native::Tabs(tabs), _) => tabs.natural_width(),
            (Native::Label(_), MeasureRequest::MinContent) => self.widths(rulers).0,
            (Native::Label(_), MeasureRequest::MaxContent) => self.widths(rulers).1,
            (Native::Label(_), MeasureRequest::Width(width)) => {
                let height = self.label_height(scale.down(width), rulers);
                return Size { width, height };
            }
            _ => return logical(self.natural_size(rulers)),
        };
        Size { width, height: 0.0 }
    }

    /// The size that the control needs to be shown completely at its current width.
    pub fn content_size(&self, rulers: &Rulers) -> Size {
        match &self.native {
            Native::Label(_) => {
                let (least, natural) = self.widths(rulers);
                Size {
                    width: if self.look.wraps { least } else { natural },
                    height: self.label_height(self.place.size.width, rulers),
                }
            }
            // It scrolls a text that is longer.
            Native::TextInput(_) => Size {
                width: self.place.size.width,
                height: self.natural_size(rulers).height,
            },
            Native::Slider(_) | Native::ProgressBar(_) => Size {
                width: self.place.size.width,
                height: self.natural_size(rulers).height,
            },
            // They scroll in both directions.
            Native::Table(_) | Native::TextArea(_) => logical(self.place.size),
            Native::Host(_)
            | Native::View(_)
            | Native::Tabs(_)
            | Native::Page(_)
            | Native::Separator(_)
            | Native::Image(_) => logical(self.place.size),
            Native::Button(_)
            | Native::Checkbox(_)
            | Native::Toggle(_)
            | Native::Select(_)
            | Native::RadioGroup(_) => logical(self.natural_size(rulers)),
        }
    }

    fn widths(&self, rulers: &Rulers) -> (f64, f64) {
        *self.needs.widths.get_or_init(|| match &self.native {
            Native::Label(label) => {
                if self.look.wraps {
                    return rulers.text_widths(label, &self.look);
                }
                let natural = text_size(label, MAX_SIZE).width;
                (natural, natural)
            }
            _ => (0.0, 0.0),
        })
    }

    /// That of a control but a Label, whatever frame it has.
    fn natural_size(&self, rulers: &Rulers) -> NSSize {
        *self.needs.natural.get_or_init(|| {
            let size = match &self.native {
                Native::Button(_) => rulers.button_size(false, &self.look.text),
                Native::Checkbox(_) => rulers.button_size(true, &self.look.text),
                Native::TextInput(_) => {
                    NSSize::new(INPUT_WIDTH, rulers.input.intrinsicContentSize().height)
                }
                Native::TextArea(_) => {
                    NSSize::new(INPUT_WIDTH, sys::area_height(rulers.label.mtm()))
                }
                // The button is as wide as its widest item, whichever is chosen.
                Native::Select(_) => {
                    sys::fill_menu(&rulers.select, &self.look.options);
                    rulers.select.intrinsicContentSize()
                }
                // As wide as the widest option, and as high as all.
                Native::RadioGroup(_) => {
                    let ruler = &rulers.radio;
                    let width = self.look.options.iter().map(|option| {
                        ruler.setTitle(&NSString::from_str(option));
                        ruler.intrinsicContentSize().width
                    });
                    let width = width.fold(0.0, f64::max);
                    let count = self.look.options.len() as f64;
                    let height =
                        count * radio_height(ruler) + (count - 1.0).max(0.0) * RADIO_SPACING;
                    NSSize::new(width, height)
                }
                Native::Toggle(toggle) => {
                    let switch = switch_size(toggle.switch());
                    match self.look.text.is_empty() {
                        true => switch,
                        false => {
                            let text = text_size(toggle.label(), MAX_SIZE);
                            let width = text.width + SPACING + switch.width;
                            NSSize::new(width, text.height.max(switch.height))
                        }
                    }
                }
                Native::Separator(_) => NSSize::new(LINE, LINE),
                Native::Slider(_) => {
                    NSSize::new(BAR_WIDTH, rulers.slider.intrinsicContentSize().height)
                }
                Native::ProgressBar(_) => {
                    NSSize::new(BAR_WIDTH, rulers.progress.intrinsicContentSize().height)
                }
                // The size of an Image is that of its file.
                Native::Label(_)
                | Native::Image(_)
                | Native::Host(_)
                | Native::View(_)
                | Native::Tabs(_)
                | Native::Page(_)
                | Native::Table(_) => NSSize::ZERO,
            };
            NSSize::new(size.width.ceil(), size.height.ceil())
        })
    }

    /// The height of a Label whose node has this width.
    fn label_height(&self, width: f64, rulers: &Rulers) -> f64 {
        let Native::Label(label) = &self.native else {
            return 0.0;
        };
        // AppKit would break a word that has no room on a line.
        let width = width.max(self.widths(rulers).0);
        if let Some((known, height)) = self.needs.height.get()
            && known == width
        {
            return height;
        }
        let height = text_size(label, width).height;
        self.needs.height.set(Some((width, height)));
        height
    }
}

/// The height of one radio button, whatever its text.
fn radio_height(ruler: &NSButton) -> f64 {
    ruler.setTitle(&NSString::from_str("A"));
    ruler.intrinsicContentSize().height.ceil()
}

fn colour(label: &NSTextField, is_enabled: bool) {
    label.setTextColor(Some(&*match is_enabled {
        true => NSColor::labelColor(),
        false => NSColor::disabledControlTextColor(),
    }));
}

/// What a switch takes, as the frame of a node.
fn switch_size(switch: &NSSwitch) -> NSSize {
    let size = NSRect::new(NSPoint::ZERO, switch.intrinsicContentSize());
    switch.alignmentRectForFrame(size).size
}

/// Puts the switch of a Toggle at the right end, and its text at the left, which is
/// cut off before the switch.
fn arrange(toggle: &ToggleView, size: NSSize) {
    let middle = |height: f64| ((size.height - height) / 2.0).floor();
    let switch = toggle.switch();
    let own = switch_size(switch);
    let corner = NSPoint::new((size.width - own.width).max(0.0), middle(own.height));
    switch.setFrame(switch.frameForAlignmentRect(NSRect::new(corner, own)));
    let label = toggle.label();
    let text = text_size(label, MAX_SIZE);
    let width = text.width.min(size.width - own.width - SPACING).max(0.0);
    let place = NSRect::new(
        NSPoint::new(0.0, middle(text.height)),
        NSSize::new(width, text.height),
    );
    label.setFrame(label.frameForAlignmentRect(place));
}

/// The line in the middle of the frame of a Separator, which may be thicker.
fn line_in(frame: NSRect, is_upright: bool) -> NSRect {
    let mut line = frame;
    let (start, extent) = match is_upright {
        true => (&mut line.origin.x, &mut line.size.width),
        false => (&mut line.origin.y, &mut line.size.height),
    };
    let thickness = extent.min(LINE);
    *start += ((*extent - thickness) / 2.0).floor();
    *extent = thickness;
    line
}

fn name(text: &str) -> Option<Retained<NSString>> {
    (!text.is_empty()).then(|| NSString::from_str(text))
}

/// The size of the text of a Label at a width of its node, in whole points.
pub(crate) fn text_size(label: &NSTextField, width: f64) -> NSSize {
    let Some(cell) = label.cell() else {
        return NSSize::ZERO;
    };
    // The control has a little space beside the text, which is not a part of the
    // frame of the node.
    let bounds = NSSize::new(width, ENDLESS);
    let bounds = label.frameForAlignmentRect(NSRect::new(NSPoint::ZERO, bounds));
    let bounds = NSRect::new(NSPoint::ZERO, bounds.size);
    let size = NSRect::new(NSPoint::ZERO, cell.cellSizeForBounds(bounds));
    let size = label.alignmentRectForFrame(size).size;
    NSSize::new(size.width.ceil().max(0.0), size.height.ceil().max(0.0))
}

/// The look for a text and for a frame that is higher than a button is by itself, also
/// than that of a Select. The usual button of macOS has one height and one line: it would lie in the middle
/// of a higher frame, smaller than its node.
fn bezel(text: &str, is_high: bool) -> NSBezelStyle {
    if is_high || text.contains(['\n', '\r']) {
        NSBezelStyle::FlexiblePush
    } else {
        NSBezelStyle::Push
    }
}

/// The frame of a control whose node has this corner and this frame, on the pixels of
/// the screen.
pub(crate) fn area(scale: Scale, corner: (f64, f64), frame: Rect) -> NSRect {
    let mut area = whole_area(scale, corner, frame);
    area.size.width = area.size.width.min(MAX_SIZE);
    area.size.height = area.size.height.min(MAX_SIZE);
    area
}

/// A frame of the core that has this corner, on the pixels of the screen, however large
/// it is.
pub(crate) fn whole_area(scale: Scale, (left, top): (f64, f64), frame: Rect) -> NSRect {
    let (x, y) = (scale.edge(left), scale.edge(top));
    let width = scale.edge(left + frame.width) - x;
    let height = scale.edge(top + frame.height) - y;
    NSRect::new(
        NSPoint::new(x, y),
        NSSize::new(width.max(0.0), height.max(0.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Else a Label with much text adds a copy of it for each step in which it grows.
    #[test]
    fn a_long_text_is_not_remembered() {
        let known = RefCell::default();
        for text in ["short".to_owned(), "long ".repeat(1_000)] {
            remember(&known, (TextStyle::Body, text), (0.0, 0.0));
        }
        let texts = known.into_inner().into_keys().map(|(_, text)| text);
        let texts: Vec<String> = texts.collect();
        assert_eq!(texts, ["short"]);
    }
}
