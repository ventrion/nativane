//! The TextArea: what the user writes, what the application writes, where it stays
//! scrolled to, its keys, the wheel and its size.

use std::ops::Range;
use std::time::Instant;

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSEventModifierFlags, NSFocusRingType, NSPasteboard,
    NSPasteboardTypeRTF, NSPasteboardTypeString, NSScrollView, NSScrollerStyle, NSTextInputClient,
    NSTextView,
};
use nativane_core::{Action, ActionError, Align, EventKind, NodeId, PropertyId, WidgetKind};
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AnyThread, define_class, msg_send, sel};
use objc2_foundation::{NSData, NSNotFound, NSPoint, NSRange, NSString};

use crate::list::list_of;
use crate::scrolling::Bars;
use crate::support::{Key, RETURN, TAB, Ui, handled, is_ink, wheel};
use crate::text_input::change;

crate::tests![
    typing_and_return_make_lines,
    tab_leaves_it_and_escape_closes_the_dialog,
    nothing_changes_what_is_typed,
    a_pasted_text_is_plain_and_is_taken_back_at_once,
    line_breaks_of_a_paste_become_line_feeds_and_can_be_taken_back,
    a_value_of_the_application_keeps_the_caret_and_ends_undo,
    typing_goes_on_where_it_was_after_a_handler_rewrites,
    what_is_composed_is_no_text_yet,
    it_stays_scrolled_where_it_was_when_the_application_writes,
    it_stays_scrolled_when_a_view_around_it_cuts_it_off,
    bars_that_take_room_leave_no_empty_places_to_scroll_to,
    it_scrolls_with_the_keys_that_move_no_caret,
    the_wheel_scrolls_the_text_and_else_the_view_around_it,
    other_bars_and_another_wrap_break_the_lines_anew,
    it_has_the_size_of_four_lines_and_then_that_of_its_frame,
    it_can_be_read_when_dark_and_when_disabled,
    the_ring_of_the_focus_is_in_view,
    a_screen_reader_has_its_name_and_its_text,
    it_is_a_text_field_in_the_row_of_a_list,
    times_of_a_text,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const CONTROL: NSEventModifierFlags = NSEventModifierFlags::Control;
const OPTION: NSEventModifierFlags = NSEventModifierFlags::Option;
const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;
const ESCAPE: Key = Key("\u{1b}", 53);

fn lines(count: usize) -> String {
    (0..count).map(|line| format!("line {line}\n")).collect()
}

fn area(ui: &Ui, value: &str) -> NodeId {
    let area = ui.node(WidgetKind::TextArea, &[(PropertyId::Value, value.into())]);
    ui.set(area, PropertyId::AccessibleLabel, "Notes");
    area
}

/// A window with a TextArea that has the focus, and notes its changes.
fn focused(value: &str) -> (Ui, NodeId, NodeId) {
    let ui = Ui::new();
    let area = area(&ui, value);
    let (window, _) = ui.window(&[area]);
    ui.listen(area, EventKind::Change);
    handled(ui.app.focus(area));
    ui.settle();
    (ui, window, area)
}

fn frame(ui: &Ui, area: NodeId) -> Retained<NSScrollView> {
    ui.view(area).downcast().unwrap()
}

pub fn text(ui: &Ui, area: NodeId) -> Retained<NSTextView> {
    let text = frame(ui, area).documentView().unwrap();
    text.downcast().unwrap()
}

fn shown(ui: &Ui, area: NodeId) -> String {
    text(ui, area).string().to_string()
}

pub fn selection(ui: &Ui, area: NodeId) -> Range<usize> {
    let range = NSTextInputClient::selectedRange(&*text(ui, area));
    range.location..range.location + range.length
}

pub fn select(ui: &Ui, area: NodeId, range: Range<usize>) {
    text(ui, area).setSelectedRange(NSRange::new(range.start, range.len()));
}

fn write(ui: &Ui, area: NodeId, value: &str) {
    ui.set(area, PropertyId::Value, value);
    ui.settle();
    assert_eq!(shown(ui, area), value);
}

/// Does what an input method does with a key, `true` for what it still composes.
fn put(ui: &Ui, area: NodeId, new: &str, is_marked: bool) {
    let (new, text) = (NSString::from_str(new), text(ui, area));
    let place = NSRange::new(NSNotFound as usize, 0);
    let caret = NSRange::new(new.length(), 0);
    // SAFETY: the text is a string.
    unsafe {
        if is_marked {
            NSTextInputClient::setMarkedText_selectedRange_replacementRange(
                &*text, &new, caret, place,
            );
        } else {
            NSTextInputClient::insertText_replacementRange(&*text, &new, place);
        }
    }
}

fn undo(ui: &Ui, area: NodeId) {
    // SAFETY: the action takes the sender.
    unsafe { text(ui, area).tryToPerform_with(sel!(undo:), None) };
    ui.settle();
}

fn position(ui: &Ui, area: NodeId) -> f64 {
    frame(ui, area).contentView().bounds().origin.y
}

fn scroll_to(ui: &Ui, area: NodeId, position_wanted: f64) {
    let frame = frame(ui, area);
    let clip = frame.contentView();
    clip.scrollToPoint(NSPoint::new(0.0, position_wanted));
    frame.reflectScrolledClipView(&clip);
    assert_eq!(position(ui, area), position_wanted);
}

fn typing_and_return_make_lines() {
    let (ui, window, area) = focused("");
    ui.press(window, NONE, Key("a", 0));
    ui.press(window, NONE, RETURN);
    ui.press(window, NONE, Key("é", 14));
    let expected = ["a", "a\n", "a\né"].map(|value| change(area, value));
    assert_eq!(ui.events(3), expected);
    // AppKit has other characters for some of these. The last is on the keypad.
    let mut text = "a\né".to_owned();
    for (held, key) in [
        (CONTROL, RETURN),
        (OPTION, RETURN),
        (SHIFT, RETURN),
        (NONE, Key("\u{3}", 76)),
        (CONTROL, Key("\u{3}", 76)),
    ] {
        ui.press(window, held, key);
        text.push('\n');
        assert_eq!(ui.events(1), [change(area, &text)], "{held:?}");
    }
    ui.press(window, OPTION, TAB);
    ui.press(window, CONTROL, Key("\t", 34));
    ui.settle();
    assert_eq!(ui.take_events(), []);
    assert!(ui.is_focused(area));
    // One change for what is typed over a selection.
    select(&ui, area, 1..text.encode_utf16().count());
    ui.press(window, NONE, Key("b", 11));
    assert_eq!(ui.events(1), [change(area, "ab")]);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    let action = Action::SetValue("new\r\ntext".into());
    ui.app.perform(area, &action).unwrap();
    assert_eq!(ui.events(1), [change(area, "new\ntext")]);
    ui.app.perform(area, &action).unwrap();
    ui.settle();
    assert_eq!(ui.take_events(), []);
    ui.set(area, PropertyId::Enabled, false);
    let refused = ui.app.perform(area, &action);
    assert_eq!(refused, Err(ActionError::Disabled));
}

fn tab_leaves_it_and_escape_closes_the_dialog() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    let input = ui.node(WidgetKind::TextInput, &[]);
    let area = area(&ui, "word");
    let save = ui.text(WidgetKind::Button, "Save");
    ui.set(save, PropertyId::Primary, true);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    for (parent, child) in [
        (column, input),
        (column, area),
        (column, save),
        (dialog, column),
    ] {
        ui.app.append(parent, child).unwrap();
    }
    ui.app.open(dialog, window).unwrap();
    for (node, event) in [
        (area, EventKind::Change),
        (save, EventKind::Click),
        (dialog, EventKind::Closed),
    ] {
        ui.listen(node, event);
    }
    handled(ui.app.focus(input));
    ui.settle();
    ui.press(dialog, NONE, TAB);
    ui.settle();
    assert!(ui.is_focused(area));
    ui.press(dialog, SHIFT, Key("\u{19}", 48));
    ui.settle();
    assert!(ui.is_focused(input));
    ui.press(dialog, NONE, TAB);
    ui.settle();
    select(&ui, area, 4..4);
    ui.press(dialog, NONE, TAB);
    ui.settle();
    assert!(!ui.is_focused(area));
    handled(ui.app.focus(area));
    ui.settle();
    ui.press(dialog, NONE, RETURN);
    assert_eq!(ui.events(1), [change(area, "word\n")]);
    ui.press(dialog, NONE, ESCAPE);
    assert_eq!(ui.events(1), [(dialog, EventKind::Closed, None)]);
}

