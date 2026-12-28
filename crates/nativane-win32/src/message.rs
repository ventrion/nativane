//! Messages: windows with an owner like Dialogs, with what is in a task dialog of
//! Windows: the question, a text and a strip with up to three buttons.
//!
//! The core knows nothing of what is in them, so all of it is laid out here.

use nativane_core::{Answer, BackendError, NodeId, PropertyId, Value, WidgetKind};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{BN_CLICKED, BN_KILLFOCUS, BN_SETFOCUS};

use crate::backend::{Shared, Signal, text};
use crate::controls;
use crate::scale::Scale;
use crate::sys::{self, Area, Class, Message, Move, Sort};

/// Lengths in logical pixels, from the guidelines for the layout of dialogs and
/// from what a task dialog has.
const MARGIN: f64 = 12.0;
const BETWEEN_TEXTS: f64 = 10.0;
const BELOW_TEXTS: f64 = 18.0;
const BETWEEN_BUTTONS: f64 = 7.0;
const AROUND_BUTTONS: f64 = 10.0;

/// The least width of what is in a Message.
const LEAST_WIDTH: f64 = 276.0;
/// The widths at which its texts break: the first, and the one of a text that would
/// be higher than the screen.
const WIDTHS: [f64; 2] = [400.0, 800.0];

/// What is in a Message.
#[derive(Clone)]
pub(crate) struct Question {
    /// The question, and the text.
    texts: [String; 2],
    /// Of the buttons, in the order of [`Answer::ALL`]. One with an empty text is not
    /// there.
    labels: [String; 3],
    /// The controls for the texts. They are there also if a text is empty.
    lines: [HWND; 2],
    /// Has the text instead where that has no room, and scrolls it.
    field: Option<HWND>,
    buttons: [HWND; 3],
    /// Where the strip with the buttons begins.
    strip: i32,
}

/// A size, in physical pixels.
type Extent = (i32, i32);

impl Question {
    fn button(&self, answer: Answer) -> Option<HWND> {
        let index = place_of(answer);
        (!self.labels[index].is_empty()).then_some(self.buttons[index])
    }

    fn controls(&self) -> impl Iterator<Item = HWND> {
        let lines = self.lines.into_iter().chain(self.field);
        lines.chain(self.buttons)
    }

    /// Whether Escape and the button of the frame answer. The core decides that; the
    /// button only looks as if it can be clicked or not.
    fn can_be_closed(&self) -> bool {
        self.button(Answer::Cancel).is_some() || self.button(Answer::Reject).is_none()
    }
}

fn place_of(answer: Answer) -> usize {
    match answer {
        Answer::Confirm => 0,
        Answer::Reject => 1,
        Answer::Cancel => 2,
    }
}

/// The size of a text that breaks at a width, and whether a word is wider.
fn extent(font: &sys::Font, text: &str, width: i32) -> (Extent, bool) {
    if text.is_empty() {
        return ((0, 0), false);
    }
    let natural = sys::text_size(font, text, None);
    if natural.0 <= width {
        return (natural, false);
    }
    let broken = sys::text_size(font, text, Some(width));
    (broken, broken.0 > width)
}

impl Shared {
    /// The controls in the window of a new Message.
    pub fn create_question(&self, window: HWND) -> Result<Question, BackendError> {
        let failed = |error| BackendError::new(format!("Windows cannot make a Message: {error}"));
        let make = |sort| sys::create_control(&self.styles, window, sort, true).map_err(failed);
        let label = Sort::Label { wraps: true };
        let lines = [make(label)?, make(label)?];
        let buttons = [
            make(Sort::Button)?,
            make(Sort::Button)?,
            make(Sort::Button)?,
        ];
        let theme = self.theme();
        for button in buttons {
            controls::dress(button, WidgetKind::Button, &theme);
        }
        sys::mark_as_default(buttons[0], true);
        let question = Question {
            texts: Default::default(),
            labels: Answer::ALL.map(|answer| text(&answer.property().default_value())),
            lines,
            field: None,
            buttons,
            strip: 0,
        };
        sys::order(window, &question.controls().collect::<Vec<_>>());
        self.give_fonts(&question, sys::dpi(window));
        Ok(question)
    }

    fn give_fonts(&self, question: &Question, dpi: u32) {
        let fonts = self.fonts(dpi);
        fonts.title.give_to(question.lines[0]);
        for line in question.lines[1..].iter().copied().chain(question.field) {
            fonts.font.give_to(line);
        }
        for button in question.buttons {
            controls::rescale(WidgetKind::Button, button, &fonts.font, dpi);
        }
    }

    fn question(&self, node: NodeId) -> Option<Question> {
        self.nodes.borrow().get(&node)?.question.clone()
    }

