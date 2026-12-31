//! Messages: sheets like Dialogs, with what is in an alert of macOS: the icon of the
//! application, the question in bold, a text and up to three buttons.
//!
//! The core knows nothing of what is in them, so all of it is laid out here.

use nativane_core::{Answer, NodeId, PropertyId, Value};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, Message as _};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSControlSize, NSFont, NSImageView, NSLineBreakMode, NSScreen,
    NSScrollView, NSTextField, NSView, NSWindow,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::backend::{Shared, Signal};
use crate::controls;
use crate::sys::{self, Listener};
use crate::window::set_size;

/// Lengths in points, as an alert of macOS 27 has them.
const MARGIN: f64 = 20.0;
const AROUND_BUTTONS: f64 = 16.0;
const ICON: f64 = 64.0;
const BELOW_ICON: f64 = 16.0;
const BETWEEN_TEXTS: f64 = 10.0;
const BELOW_TEXTS: f64 = 16.0;
const BETWEEN_BUTTONS: f64 = 8.0;

/// The widths at which the texts break, each with the height up to which it is taken,
/// or that of the screen. The last one is for a text that would be higher than that.
const WIDTHS: [(f64, f64); 3] = [
    (220.0, 220.0),
    (380.0, f64::INFINITY),
    (760.0, f64::INFINITY),
];
/// What is left of a text that has no room, at least.
const LEAST_TEXT: f64 = 64.0;

/// What is in a Message.
#[derive(Clone)]
pub(crate) struct Question {
    /// The question, and the text.
    texts: [String; 2],
    /// Of the buttons, in the order of [`Answer::ALL`]. One with an empty text is not
    /// there.
    labels: [String; 3],
    icon: Retained<NSImageView>,
    lines: [Retained<NSTextField>; 2],
    /// Has the text instead where that has no room, and scrolls it.
    field: Option<Retained<NSScrollView>>,
    buttons: [Retained<NSButton>; 3],
}

fn place_of(answer: Answer) -> usize {
    match answer {
        Answer::Confirm => 0,
        Answer::Reject => 1,
        Answer::Cancel => 2,
    }
}

impl Question {
    /// The views in the window of a new Message.
    pub fn new(main: MainThreadMarker, listener: &Listener, content: &NSView) -> Question {
        let icon = NSImageView::new(main);
        sys::show_application_icon(&icon);
        // It says nothing about the question.
        icon.setAccessibilityElement(false);
        let lines = [0, 1].map(|_| {
            let line = controls::new_label(main);
            controls::wrap(&line, true);
            line
        });
        let buttons = Answer::ALL.map(|_| {
            let button = controls::new_button(main, Some(listener));
            button.setControlSize(NSControlSize::Large);
            if let Some(cell) = button.cell() {
                cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            }
            button
        });
        content.addSubview(&icon);
        lines.iter().for_each(|line| content.addSubview(line));
        buttons.iter().for_each(|button| content.addSubview(button));
        let question = Question {
            texts: Default::default(),
            labels: Answer::ALL.map(|answer| match answer.property().default_value() {
                Value::String(label) => label.to_string(),
                _ => String::new(),
            }),
            icon,
            lines,
            field: None,
            buttons,
        };
        question.give_fonts();
        question
    }

    fn give_fonts(&self) {
        let size = NSFont::systemFontSize();
        self.lines[0].setFont(Some(&NSFont::boldSystemFontOfSize(size)));
        let font = NSFont::systemFontOfSize(size);
        self.lines[1].setFont(Some(&font));
        let text = self.field.as_ref().and_then(sys::text_in);
        if let Some(text) = text {
            text.setFont(Some(&font));
        }
        for button in &self.buttons {
            let size = NSFont::systemFontSizeForControlSize(NSControlSize::Large);
            button.setFont(Some(&NSFont::systemFontOfSize(size)));
        }
    }

    /// Notes a property. Returns whether it is one that is seen in it.
    pub fn set(&mut self, property: PropertyId, value: &str) -> bool {
        let place = match property {
            PropertyId::Title => &mut self.texts[0],
            PropertyId::Text => &mut self.texts[1],
            PropertyId::Confirm => &mut self.labels[0],
            PropertyId::Reject => &mut self.labels[1],
            PropertyId::Cancel => &mut self.labels[2],
            _ => return false,
        };
        value.clone_into(place);
        true
    }