/// Whatever the settings of the user are.
fn nothing_changes_what_is_typed() {
    let (ui, window, area) = focused("");
    let typed = "\"it's\" -- (c) teh www.example.org 1+1= ...";
    for place in 0..typed.len() {
        ui.press(window, NONE, Key(typed.get(place..place + 1).unwrap(), 0));
    }
    ui.press(window, NONE, RETURN);
    ui.settle();
    assert_eq!(shown(&ui, area), format!("{typed}\n"));
    let text = text(&ui, area);
    let found = [
        text.isAutomaticQuoteSubstitutionEnabled(),
        text.isAutomaticDashSubstitutionEnabled(),
        text.isAutomaticTextReplacementEnabled(),
        text.isAutomaticSpellingCorrectionEnabled(),
        text.isAutomaticLinkDetectionEnabled(),
        text.isAutomaticDataDetectionEnabled(),
        text.smartInsertDeleteEnabled(),
        text.isRichText(),
    ];
    assert_eq!(found, [false; 8]);
}

fn a_pasted_text_is_plain_and_is_taken_back_at_once() {
    let (ui, _, area) = focused("[]");
    let font = text(&ui, area).font();
    // That of this process alone.
    let board = NSPasteboard::generalPasteboard();
    // SAFETY: constants of the system.
    let (plain, rich) = unsafe { (NSPasteboardTypeString, NSPasteboardTypeRTF) };
    let paste = || {
        select(&ui, area, 1..1);
        // SAFETY: the action takes the sender.
        unsafe { text(&ui, area).paste(None) };
    };
    board.clearContents();
    board.setString_forType(&NSString::from_str("a\r\nb\rc\nd"), plain);
    paste();
    assert_eq!(ui.events(1), [change(area, "[a\nb\nc\nd]")]);
    assert_eq!(selection(&ui, area), 8..8);
    undo(&ui, area);
    assert_eq!(ui.events(1), [change(area, "[]")]);
    board.clearContents();
    let bold = br"{\rtf1\ansi{\fonttbl\f0 Courier;}\f0\fs60\b big\par text}";
    board.setData_forType(Some(&NSData::with_bytes(bold)), rich);
    board.setString_forType(&NSString::from_str("big\ntext"), plain);
    paste();
    assert_eq!(ui.events(1), [change(area, "[big\ntext]")]);
    assert_eq!(text(&ui, area).font(), font);
    board.clearContents();
}