    fn with_question(&self, node: NodeId, work: impl FnOnce(&mut Question)) {
        let mut nodes = self.nodes.borrow_mut();
        let entry = nodes.get_mut(&node);
        if let Some(question) = entry.and_then(|entry| entry.question.as_mut()) {
            work(question);
        }
    }

    /// Notes a property of a Message. Returns whether it is one that is seen in it.
    pub fn set_question(question: &mut Question, property: PropertyId, value: &Value) -> bool {
        let place = match property {
            PropertyId::Title => &mut question.texts[0],
            PropertyId::Text => &mut question.texts[1],
            PropertyId::Confirm => &mut question.labels[0],
            PropertyId::Reject => &mut question.labels[1],
            PropertyId::Cancel => &mut question.labels[2],
            _ => return false,
        };
        *place = text(value);
        true
    }

    /// The Messages, all of them or those that are open over a window.
    pub fn messages(&self, owner: Option<NodeId>) -> Vec<NodeId> {
        let nodes = self.nodes.borrow();
        let messages = nodes.iter().filter(|(_, entry)| entry.question.is_some());
        let messages = messages.map(|(node, _)| *node);
        messages
            .filter(|node| owner.is_none() || self.owner_of(*node) == owner)
            .collect()
    }

    /// Has the controls of all Messages follow the settings of the user.
    pub fn renew_messages(&self) {
        let theme = self.theme();
        for node in self.messages(None) {
            let Some(question) = self.question(node) else {
                continue;
            };
            for control in question.field.into_iter().chain(question.buttons) {
                controls::dress(control, WidgetKind::Button, &theme);
            }
            self.renew_message(node);
        }
    }

    /// Gives a Message the fonts of its scale, and lays it out.
    pub fn renew_message(&self, node: NodeId) {
        let dpi = self.with_window(node, |window| window.dpi);
        if let (Some(question), Some(dpi)) = (self.question(node), dpi) {
            self.give_fonts(&question, dpi);
            self.lay_out_message(node);
        }
    }

    /// Puts a Message that comes up over its owner.
    pub fn place_message(&self, node: NodeId) {
        let Some(handle) = self.with_window(node, |window| window.handle) else {
            return;
        };
        let around = sys::place_on_screen(handle);
        let size = (around.width, around.height);
        if let Some(place) = self.place_over_owner(node, size) {
            sys::size_window(handle, Some(place), size);
        }
    }