    /// The name and the description for a screen reader, if the application gives none.
    pub fn texts(&self) -> [&str; 2] {
        self.texts.each_ref().map(String::as_str)
    }

    /// The button for an answer, if it is there.
    pub fn button(&self, answer: Answer) -> Option<&NSButton> {
        let index = place_of(answer);
        (!self.labels[index].is_empty()).then_some(&*self.buttons[index])
    }

    /// Which answer a button gives.
    pub fn answer_of(&self, button: &AnyObject) -> Option<Answer> {
        let mut all = Answer::ALL.into_iter();
        all.find(|answer| {
            self.button(*answer)
                .is_some_and(|own| std::ptr::addr_eq(own, button))
        })
    }

    /// AppKit gives the colour to one of several buttons when a window comes up.
    pub fn color(&self) {
        for (button, key) in self.buttons.iter().zip(["\r", "", ""]) {
            controls::set_key(button, key);
        }
    }

    /// Has the buttons tell nobody any more.
    pub fn silence(&self) {
        self.buttons.iter().for_each(|button| sys::silence(button));
    }

    /// What gets the focus when the Message comes up: the button that confirms, or
    /// without the setting for that the text, if it scrolls.
    pub fn first(&self) -> Option<Retained<NSView>> {
        let mut stops = self.stops().into_iter();
        stops.find(|view| view.canBecomeKeyView())
    }

    /// What Tab goes to, in this order. AppKit passes over what is hidden.
    fn stops(&self) -> Vec<Retained<NSView>> {
        let [confirm, reject, cancel] = self.buttons.each_ref().map(|button| button.retain());
        let mut stops: Vec<Retained<NSView>> = vec![confirm.into_super().into_super()];
        let text = self.field.as_ref().and_then(sys::text_in);
        stops.extend(text.map(|text| text.into_super().into_super()));
        for button in [cancel, reject] {
            stops.push(button.into_super().into_super());
        }
        stops
    }

    /// Links these with the content view, which stands for the place before the first.
    pub fn chain(&self, content: &NSView) {
        let mut last = content.retain();
        for next in self.stops() {
            sys::chain(&last, Some(&next));
            last = next;
        }
        sys::chain(&last, Some(content));
    }