define_class!(
    /// Has the answer to the one question that the backend has for a clipboard, also where
    /// the process has no way to a real one.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    struct Board;

    impl Board {
        #[unsafe(method_id(stringForType:))]
        fn string_for_type(&self, _: &NSString) -> Option<Retained<NSString>> {
            Some(NSString::from_str("a\r\nb\rc\nd"))
        }
    }
);

fn line_breaks_of_a_paste_become_line_feeds_and_can_be_taken_back() {
    let (ui, _, area) = focused("[-]");
    select(&ui, area, 1..2);
    // SAFETY: the initializer of `NSObject`, and the method for a paste, which asks the
    // board for nothing but its text.
    let is_read: bool = unsafe {
        let board: Retained<Board> = msg_send![super(Board::alloc().set_ivars(())), init];
        msg_send![
            &*text(&ui, area),
            readSelectionFromPasteboard: &*board,
            type: NSPasteboardTypeString,
        ]
    };
    assert!(is_read);
    assert_eq!(ui.events(1), [change(area, "[a\nb\nc\nd]")]);
    assert_eq!(selection(&ui, area), 8..8);
    undo(&ui, area);
    assert_eq!(ui.events(1), [change(area, "[-]")]);
}

fn a_value_of_the_application_keeps_the_caret_and_ends_undo() {
    let (ui, window, area) = focused("one\ntwo");
    // The same: not even the selection goes.
    select(&ui, area, 2..6);
    ui.set(area, PropertyId::Value, "one\r\ntwo");
    ui.settle();
    assert_eq!(selection(&ui, area), 2..6);
    write(&ui, area, "zero\none");
    assert_eq!(selection(&ui, area), 6..6);
    // At the beginning of a selection, where the user has drawn it to.
    select(&ui, area, 6..6);
    // SAFETY: the action takes the sender.
    unsafe { text(&ui, area).tryToPerform_with(sel!(moveLeftAndModifySelection:), None) };
    assert_eq!(selection(&ui, area), 5..6);
    // Characters count, and not their units.
    write(&ui, area, "🙂🙂\none");
    assert_eq!(selection(&ui, area), 7..7);
    select(&ui, area, 6..6);
    write(&ui, area, "zero\none\ntwo");
    assert_eq!(selection(&ui, area), 4..4);
    select(&ui, area, 12..12);
    write(&ui, area, "ze");
    assert_eq!(selection(&ui, area), 2..2);
    write(&ui, area, "");
    write(&ui, area, "ze");
    assert_eq!(ui.take_events(), []);

    ui.press(window, NONE, Key("d", 2));
    assert_eq!(ui.events(1), [change(area, "zed")]);
    write(&ui, area, "zede");
    undo(&ui, area);
    assert_eq!(shown(&ui, area), "zede");
    assert_eq!(ui.take_events(), []);
    ui.press(window, NONE, Key("f", 3));
    assert_eq!(ui.events(1), [change(area, "zedef")]);
    undo(&ui, area);
    assert_eq!(ui.events(1), [change(area, "zede")]);
    // The font is that of a text field after all of this.
    let size = text(&ui, area).font().unwrap().pointSize();
    assert_eq!(size, 13.0);
}