    /// Has the controls of a Message show its properties, and gives it the size that
    /// they need.
    pub fn lay_out_message(&self, node: NodeId) {
        let Some(mut question) = self.question(node) else {
            return;
        };
        let state = self.with_window(node, |window| (window.handle, window.dpi, window.is_up));
        let Some((handle, dpi, is_up)) = state else {
            return;
        };
        let (fonts, scale) = (self.fonts(dpi), Scale::of(dpi));
        let px = |length| scale.edge(length);
        self.name_message(node, handle, &question);
        sys::allow_close(handle, question.can_be_closed());

        // What the buttons need. In a row, or below each other if that is too wide.
        let around = sys::decoration(Class::Message, dpi);
        let free = sys::work_area(handle).unwrap_or_default();
        let most = (free.width - around.0 - 2 * px(MARGIN)).max(px(LEAST_WIDTH));
        let mut buttons = Vec::new();
        for (button, label) in question.buttons.into_iter().zip(&question.labels) {
            if label.is_empty() {
                continue;
            }
            self.write_part(button, WidgetKind::Button, label);
            let size = controls::button_size(button, label, &fonts, dpi);
            buttons.push((button, (size.0.min(most), size.1)));
        }
        let gaps = px(BETWEEN_BUTTONS) * (buttons.len() as i32 - 1);
        let row = buttons.iter().map(|(_, size)| size.0).sum::<i32>() + gaps;
        let is_row = row <= most;
        let heights = buttons.iter().map(|(_, size)| size.1);
        let buttons_height = if is_row {
            heights.max().unwrap_or(0)
        } else {
            heights.sum::<i32>() + gaps
        };
        let widest = buttons.iter().map(|(_, size)| size.0).max().unwrap_or(0);
        let strip_height = buttons_height + 2 * px(AROUND_BUTTONS);

        // What the texts need, and what is left for the lower one on the screen.
        let [title, text] = &question.texts;
        let measured = |width: i32| {
            let (title, _) = extent(&fonts.title, title, width);
            let (text, is_cut) = extent(&fonts.font, text, width);
            (title, text, is_cut)
        };
        let has_both = !title.is_empty() && !text.is_empty();
        let between = if has_both { px(BETWEEN_TEXTS) } else { 0 };
        let spaces = px(MARGIN) + between + px(BELOW_TEXTS);
        let high = (free.height - around.1 - strip_height - spaces).max(2 * fonts.line_height);
        let mut sizes = measured(px(WIDTHS[0]).min(most));
        if sizes.0.1 + sizes.1.1 > high {
            sizes = measured(px(WIDTHS[1]).min(most));
        }
        let ((title_width, title_height), (text_width, text_height), is_cut) = sizes;
        let buttons_width = if is_row { row } else { widest };
        let width = title_width.max(text_width).max(buttons_width);
        let width = width.max(px(LEAST_WIDTH)).min(most);
        let title_height = title_height.min(high / 2);
        let room = high - title_height;
        let is_field = text_height > room || is_cut && text_width > width;
        let text_height = if is_field {
            text_height.max(4 * fonts.line_height).min(room)
        } else {
            text_height
        };

        // Where all goes.
        let mut moves = Vec::new();
        let mut put = |control, x, y, (width, height), is_visible| {
            moves.push(Move {
                control,
                inside: handle,
                place: Area {
                    x,
                    y,
                    width,
                    height,
                },
                is_resized: true,
                is_visible,
            });
        };
        let left = px(MARGIN);
        let title_at = px(MARGIN);
        let text_at = title_at + title_height + between;
        let (has_title, has_text) = (!title.is_empty(), !text.is_empty());
        self.write_part(question.lines[0], WidgetKind::Label, title);
        put(
            question.lines[0],
            left,
            title_at,
            (width, title_height),
            has_title,
        );
        if !is_field {
            self.write_part(question.lines[1], WidgetKind::Label, text);
        }
        let text_size = (width, text_height);
        put(
            question.lines[1],
            left,
            text_at,
            text_size,
            has_text && !is_field,
        );
        if is_field && question.field.is_none() {
            question.field = self.create_field(&question, handle, dpi);
        }
        if let Some(field) = question.field {
            if is_field {
                // The control breaks lines only at these.
                let lines = text.replace("\r\n", "\n").replace('\r', "\n");
                self.write_part(field, WidgetKind::TextInput, &lines.replace('\n', "\r\n"));
            }
            put(field, left, text_at, text_size, is_field);
        }
        question.strip = text_at + text_height + px(BELOW_TEXTS);
        let mut y = question.strip + px(AROUND_BUTTONS);
        let mut x = left + width - buttons_width;
        for &(button, size) in &buttons {
            put(button, x, y, size, true);
            if is_row {
                x += size.0 + px(BETWEEN_BUTTONS);
            } else {
                y += size.1 + px(BETWEEN_BUTTONS);
            }
        }
        for (button, label) in question.buttons.into_iter().zip(&question.labels) {
            if label.is_empty() {
                put(button, 0, 0, (0, 0), false);
            }
        }

        // What goes loses the focus to the button that is always there.
        let is_gone = |focus| {
            let mut gone = moves.iter().filter(|part| !part.is_visible);
            gone.any(|part| part.control == focus)
        };
        if self.focus_in(node).is_some_and(is_gone) {
            if sys::active_window() == handle {
                sys::set_focus(question.buttons[0]);
            } else {
                self.save_focus(node, Some(question.buttons[0]));
            }
        }
        // A button that had the focus keeps the mark otherwise, and comes back
        // with it.
        for (button, label) in question.buttons.into_iter().zip(&question.labels) {
            if label.is_empty() {
                sys::mark_as_default(button, false);
            }
        }
        sys::place(&moves);
        let size = (width + 2 * px(MARGIN), question.strip + strip_height);
        let (strip, field) = (question.strip, question.field);
        self.with_question(node, |question| {
            (question.strip, question.field) = (strip, field);
        });
        self.with_window(node, |window| window.has_size(size));
        // One that grows stays on the screen. Else the user may have moved it
        // partly off, and it stays there.
        let outer = (size.0 + around.0, size.1 + around.1);
        let place = sys::place_on_screen(handle);
        let grows = outer.0 > place.width || outer.1 > place.height;
        let place = (is_up && grows).then(|| {
            (
                place.x.min(free.x + free.width - outer.0).max(free.x),
                place.y.min(free.y + free.height - outer.1).max(free.y),
            )
        });
        sys::size_window(handle, place, outer);
        sys::repaint_all(handle);
    }

    /// The control for a text that is higher than the screen. Without one, as much of
    /// it is shown as there is room.
    fn create_field(&self, question: &Question, window: HWND, dpi: u32) -> Option<HWND> {
        let field = sys::create_control(&self.styles, window, Sort::LongText, true).ok()?;
        sys::allow_long_texts(field);
        controls::dress(field, WidgetKind::Button, &self.theme());
        self.fonts(dpi).font.give_to(field);
        let mut all: Vec<_> = question.controls().collect();
        all.insert(2, field);
        sys::order(window, &all);
        Some(field)
    }