    /// Has the views show the texts, and puts them where they belong on a screen with
    /// this room. Returns the size that the window needs.
    fn lay_out(&mut self, main: MainThreadMarker, content: &NSView, room: NSSize) -> NSSize {
        let [title, text] = self.texts.each_ref().map(|text| NSString::from_str(text));
        let has_texts = [!title.is_empty(), !text.is_empty()];
        for (line, text) in self.lines.iter().zip([&title, &text]) {
            if line.stringValue() != *text {
                line.setStringValue(text);
            }
        }

        // The buttons are all as wide as the widest: two short ones side by side,
        // others below each other. Those that are there, from the top down.
        let most = (room.width - 2.0 * MARGIN).max(WIDTHS[0].0);
        let mut shown = Vec::new();
        let mut button_size = NSSize::ZERO;
        for (button, label) in self.buttons.iter().zip(&self.labels) {
            let label = NSString::from_str(label);
            if button.title() != label {
                button.setTitle(&label);
            }
            if !label.is_empty() {
                let size = button.intrinsicContentSize();
                button_size.width = button_size.width.max(size.width.ceil());
                button_size.height = button_size.height.max(size.height.ceil());
                shown.push(button);
            }
        }
        // What the space beside the buttons leaves them more than the texts.
        let wider = 2.0 * (MARGIN - AROUND_BUTTONS);
        let half = |width: f64| ((width + wider - BETWEEN_BUTTONS) / 2.0).floor();
        let is_row = shown.len() == 2 && button_size.width <= half(WIDTHS[0].0);
        let rows = if is_row { 1.0 } else { shown.len() as f64 };
        let buttons_height = rows * button_size.height + (rows - 1.0) * BETWEEN_BUTTONS;

        // The texts, and what is left for the lower one on the screen.
        let has_both = has_texts == [true; 2];
        let between = if has_both { BETWEEN_TEXTS } else { 0.0 };
        let texts_at = MARGIN + ICON + BELOW_ICON;
        let spaces = texts_at + between + BELOW_TEXTS + buttons_height + AROUND_BUTTONS;
        let high = (room.height - spaces).max(2.0 * LEAST_TEXT);
        let needed = if is_row {
            0.0
        } else {
            button_size.width - wider
        };
        let mut width = 0.0;
        let mut heights = [0.0; 2];
        for (index, (wanted, enough)) in WIDTHS.into_iter().enumerate() {
            width = wanted.max(needed).min(most);
            for ((height, line), has_text) in heights.iter_mut().zip(&self.lines).zip(has_texts) {
                *height = if has_text {
                    controls::text_size(line, width).height
                } else {
                    0.0
                };
            }
            if index + 1 == WIDTHS.len() || heights[0] + heights[1] <= high.min(enough) {
                break;
            }
        }
        let title_height = heights[0].min(high / 2.0);
        let left = high - title_height;
        let is_field = heights[1] > left;
        let text_height = heights[1].min(left);

        // Where all goes.
        let area = |x: f64, y: f64, width: f64, height: f64| {
            NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
        };
        self.icon.setFrame(area(MARGIN, MARGIN, ICON, ICON));
        let text_at = texts_at + title_height + between;
        let places = [
            area(MARGIN, texts_at, width, title_height),
            area(MARGIN, text_at, width, text_height),
        ];
        for (line, place) in self.lines.iter().zip(places) {
            line.setFrame(line.frameForAlignmentRect(place));
        }
        self.lines[0].setHidden(!has_texts[0]);
        self.lines[1].setHidden(!has_texts[1] || is_field);
        if is_field && self.field.is_none() {
            let field = sys::new_long_text(main);
            let above: &NSView = &self.lines[1];
            sys::add_after(content, &field, above);
            self.field = Some(field);
            self.give_fonts();
        }
        if let Some(field) = &self.field {
            // AppKit would hand the focus of a text that goes to a button, which
            // would then take the key that the user means for the text.
            let window = content.window().filter(|_| !is_field);
            let has_focus = |window: &NSWindow| {
                let focus = window.firstResponder();
                let view = focus.and_then(|focus| focus.downcast::<NSView>().ok());
                view.is_some_and(|view| view.isDescendantOf(field))
            };
            if let Some(window) = window.filter(|window| has_focus(window)) {
                window.makeFirstResponder(None);
            }
            field.setHidden(!is_field);
            field.setFrame(places[1]);
            let shown = sys::text_in(field).filter(|_| is_field);
            if let Some(shown) = shown.filter(|shown| shown.string() != text) {
                shown.setString(&text);
            }
        }
        for (button, label) in self.buttons.iter().zip(&self.labels) {
            button.setHidden(label.is_empty());
        }
        let wide = width + wider;
        let mut y = text_at + text_height + BELOW_TEXTS;
        let high = button_size.height;
        if is_row {
            // The one that confirms is at the right.
            let wide = half(width);
            let right = AROUND_BUTTONS + width + wider - wide;
            for (button, x) in shown.iter().zip([right, AROUND_BUTTONS]) {
                button.setFrame(button.frameForAlignmentRect(area(x, y, wide, high)));
            }
            y += high;
        } else {
            for button in &shown {
                let place = area(AROUND_BUTTONS, y, wide, high);
                button.setFrame(button.frameForAlignmentRect(place));
                y += high + BETWEEN_BUTTONS;
            }
            y -= BETWEEN_BUTTONS;
        }
        self.chain(content);
        NSSize::new(width + 2.0 * MARGIN, y + AROUND_BUTTONS)
    }
}

/// The size of a window with what AppKit has around its content.
fn outer(native: &NSWindow, size: NSSize) -> NSSize {
    let area = NSRect::new(NSPoint::ZERO, size);
    native.frameRectForContentRect(area).size
}

impl Shared {
    pub fn question(&self, node: NodeId) -> Option<Question> {
        self.nodes.borrow().get(&node)?.question.clone()
    }

    /// Lays all Messages out again, as with other fonts.
    pub fn renew_messages(&self) {
        let nodes = self.nodes.borrow();
        let messages = nodes.iter().filter(|(_, entry)| entry.question.is_some());
        let messages: Vec<NodeId> = messages.map(|(node, _)| *node).collect();
        drop(nodes);
        for node in messages {
            if let Some(question) = self.question(node) {
                question.give_fonts();
            }
            self.lay_out_message(node);
        }
    }