fn typing_goes_on_where_it_was_after_a_handler_rewrites() {
    let (ui, window, area) = focused(&lines(300));
    let count = crate::text_input::rewrite(&ui, area, str::to_uppercase);
    let place = shown(&ui, area).find("line 101").unwrap();
    select(&ui, area, place..place);
    scroll_to(&ui, area, 1600.0);
    for key in [Key("a", 0), Key("é", 14), Key("b", 11)] {
        ui.press(window, NONE, key);
    }
    ui.wait_for("the letters", || count.get() == 3);
    ui.settle();
    assert_eq!(selection(&ui, area), place + 3..place + 3);
    assert_eq!(position(&ui, area), 1600.0);
    assert!(shown(&ui, area).contains("\nAÉBLINE 101\nLINE 102\n"));
}

fn what_is_composed_is_no_text_yet() {
    let ui = Ui::new();
    let area = area(&ui, "a\nb");
    let button = ui.text(WidgetKind::Button, "Send");
    let label = ui.text(WidgetKind::Label, "above");
    ui.window(&[label, area, button]);
    ui.listen(area, EventKind::Change);
    handled(ui.app.focus(area));
    ui.settle();
    select(&ui, area, 1..1);
    put(&ui, area, "n", true);
    ui.set(label, PropertyId::Text, "another\nline");
    ui.set(area, PropertyId::Value, "a\r\nb");
    ui.settle();
    put(&ui, area, "ni", true);
    assert_eq!(shown(&ui, area), "ani\nb");
    ui.settle();
    assert_eq!(ui.take_events(), []);
    put(&ui, area, "你", false);
    assert_eq!(ui.events(1), [change(area, "a你\nb")]);
    // What was selected goes with the first key.
    select(&ui, area, 0..1);
    put(&ui, area, "n", true);
    assert_eq!(ui.events(1), [change(area, "你\nb")]);
    // Another value ends it, and the caret is where it was in what was written.
    write(&ui, area, "A\nB\nC");
    assert!(!NSTextInputClient::hasMarkedText(&*text(&ui, area)));
    assert_eq!(selection(&ui, area), 0..0);
    assert_eq!(ui.take_events(), []);
    // A click elsewhere accepts it.
    put(&ui, area, "x", true);
    ui.app.perform(button, &Action::Click).unwrap();
    assert_eq!(ui.events(1), [change(area, "xA\nB\nC")]);
    // So does the end of the view that it is in.
    put(&ui, area, "y", true);
    ui.set(area, PropertyId::Visible, false);
    assert_eq!(ui.events(1), [change(area, "xyA\nB\nC")]);
}