    /// Writes a text into a control of a Message, if it has another one.
    fn write_part(&self, part: HWND, kind: WidgetKind, text: &str) {
        let shown = controls::window_text(kind, text);
        if !sys::content(part).into_iter().eq(shown.encode_utf16()) {
            sys::set_text(part, &shown);
            // UI Automation leaves it out of the name.
            let name = if text.contains('&') { text } else { "" };
            self.names.set(part, name, "");
        }
    }

    /// The title bar has the title of the owner, as a dialog of Windows has the name
    /// of the program there. Screen readers are told the question instead.
    fn name_message(&self, node: NodeId, handle: HWND, question: &Question) {
        let owner = self.owner_of(node);
        let owner = owner.and_then(|owner| self.with_window(owner, |window| window.handle));
        if let Some(owner) = owner {
            let caption = sys::content(owner);
            if caption != sys::content(handle) {
                sys::set_text(handle, &String::from_utf16_lossy(&caption));
            }
        }
        let own = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node);
            entry.map(|entry| (entry.label.clone(), entry.description.clone()))
        };
        let (label, description) = own.unwrap_or_default();
        let [title, text] = &question.texts;
        let or = |own: String, other: &str| match own.is_empty() {
            true => other.to_owned(),
            false => own,
        };
        let (name, description) = (or(label, title), or(description, text));
        self.names.set(handle, &name, &description);
    }

    /// Windows wants the names back before the controls go.
    pub fn forget_question(&self, question: &Question) {
        question.controls().for_each(|part| self.names.forget(part));
    }

    /// What gets the focus when a Message comes up: Enter presses it wherever the
    /// focus is.
    pub fn confirm_button(&self, node: NodeId) -> Option<HWND> {
        self.question(node)?.button(Answer::Confirm)
    }

    /// Which answer a control in a Message gives.
    pub fn answer_of(&self, node: NodeId, control: HWND) -> Option<Answer> {
        let question = self.question(node)?;
        let mut all = Answer::ALL.into_iter();
        all.find(|answer| question.button(*answer) == Some(control))
    }

    /// The button for an answer, if it is there.
    pub fn answer_button(&self, node: NodeId, answer: Answer) -> Option<HWND> {
        self.question(node)?.button(answer)
    }

    /// What only the window of a Message does with what Windows tells it. `None`
    /// leaves that to what all windows do.
    pub fn handle_in_message(
        &self,
        node: NodeId,
        handle: HWND,
        message: &Message,
    ) -> Option<isize> {
        // Without a copy of the texts for each move of the mouse.
        let is_own = matches!(
            message,
            Message::Notified(..)
                | Message::Rescaled(..)
                | Message::Erase(_)
                | Message::Colors(..)
                | Message::DrawCheck(..)
        );
        if !is_own {
            return None;
        }
        let question = self.question(node)?;
        match *message {
            Message::Notified(button, what) => {
                let answer = self.answer_of(node, button)?;
                match what {
                    BN_CLICKED => self.signal(node, Signal::Answer(answer)),
                    BN_SETFOCUS => sys::mark_as_default(button, true),
                    BN_KILLFOCUS => sys::mark_as_default(button, answer == Answer::Confirm),
                    _ => return None,
                }
                Some(0)
            }
            Message::Rescaled(dpi, place) => {
                self.with_window(node, |window| window.dpi = dpi);
                let size = (place.width, place.height);
                sys::size_window(handle, Some((place.x, place.y)), size);
                self.renew_message(node);
                Some(0)
            }
            Message::Erase(context) => {
                let (width, height) = sys::client_size(handle);
                let strip = question.strip;
                let theme = self.theme();
                theme.erase_message(context, (width, height), strip);
                Some(1)
            }
            Message::Colors(context, control) => {
                let is_button = question.buttons.contains(&control);
                let is_title = control == question.lines[0];
                let theme = self.theme();
                Some(match is_button {
                    true => theme.color(context),
                    false => theme.color_message(context, is_title),
                })
            }
            // Only where it is dark: see `draw_primary`.
            Message::DrawCheck(button, context, area, state) => {
                let theme = self.theme();
                if !theme.is_dark || self.answer_of(node, button)? != Answer::Confirm {
                    return None;
                }
                let dpi = self.with_window(node, |window| window.dpi)?;
                let (fonts, label) = (self.fonts(dpi), &question.labels[0]);
                sys::draw_primary(context, area, state, label, &fonts.font, &theme, dpi);
                Some(sys::DRAWN)
            }
            _ => None,
        }
    }
}