    /// The part of the screen that a Message may take: the screen of its owner.
    fn room_for(&self, node: NodeId, native: &NSWindow) -> NSRect {
        let opened = self.opened.borrow();
        let owner = opened.iter().find(|opened| opened.node == node);
        let owner = owner.map(|opened| opened.owner);
        drop(opened);
        // It may have no place yet itself.
        let owner = owner.and_then(|owner| self.window(owner));
        let screen = owner.and_then(|owner| owner.screen());
        let screen = screen.or_else(|| native.screen());
        let screen = screen.or_else(|| NSScreen::mainScreen(self.main));
        // Without any, as large as the smallest that macOS runs with.
        let none = NSRect::new(NSPoint::ZERO, NSSize::new(1024.0, 640.0));
        screen.map_or(none, |screen| screen.visibleFrame())
    }

    /// Has a Message show its properties, and gives it the size that it needs.
    pub fn lay_out_message(&self, node: NodeId) {
        let found = self.with_window(node, |window| {
            Some((window.native.clone()?, window.content.clone()))
        });
        let Some(((native, content), mut question)) = found.flatten().zip(self.question(node))
        else {
            return;
        };
        // What goes loses the focus. No other button may get the key that the user
        // means for it.
        let focus = native.firstResponder();
        let is_gone = focus.is_some_and(|focus| {
            let mut all = question.buttons.iter().zip(&question.labels);
            all.any(|(button, label)| label.is_empty() && std::ptr::addr_eq(&**button, &*focus))
        });
        if is_gone {
            native.makeFirstResponder(None);
        }
        let mut room = self.room_for(node, &native).size;
        room.height -= outer(&native, NSSize::ZERO).height;
        let size = question.lay_out(self.main, &content, room);
        self.with_node(node, |entry| entry.question = Some(question));
        // AppKit asks where the sheet goes before it has the size: see `raise_sheet`.
        self.with_window(node, |window| window.asked = size);
        set_size(&native, outer(&native, size));
        // One that is up grows from its middle, and so beyond the screen again. AppKit
        // moves it only with its window, as it does itself for one that comes up.
        let missing = self.room_for(node, &native).origin.y - native.frame().origin.y;
        if missing > 0.0
            && let Some(window) = sys::under_sheets(&native)
            // A program decides itself where its window is.
            && crate::menu_bar::is_own(&window)
        {
            let place = window.frame().origin;
            window.setFrameOrigin(NSPoint::new(place.x, place.y + missing));
        }
        self.sized(node);
        self.name_message(node);
    }

    /// The line from which a Message hangs in a window that is low on the screen: high
    /// enough for its buttons to be in reach. `None` leaves it where AppKit has it.
    pub fn raise_sheet(&self, window: &NSWindow, sheet: &NSWindow, line: NSRect) -> Option<NSRect> {
        let node = self.node_of(sheet)?;
        self.question(node)?;
        let size = self.with_window(node, |window| window.asked)?;
        let room = self.room_for(node, window);
        let upper = window.convertPointToScreen(line.origin).y;
        let needed = room.origin.y + outer(sheet, size).height;
        let raised = NSPoint::new(line.origin.x, line.origin.y + needed - upper);
        (needed > upper).then(|| NSRect::new(raised, line.size))
    }

    /// Screen readers are told the question and the text, if the application says
    /// nothing else.
    fn name_message(&self, node: NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        let Some(entry) = nodes.get_mut(&node) else {
            return;
        };
        let (Some(question), Some(window)) = (&entry.question, &mut entry.window) else {
            return;
        };
        let [title, text] = question.texts();
        let or = |own: &str, other: &str| {
            let name = if own.is_empty() { other } else { own };
            (!name.is_empty()).then(|| NSString::from_str(name))
        };
        let Some(native) = window.native.clone() else {
            return;
        };
        native.setTitle(&NSString::from_str(title));
        window.set_name(or(&entry.label, title).as_deref());
        let help = or(&entry.description, text);
        native.setAccessibilityHelp(help.as_deref());
    }

    /// A button was pressed: that of a node, or one of a Message.
    pub fn pressed(&self, button: &NSView) {
        if let Some(node) = self.node_of(button) {
            self.signal(node, Signal::Click);
        } else if let Some(root) = button.window().and_then(|window| self.node_of(&window))
            && let Some(answer) = self.question(root).and_then(|all| all.answer_of(button))
        {
            self.signal(root, Signal::Answer(answer));
        }
    }
}