fn it_stays_scrolled_where_it_was_when_the_application_writes() {
    let ui = Ui::new();
    let area = area(&ui, &lines(300));
    ui.window(&[area]);
    ui.settle();
    let long = lines(300);
    let line = text(&ui, area).frame().size.height / 301.0;
    let line = line.round();
    // What is below the view, in it and above it differs, or nothing is as it was. The view
    // begins within a line.
    let start = 75.0 * line + 7.0;
    for (value, moved) in [
        (format!("{long}more\n"), 0.0),
        (long.replace("line 75\n", "another 75\n"), 0.0),
        (format!("first\nsecond\n{long}"), 2.0),
        (long.replacen("line 0\nline 1\n", "", 1), -2.0),
        (long.to_uppercase(), 0.0),
    ] {
        scroll_to(&ui, area, start);
        write(&ui, area, &value);
        let expected = start + moved * line;
        assert_eq!(position(&ui, area), expected, "{:?}", &value[..12]);
        write(&ui, area, &long);
    }
    write(&ui, area, "short");
    assert_eq!(position(&ui, area), 0.0);
    // One line that is broken into many.
    let one = "6666 ".repeat(2000);
    write(&ui, area, &one);
    scroll_to(&ui, area, start);
    // These two are as wide as each other.
    let other = one.replace('6', "9");
    write(&ui, area, &other);
    assert_eq!(position(&ui, area), start);
    scroll_to(&ui, area, start);
    write(&ui, area, &format!("first\n{other}"));
    assert_eq!(position(&ui, area), start + line);
}

/// What a view around it cuts off says nothing about where its text is scrolled to.
fn it_stays_scrolled_when_a_view_around_it_cuts_it_off() {
    let _bars = Bars::new();
    let ui = Ui::new();
    let area = area(&ui, &lines(50));
    ui.length(area, PropertyId::Height, 150.0);
    let below = ui.text(WidgetKind::Label, "below");
    ui.length(below, PropertyId::Height, 900.0);
    let column = ui.node(WidgetKind::Column, &[]);
    let view = ui.node(WidgetKind::ScrollView, &[]);
    ui.length(view, PropertyId::Height, 200.0);
    for (parent, child) in [(column, area), (column, below), (view, column)] {
        ui.app.append(parent, child).unwrap();
    }
    ui.window(&[view]);
    ui.settle();
    let in_view = || text(&ui, area).visibleRect().size.height;
    let page = frame(&ui, area).contentView().bounds().size.height;
    // Its upper part is out of view, and then all of it.
    for (outer, left) in [(60.0, page - 80.0..page - 40.0), (400.0, 0.0..1.0)] {
        scroll_to(&ui, view, outer);
        assert!(left.contains(&in_view()), "{} of {page}", in_view());
        scroll_to(&ui, area, 300.0);
        write(&ui, area, &lines(50).to_uppercase());
        assert_eq!(position(&ui, area), 300.0, "a value, {outer}");
        for wraps in [false, true] {
            ui.set(area, PropertyId::Wrap, wraps);
            ui.settle();
            assert_eq!(position(&ui, area), 300.0, "wrap {wraps}, {outer}");
        }
        write(&ui, area, &lines(50));
        assert_eq!(position(&ui, area), 300.0, "a second value, {outer}");
        assert_eq!(position(&ui, view), outer);
    }
}

/// A bar that takes room leaves less of it to the text, which is to fill what is left:
/// not less, where a click is to be for it, and not more, to which one could scroll.
fn bars_that_take_room_leave_no_empty_places_to_scroll_to() {
    let bars = Bars::new();
    bars.choose(NSScrollerStyle::Legacy);
    let ui = Ui::new();
    let area = area(&ui, "short");
    ui.set(area, PropertyId::Wrap, false);
    ui.window(&[area]);
    handled(ui.app.focus(area));
    ui.settle();
    let size = || text(&ui, area).frame().size;
    let page = || frame(&ui, area).contentView().bounds().size;
    let whole = page();
    assert_eq!(size(), whole);
    // The user writes a long line: a bar below it.
    select(&ui, area, 0..5);
    put(&ui, area, &"i ".repeat(2000), false);
    ui.settle();
    assert!(page().height < whole.height - 10.0);
    assert!(size().width > page().width);
    assert_eq!((size().height, page().width), (page().height, whole.width));
    write(&ui, area, "short");
    assert_eq!((size(), page()), (whole, whole));
    // Many short lines: a bar beside them.
    write(&ui, area, &lines(50));
    assert!(page().width < whole.width - 10.0);
    assert!(size().height > page().height);
    assert_eq!((size().width, page().height), (page().width, whole.height));
    write(&ui, area, "short");
    assert_eq!((size(), page()), (whole, whole));
}

/// As in every text of macOS.
fn it_scrolls_with_the_keys_that_move_no_caret() {
    let ui = Ui::new();
    let area = area(&ui, &lines(50));
    let below = ui.text(WidgetKind::Label, "below");
    ui.length(below, PropertyId::Height, 900.0);
    let column = ui.node(WidgetKind::Column, &[]);
    let view = ui.node(WidgetKind::ScrollView, &[]);
    ui.length(view, PropertyId::Height, 150.0);
    for (parent, child) in [(column, area), (column, below), (view, column)] {
        ui.app.append(parent, child).unwrap();
    }
    let (window, _) = ui.window(&[view]);
    handled(ui.app.focus(area));
    ui.settle();
    select(&ui, area, 3..3);
    scroll_to(&ui, area, 0.0);
    let last =
        text(&ui, area).frame().size.height - frame(&ui, area).contentView().bounds().size.height;
    let top = ui.observe(area).window_frame.y;
    for (key, end) in [(Key("\u{f72b}", 119), last), (Key("\u{f729}", 115), 0.0)] {
        ui.press(window, NONE, key);
        ui.wait_for("the end", || position(&ui, area) == end);
    }
    ui.press(window, NONE, Key("\u{f72c}", 116));
    ui.press(window, NONE, Key("\u{f72d}", 121));
    ui.wait_for("a page", || position(&ui, area) > 0.0);
    ui.settle();
    assert_eq!(ui.observe(area).window_frame.y, top);
    assert_eq!(selection(&ui, area), 3..3);
}

/// At its end the wheel is not for the view around it, but it is where there is nothing to
/// scroll.
fn the_wheel_scrolls_the_text_and_else_the_view_around_it() {
    let ui = Ui::new();
    let area = area(&ui, &lines(50));
    let below = ui.text(WidgetKind::Label, "below");
    ui.length(below, PropertyId::Height, 900.0);
    let column = ui.node(WidgetKind::Column, &[]);
    let view = ui.node(WidgetKind::ScrollView, &[]);
    ui.length(view, PropertyId::Height, 150.0);
    for (parent, child) in [(column, area), (column, below), (view, column)] {
        ui.app.append(parent, child).unwrap();
    }
    ui.window(&[view]);
    ui.settle();
    let around: Retained<NSScrollView> = ui.view(view).downcast().unwrap();
    let outer = || around.contentView().bounds().origin.y;
    let turn = |amount| frame(&ui, area).scrollWheel(&wheel(0, amount));
    turn(-30);
    ui.wait_for("the text", || position(&ui, area) > 0.0);
    assert_eq!(outer(), 0.0);
    let last =
        text(&ui, area).frame().size.height - frame(&ui, area).contentView().bounds().size.height;
    scroll_to(&ui, area, last);
    turn(-30);
    ui.settle();
    assert_eq!((position(&ui, area), outer()), (last, 0.0));
    write(&ui, area, "short");
    turn(-30);
    ui.wait_for("the view around it", || outer() > 0.0);
}

fn other_bars_and_another_wrap_break_the_lines_anew() {
    let bars = Bars::new();
    let ui = Ui::new();
    let area = area(&ui, &"i ".repeat(2000));
    ui.window(&[area]);
    ui.settle();
    let height = || text(&ui, area).frame().size.height;
    let width = || text(&ui, area).frame().size.width;
    let page = || frame(&ui, area).contentView().bounds().size;
    let (before, wide) = (height(), width());
    assert_eq!(wide, page().width);
    bars.choose(NSScrollerStyle::Legacy);
    ui.settle();
    assert!(page().width < wide - 10.0, "{} of {wide}", page().width);
    assert_eq!(width(), page().width);
    assert!(height() > before, "{} after {before}", height());
    bars.choose(NSScrollerStyle::Overlay);
    ui.settle();
    assert_eq!((height(), width()), (before, wide));

    ui.set(area, PropertyId::Wrap, false);
    ui.settle();
    assert!(width() > 10.0 * wide);
    assert_eq!(height(), page().height);
    ui.set(area, PropertyId::Wrap, true);
    ui.settle();
    assert_eq!((height(), width()), (before, wide));
    // A word that is longer than the line is broken.
    write(&ui, area, &"word".repeat(400));
    assert!(height() > 5.0 * page().height);
    assert_eq!(width(), wide);
    // With a bar that takes room below one long line, there is nothing to scroll down.
    write(&ui, area, &"i ".repeat(2000));
    bars.choose(NSScrollerStyle::Legacy);
    ui.settle();
    ui.set(area, PropertyId::Wrap, false);
    ui.settle();
    assert!(width() > 10.0 * wide);
    let whole = frame(&ui, area).frame().size.height;
    assert!(page().height < whole - 10.0, "no bar: {}", page().height);
    assert_eq!(height(), page().height);
}

fn it_has_the_size_of_four_lines_and_then_that_of_its_frame() {
    let _bars = Bars::new();
    let ui = Ui::new();
    let area = area(&ui, lines(4).trim_end());
    let input = ui.node(WidgetKind::TextInput, &[]);
    let row = ui.node(WidgetKind::Row, &[]);
    ui.set(row, PropertyId::Align, Align::Start);
    for child in [area, input] {
        ui.app.append(row, child).unwrap();
    }
    ui.window(&[row]);
    ui.settle();
    let size = ui.observe(area).frame;
    assert_eq!(size.width, ui.observe(input).frame.width);
    // Four lines fit without a rest, and five do not.
    let page = || frame(&ui, area).contentView().bounds().size.height;
    let height = || text(&ui, area).frame().size.height;
    assert_eq!(height(), page());
    write(&ui, area, &lines(4));
    assert!(height() > page() + 10.0, "{} in {}", height(), page());
    assert_eq!(ui.observe(area).frame, size);
    // Lower than a line: nothing of it is beyond its frame.
    ui.length(area, PropertyId::Height, 10.0);
    ui.length(area, PropertyId::Width, 20.0);
    ui.settle();
    let observed = ui.observe(area).frame;
    assert_eq!((observed.width, observed.height), (20.0, 10.0));
    assert_eq!(frame(&ui, area).frame().size.height, 10.0);
    // What is empty fills its frame, so that a click there is for it.
    write(&ui, area, "");
    ui.length(area, PropertyId::Height, 200.0);
    ui.settle();
    assert_eq!(height(), page());
}

fn it_can_be_read_when_dark_and_when_disabled() {
    let ui = Ui::new();
    let [open, locked] = [(); 2].map(|()| area(&ui, &"mmmmmm\n".repeat(4)));
    ui.set(locked, PropertyId::Enabled, false);
    let (window, _) = ui.window(&[open, locked]);
    ui.settle();
    // SAFETY: constants of the system.
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    for (name, is_dark) in names.into_iter().zip([false, true]) {
        let appearance = NSAppearance::appearanceNamed(name);
        ui.native(window).setAppearance(appearance.as_deref());
        ui.settle();
        let light = |pixel: [u8; 3]| pixel.iter().map(|part| u32::from(*part)).sum::<u32>() / 3;
        let strongest = [open, locked].map(|node| {
            let picture = ui.picture(node);
            let inner = &picture[8..picture.len() - 8];
            let ground = inner[20][inner[20].len() / 2 + 20];
            assert_eq!(light(ground) < 100, is_dark, "{ground:?}");
            let pixels = inner.iter().flat_map(|row| &row[8..row.len() / 3]);
            let pixels: Vec<_> = pixels.collect();
            assert!(
                pixels.iter().any(|pixel| is_ink(**pixel, ground)),
                "{is_dark}"
            );
            let far = pixels
                .iter()
                .map(|pixel| light(**pixel).abs_diff(light(ground)));
            far.max().unwrap()
        });
        // What is typed next has the colour too.
        assert!(strongest[0] > 150, "{strongest:?}, dark: {is_dark}");
        assert!(
            strongest[1] > 30 && strongest[1] < strongest[0],
            "{strongest:?}"
        );
    }
}

fn the_ring_of_the_focus_is_in_view() {
    let _bars = Bars::new();
    let (ui, _, area) = focused(&lines(50));
    let text = text(&ui, area);
    assert_eq!(text.focusRingType(), NSFocusRingType::Exterior);
    for top in [0.0, 100.0] {
        scroll_to(&ui, area, top);
        let (ring, page) = (text.focusRingMaskBounds(), text.visibleRect().size);
        assert_eq!((ring.origin.x, ring.origin.y), (4.0, top + 4.0));
        assert_eq!(ring.size.height, page.height - 8.0);
        assert_eq!(ring.size.width, page.width - 8.0);
    }
}

fn a_screen_reader_has_its_name_and_its_text() {
    let (ui, _, area) = focused("one\ntwo");
    ui.set(area, PropertyId::AccessibleDescription, "For you alone");
    ui.settle();
    let text = text(&ui, area);
    let string = |text: Option<Retained<NSString>>| text.map(|text| text.to_string());
    let role = text.accessibilityRole().map(|role| role.to_string());
    assert_eq!(role.as_deref(), Some("AXTextArea"));
    assert_eq!(string(text.accessibilityLabel()).as_deref(), Some("Notes"));
    assert_eq!(
        string(text.accessibilityHelp()).as_deref(),
        Some("For you alone")
    );
    let value = text
        .accessibilityValue()
        .and_then(|value| value.downcast::<NSString>().ok());
    assert_eq!(string(value).as_deref(), Some("one\ntwo"));
    // SAFETY: a string, as the value is one.
    unsafe { text.setAccessibilityValue(Some(&NSString::from_str("said\r\naloud"))) };
    assert_eq!(ui.events(1), [change(area, "said\naloud")]);
    undo(&ui, area);
    assert_eq!(ui.events(1), [change(area, "one\ntwo")]);
}

/// It moves with the row and to another container, with the focus and what is selected.
fn it_is_a_text_field_in_the_row_of_a_list() {
    let ui = Ui::new();
    let (list, records) = list_of(&ui, 1_000, 60.0, WidgetKind::TextArea, Align::Stretch);
    let own = area(&ui, &lines(50));
    let row = ui.node(WidgetKind::Row, &[]);
    let (window, column) = ui.window(&[list, own, row]);
    ui.settle();
    let area = records.row(1).other;
    ui.listen(area, EventKind::Change);
    handled(ui.app.focus(area));
    ui.settle();
    assert_eq!(ui.observe(area).frame.height, 60.0);
    ui.press(window, NONE, Key("a", 0));
    ui.press(window, NONE, RETURN);
    assert_eq!(ui.events(2), ["a", "a\n"].map(|value| change(area, value)));

    handled(ui.app.focus(own));
    ui.settle();
    select(&ui, own, 2..5);
    scroll_to(&ui, own, 100.0);
    handled(ui.app.insert(row, own, 0));
    ui.settle();
    assert!(ui.is_focused(own));
    assert_eq!((selection(&ui, own), position(&ui, own)), (2..5, 100.0));
    handled(ui.app.insert(column, own, 0));
    ui.settle();
    assert!(ui.is_focused(own));
}

/// How long a key takes in a TextArea with much text, until the turn is over.
fn times_of_a_text() {
    for (count, what) in [(1_000, "60 KB"), (17_000, "1 MB"), (34_000, "2 MB")] {
        let line = "a line of sixty characters, as many notes and letters have\n";
        let (ui, window, area) = focused(&line.repeat(count));
        for place in ["start", "end"] {
            let at = if place == "start" {
                0
            } else {
                shown(&ui, area).len()
            };
            select(&ui, area, at..at);
            let started = Instant::now();
            for _ in 0..5 {
                ui.press(window, NONE, Key("a", 0));
                ui.events(1);
            }
            println!("{what}, a key at the {place}: {:?}", started.elapsed() / 5);
        }
        let started = Instant::now();
        write(&ui, area, &line.to_uppercase().repeat(count));
        println!("{what}, all of it replaced: {:?}", started.elapsed());
    }
}
