//! The windows of Windows and Dialogs: their sizes, what Windows tells them, and their pictures.

use std::rc::Rc;

use nativane_core::{CaptureError, Image, NodeId, Size, WidgetKind};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{MINMAXINFO, SWP_NOSIZE, WINDOWPOS};

use crate::backend::{Shared, Signal, all_backends};
use crate::controls;
use crate::event_loop::{self, COVER, FLUSH, FOLLOW, GROUPS, LOOK, PICTURE, TABBED, TURN};
#[cfg(feature = "host-input")]
use crate::event_loop::{BEAT, INPUT};
#[cfg(feature = "host-input")]
use crate::host_input::Woken;
use crate::menu::Bar;
use crate::scale::{MAX_SIZE, Scale};
use crate::sys::{self, Area, CheckState, Class, Message, Pixels, SliderPart};

/// What only a Window or a Dialog has. Sizes are of the content area, in physical pixels,
/// unless something else is said.
pub(crate) struct Window {
    pub handle: HWND,
    class: Class,
    pub dpi: u32,
    /// In logical pixels.
    pub min_size: Size,
    /// Whether the window may be smaller than that.
    pub may_be_small: bool,
    /// What the core was told last. A minimized window has no size to ask for.
    reported: Option<(i32, i32)>,
    /// The size asked for last.
    asked: (i32, i32),
    /// Whether the size that the core was told last is that of a maximized window.
    is_filled: bool,
    /// Whether somebody waits for the window to be drawn.
    is_awaited: bool,
    /// What gets the focus when the window gets the keyboard again. While it has
    /// it, this means nothing.
    pub focus: Option<HWND>,
    /// Of a Dialog: whether the backend has it on the screen. Windows takes it from
    /// there while the window that it is over is minimized.
    pub is_up: bool,
    /// Whether it is disabled because a Dialog is in front of it.
    pub is_covered: bool,
    /// Of a Window with Menus to show.
    pub bar: Option<Bar>,
    /// Whether the bar changes, and with it the size, which does not count then.
    pub is_refitted: bool,
}

impl Window {
    pub fn new(handle: HWND, class: Class) -> Window {
        Window {
            handle,
            class,
            dpi: sys::dpi(handle),
            min_size: Size::default(),
            may_be_small: false,
            reported: None,
            asked: (0, 0),
            is_filled: false,
            is_awaited: false,
            focus: None,
            is_up: false,
            is_covered: false,
            bar: None,
            is_refitted: false,
        }
    }

    /// Notes a size that the core does not ask for, as it is not told of it.
    pub fn has_size(&mut self, size: (i32, i32)) {
        (self.asked, self.reported) = (size, Some(size));
    }

    pub fn size(&self) -> (i32, i32) {
        self.reported.unwrap_or(self.asked)
    }
}

/// What a window of the backend is told by Windows. `None` leaves the message to
/// Windows.
pub(crate) fn handle(window: HWND, message: Message) -> Option<isize> {
    let backends = all_backends();
    if matches!(message, Message::LookedAt) {
        backends.iter().for_each(|shared| shared.looked_at());
        return None;
    }
    if let Some(shared) = backends.iter().find(|shared| shared.hub == window) {
        return shared.handle_in_hub(message);
    }
    for shared in &backends {
        if let Some(node) = shared.node_of_shell(window) {
            return shared.handle_in_shell(node, window, message);
        }
    }
    let find = |shared: &Rc<Shared>| Some((Rc::clone(shared), shared.node_of(window)?));
    let Some((shared, node)) = backends.iter().find_map(find) else {
        for shared in &backends {
            let part = shared.parts.borrow().get(&(window.0 as isize)).copied();
            if let Some(part) = part {
                return shared.handle_in_part(part, window, message);
            }
        }
        return crate::embedded::handle_empty(window, &message)
            .or_else(|| crate::host::handle(window, message));
    };
    if shared.kind_of(window) == Some(WidgetKind::NativeHost) {
        return shared.handle_in_host(window, message);
    }
    if matches!(
        shared.kind_of(window),
        Some(WidgetKind::ScrollView | WidgetKind::List)
    ) {
        return shared.handle_in_view(node, window, message);
    }
    if shared.kind_of(window) == Some(WidgetKind::RadioGroup) {
        return shared.handle_in_group(node, window, message);
    }
    if shared.kind_of(window) == Some(WidgetKind::Tabs) {
        return shared.handle_in_tabs(node, window, message);
    }
    if shared.kind_of(window) == Some(WidgetKind::Tab) {
        return shared.handle_in_page(node, window, message);
    }
    if shared.kind_of(window) == Some(WidgetKind::Table) {
        return shared.handle_in_table(node, window, message);
    }
    shared.handle_in_window(node, window, message)
}

impl Shared {
    fn handle_in_hub(&self, message: Message) -> Option<isize> {
        match message {
            // The loop of the backend does not let it come here, so this is one of
            // Windows or of the application. There a timer comes after everything
            // else that waits.
            // But if a window of a program goes, its loop may be about to end, and that takes
            // no timer any more.
            Message::Posted(TURN) if self.is_losing.get() => {
                self.run_requested_turn();
            }
            Message::Posted(TURN) => sys::start_timer(self.hub),
            Message::Timer => {
                sys::stop_timer(self.hub);
                self.run_requested_turn();
                self.look_again();
                #[cfg(feature = "host-input")]
                self.go_on_with_input(Woken::Timer);
            }
            #[cfg(feature = "host-input")]
            Message::Posted(INPUT) => self.go_on_with_input(Woken::Posted),
            #[cfg(feature = "host-input")]
            Message::Posted(BEAT) => self.go_on_with_input(Woken::Sent),
            Message::Posted(FLUSH) => self.flush(),
            Message::Posted(LOOK) => {
                self.tell_drawn();
                self.look_again();
            }
            Message::Posted(FOLLOW) => self.follow_places(),
            Message::Posted(TABBED) => {
                self.forget_list_stops();
                self.show_focus();
            }
            Message::Posted(COVER) => self.cover_again(),
            Message::Posted(PICTURE) => self.take_pictures(),
            Message::Posted(GROUPS) => self.follow_looks(),
            Message::Settings => self.settings_changed(false),
            Message::Theme => self.settings_changed(true),
            // What a text control tells the window that it was made in. An input
            // method also ends its work as its control leaves a window.
            Message::Notified(control, what) if self.notified(control, what) => {}
            // A trackbar tells where it was made of each move, too.
            Message::Scrolled(control) if self.scrolled(control) => {}
            Message::Colors(context, control) => return self.colors(context, control),
            Message::ListColors(context) => return self.theme().color_input(context, true),
            Message::Table(table, notice) => return self.table_notified(table, notice),
            Message::PageChosen(control) => self.page_chosen(self.node_of(control)?, control),
            // A button also asks the window that it was made in.
            Message::DrawCheck(control, context, area, state) => {
                return self.draw_mark(control, context, area, state);
            }
            Message::DrawPart(control, context, area, part, state) => {
                return self.draw_slider(control, context, area, part, state);
            }
            // A tool may ask every window to close. Without this one, no other
            // thread could wake the loop.
            Message::CloseRequested => {}
            _ => return None,
        }
        Some(0)
    }

    /// What the window of a RadioGroup is told: most of it by its buttons.
    fn handle_in_group(&self, node: NodeId, group: HWND, message: Message) -> Option<isize> {
        match message {
            Message::Notified(button, what) => {
                self.radio_notified(node, group, button, what).then_some(0)
            }
            Message::DrawCheck(button, context, area, state) => {
                self.draw_radio(node, group, button, context, area, state)
            }
            Message::Colors(..) | Message::Erase(_) => self.handle_in_window(node, group, message),
            _ => None,
        }
    }

    /// Draws the button of an option where Windows has not the right colours.
    /// `None` leaves it to Windows.
    fn draw_radio(
        &self,
        node: NodeId,
        group: HWND,
        button: HWND,
        context: HDC,
        area: Area,
        state: CheckState,
    ) -> Option<isize> {
        let theme = self.theme_of(node);
        if !theme.is_dark {
            return None;
        }
        let control = self.control(node)?;
        let place = sys::radios(group).iter().position(|one| *one == button)?;
        let option = controls::shown(control.look.options.get(place)?);
        if state.is_disabled {
            theme.prepare_disabled(context, area);
        } else {
            theme.erase(context, area);
            theme.color(context);
        }
        let font = self.fonts(control.dpi);
        let is_drawn = sys::draw_radio(button, context, area, state, &option, &font.font);
        is_drawn.then_some(sys::DRAWN)
    }

    pub fn handle_in_window(&self, node: NodeId, handle: HWND, message: Message) -> Option<isize> {
        if let Some(answer) = self.handle_in_message(node, handle, &message) {
            return Some(answer);
        }
        if self.is_embedded(node) {
            match message {
                // It has no frame, and the shell decides its size.
                Message::Placing(_) | Message::Limits(_) => return None,
                // Text fields ask for it, and tools do. Only the application closes it.
                Message::CloseRequested => return Some(0),
                Message::Erase(_) => self.check_color(node),
                _ => {}
            }
        }
        match message {
            // With its owner, which is a window of a program: what it does to that is not
            // done to a window of the application in it.
            Message::Ending if self.with_window(node, |_| ()).is_some() => {
                self.release_in(node);
                self.close_left_behind(node);
                return None;
            }
            Message::Sized => self.sized(node),
            Message::Placing(place) => return self.limit(node, place),
            Message::Dragging(moves, frame) => {
                self.limit_drag(node, moves, frame);
                return Some(1);
            }
            Message::Limits(limits) => self.limit_user(node, limits)?,
            // With its owner. Not one that the application has hidden meanwhile.
            Message::Reappearing => {
                let is_up = self.with_window(node, |window| window.is_up);
                if is_up != Some(false) || self.kind_of(handle) == Some(WidgetKind::Window) {
                    return None;
                }
            }
            Message::Rescaling(dpi, size) => {
                (size.cx, size.cy) = self.size_at(node, dpi)?;
                return Some(1);
            }
            Message::Rescaled(dpi, place) => {
                // A window that fills the screen, or is minimized, goes where Windows says.
                let is_free = !sys::is_minimized(handle) && !sys::is_maximized(handle);
                let content = self.with_window(node, |window| {
                    let has_bar = window.bar.is_some() && is_free;
                    let (from, (width, height)) = (Scale::of(window.dpi), window.size());
                    has_bar.then(|| (from.logical(width), from.logical(height)))
                });
                self.rescale(node, dpi);
                // The bar may need other lines now than were foreseen.
                let to = Scale::of(dpi);
                let content = content.flatten();
                let content = content.map(|(width, height)| (to.edge(width), to.edge(height)));
                let size = content.and_then(|size| self.outer(node, size));
                let size = size.unwrap_or((place.width, place.height));
                sys::size_window(handle, Some((place.x, place.y)), size);
                // Also if the size is the one it had.
                self.sized(node);
                self.sink.invalidate_measurements();
            }
            Message::CloseRequested => self.signal(node, Signal::Close),
            // One behind a Dialog keeps what it remembers: Windows may give it the
            // keyboard for a moment, but no control in it, as it is disabled.
            Message::Deactivating | Message::Focused if self.is_behind_dialog(node) => {
                return None;
            }
            Message::Deactivating => {
                let focus = sys::focus();
                let is_inside = focus != handle && sys::contains(handle, focus);
                self.save_focus(node, is_inside.then_some(focus));
                return None;
            }
            // Not from within the change of the active window.
            Message::Activated => {
                if !self.opened.borrow().is_empty() {
                    sys::post(self.hub, COVER);
                }
                return None;
            }
            Message::Focused => self.restore_focus(node),
            // Nothing had it, and now something beside, maybe without a batch. In another
            // window, such as a Dialog, it ends no place.
            Message::Unfocused(next) => {
                let ground = self.ground(node);
                if ground.is_some_and(|ground| sys::contains(ground, next)) {
                    self.sink.focus_gained(node);
                }
                return None;
            }
            Message::Command(id) => {
                if !self.commanded(node, id) {
                    return None;
                }
            }
            Message::MenuAsked(place) => {
                return self.menu_asked(node, handle, place).then_some(1);
            }
            Message::MenuOpens(menu) => self.menu_opens(menu),
            Message::MeasureEntry(id, asked) => {
                let (width, height) = self.entry_size(node, id)?;
                (asked.itemWidth, asked.itemHeight) = (width as u32, height as u32);
                return Some(1);
            }
            Message::DrawEntry(id, context, area, state) => {
                self.draw_entry(node, id, context, area, state)?;
                return Some(1);
            }
            Message::FrameDrawn => self.frame_drawn(node, handle),
            Message::KeyInMenu(key) => return Some(self.key_in_menu(node, handle, key).into()),
            Message::Scrolled(control) => {
                if !self.scrolled(control) {
                    return None;
                }
            }
            Message::Table(table, notice) => return self.table_notified(table, notice),
            Message::PageChosen(control) => self.page_chosen(self.node_of(control)?, control),
            Message::Step(way) => self.step(handle, way),
            Message::Asked(wparam, lparam) => return self.names.answer(handle, wparam, lparam),
            Message::Chosen => return Some(self.choose_wanted(node, handle).into()),
            Message::Selected => self.take_selected(node, handle),
            Message::Notified(control, what) => {
                if !self.notified(control, what) {
                    return None;
                }
            }
            Message::Entered => self.signal(node, Signal::Submit),
            Message::Composing(composition) => self.set_composition(node, composition),
            Message::Erase(context) => {
                // One that is minimized has no size for Windows, and is drawn as it was.
                let (width, height) = self
                    .with_window(node, |window| window.size())
                    .filter(|_| sys::is_minimized(handle))
                    .unwrap_or_else(|| sys::client_size(handle));
                let all = Area {
                    width,
                    height,
                    ..Area::default()
                };
                self.theme_of(node).erase(context, all);
                return Some(1);
            }
            Message::Draw(context, area) => {
                // A Toggle asks where its button has no theme.
                if self.kind_of(handle) == Some(WidgetKind::Toggle) {
                    let state = sys::check_state(handle);
                    return self.draw_mark(handle, context, area, state);
                }
                if self.kind_of(handle) == Some(WidgetKind::Separator) {
                    let is_upright = self.control(node)?.look.is_upright;
                    let theme = self.theme_of(node);
                    theme.erase(context, area);
                    sys::draw_separator(context, area, is_upright, &theme);
                    return Some(1);
                }
                if self.kind_of(handle) == Some(WidgetKind::Image) {
                    self.draw_image(node, context, area);
                    return Some(1);
                }
                let label = self.control(node)?;
                self.theme_of(node).prepare_disabled(context, area);
                let (fonts, look) = (self.fonts(label.dpi), label.look);
                sys::draw_text(context, fonts.of(&look), &look.text, look.wraps, area);
                return Some(1);
            }
            Message::BorderDrawn => {
                let theme = self.theme();
                let dpi = self.control(node)?.dpi;
                if let Some(color) = theme.colors.field_border() {
                    sys::draw_border(handle, dpi, &theme, color);
                }
            }
            Message::DrawnInput(context) => {
                let theme = self.theme();
                let input = self.control(node)?;
                if self.kind_of(handle) == Some(WidgetKind::TextArea) {
                    if theme.is_dark && !input.look.is_enabled {
                        theme.color_disabled(context);
                        let fonts = self.fonts(input.dpi);
                        sys::draw_dark_lines(handle, context, &fonts.font);
                    }
                    return Some(0);
                }
                if self.kind_of(handle) == Some(WidgetKind::Select) {
                    if let Some(option) = sys::chosen(handle).filter(|_| theme.is_dark) {
                        let fonts = self.fonts(input.dpi);
                        theme.color_disabled(context);
                        sys::draw_option(
                            handle,
                            context,
                            &controls::shown(input.look.options.get(option)?),
                            &fonts.font,
                        );
                    }
                    return Some(0);
                }
                let is_empty = sys::content(handle).is_empty();
                if theme.is_dark && is_empty == input.look.is_enabled {
                    let text = is_empty.then_some(input.look.placeholder.as_str());
                    theme.color_input(context, input.look.is_enabled);
                    theme.color_disabled(context);
                    sys::draw_dark(handle, context, text, &self.fonts(input.dpi).font);
                }
            }
            Message::Colors(context, control) => return self.colors(context, control),
            Message::ListColors(context) => return self.theme().color_input(context, true),
            Message::DrawCheck(control, context, area, state) => {
                return self.draw_mark(control, context, area, state);
            }
            Message::DrawPart(control, context, area, part, state) => {
                return self.draw_slider(control, context, area, part, state);
            }
            _ => return None,
        }
        Some(0)
    }

    /// Draws a Toggle, or a Checkbox where Windows has not the right colours.
    /// `None` leaves it to Windows.
    fn draw_mark(
        &self,
        control: HWND,
        context: HDC,
        area: Area,
        state: CheckState,
    ) -> Option<isize> {
        let theme = self.theme_at(control);
        let kind = self.kind_of(control);
        if kind == Some(WidgetKind::Slider) {
            return Some(sys::ASK_FOR_PARTS);
        }
        // Windows has no switch, so a Toggle is drawn here in every look.
        let is_toggle = kind == Some(WidgetKind::Toggle);
        if kind == Some(WidgetKind::Button) {
            return self.draw_primary(control, context, area, state);
        }
        if !is_toggle && !(theme.is_dark && kind == Some(WidgetKind::Checkbox)) {
            return None;
        }
        let checkbox = self.control(self.node_of(control)?)?;
        if state.is_disabled {
            theme.prepare_disabled(context, area);
        } else {
            theme.erase(context, area);
            theme.color(context);
        }
        let (font, text) = (self.fonts(checkbox.dpi), checkbox.look.text);
        if is_toggle {
            let dpi = checkbox.dpi;
            let font = &font.font;
            sys::draw_toggle(control, context, area, state, &text, font, &theme, dpi);
            return Some(sys::DRAWN);
        }
        let is_drawn = sys::draw_check(control, context, area, state, &text, &font.font);
        is_drawn.then_some(sys::DRAWN)
    }

    /// Draws a primary Button on a dark background, where that of Windows has no other
    /// colour than the rest. `None` leaves it to Windows.
    fn draw_primary(
        &self,
        control: HWND,
        context: HDC,
        area: Area,
        state: CheckState,
    ) -> Option<isize> {
        let theme = self.theme_at(control);
        let button = self.control(self.node_of(control)?)?;
        if !(theme.is_dark && button.look.is_primary) {
            return None;
        }
        let font = self.fonts(button.dpi);
        let (text, font) = (&button.look.text, &font.font);
        sys::draw_primary(context, area, state, text, font, &theme, button.dpi);
        Some(sys::DRAWN)
    }

    /// Draws a part of a Slider where Windows has not the right colours. `None`
    /// leaves it to Windows.
    fn draw_slider(
        &self,
        control: HWND,
        context: HDC,
        area: Area,
        part: SliderPart,
        mut state: CheckState,
    ) -> Option<isize> {
        state.is_disabled = !sys::is_enabled(control);
        let is_slider = self.kind_of(control) == Some(WidgetKind::Slider);
        let is_drawn =
            is_slider && sys::draw_slider_part(context, area, part, state, &self.theme_at(control));
        is_drawn.then_some(sys::DRAWN)
    }

    /// The answer to a control that asks for its colours.
    fn colors(&self, context: HDC, control: HWND) -> Option<isize> {
        let theme = self.theme_at(control);
        if matches!(
            self.kind_of(control),
            Some(WidgetKind::TextInput | WidgetKind::TextArea | WidgetKind::Select)
        ) {
            return theme.color_input(context, sys::is_enabled(control));
        }
        Some(theme.color(context))
    }

    // ----------------------------------------------------- the sizes -----

    pub fn with_window<T>(&self, node: NodeId, work: impl FnOnce(&mut Window) -> T) -> Option<T> {
        let mut nodes = self.nodes.borrow_mut();
        nodes.get_mut(&node)?.window.as_mut().map(work)
    }

    /// What is around the content area of a window that is so wide with its frame: that
    /// and its menu bar.
    fn around(&self, node: NodeId, width: i32) -> Option<(i32, i32)> {
        let found = self.with_window(node, |window| {
            (
                window.handle,
                window.class,
                window.dpi,
                window.bar.is_some(),
            )
        });
        let (handle, class, dpi, has_bar) = found?;
        let (sides, height) = sys::decoration(class, dpi);
        let bar = has_bar.then(|| sys::bar_height(handle, class, dpi, width));
        Some((sides, height + bar.unwrap_or_default()))
    }

    /// The size of a window with its frame and its menu bar.
    fn outer(&self, node: NodeId, (width, height): (i32, i32)) -> Option<(i32, i32)> {
        let (class, dpi) = self.with_window(node, |window| (window.class, window.dpi))?;
        let width = width + sys::decoration(class, dpi).0;
        Some((width, height + self.around(node, width)?.1))
    }

    /// The least width and the least height that the window may have when it gets
    /// this width, all with its frame. The core has computed the minimum height
    /// for a width up to `holds_to`; at a greater one the content may need less,
    /// and the core tells afterwards.
    fn least(&self, node: NodeId, width: i32, holds_to: i32) -> Option<(i32, i32)> {
        let found = self.with_window(node, |window| (window.class, window.dpi, window.min_size));
        let (class, dpi, min) = found?;
        let scale = Scale::of(dpi);
        let sides = sys::decoration(class, dpi).0;
        let platform = sys::least_window(dpi);
        let least_width = (scale.up(min.width) + sides).max(platform.0);
        let width = width.max(least_width);
        let is_free = width > holds_to + sides;
        let least_height = if is_free { 0 } else { scale.up(min.height) };
        let height = least_height + self.around(node, width)?.1;
        Some((least_width, height.max(platform.1)))
    }

    /// Changes the menu bar of a window. The content keeps its size, and the window gets
    /// another one, as far as Windows lets it.
    pub fn refit(&self, node: NodeId, change: impl FnOnce()) {
        let found = self.with_window(node, |window| {
            window.is_refitted = true;
            (window.handle, window.size())
        });
        let Some((handle, content)) = found else {
            return;
        };
        let is_free = !sys::is_minimized(handle) && !sys::is_maximized(handle);
        // Windows says then how high one line is.
        let bar = |shared: &Self| match is_free {
            true => 0,
            false => shared.around(node, 0).unwrap_or_default().1,
        };
        let before = bar(self);
        change();
        self.with_window(node, |window| window.is_refitted = false);
        if !self.nodes.borrow().get(&node).is_some_and(|e| e.has_frame) {
            return;
        }
        if !is_free {
            sys::grow_when_restored(handle, bar(self) - before);
        } else if let Some(size) = self.outer(node, content) {
            sys::size_window(handle, None, size);
        }
        self.sized(node);
    }

    /// A larger font of the menus makes the bars higher, and Windows takes the lines from
    /// what is below. The windows get them instead.
    pub fn keep_contents(&self) {
        let now = sys::menu_font();
        let before = self.menu_font.replace(now);
        if before == now {
            return;
        }
        for (node, handle) in self.windows() {
            let found = self.with_window(node, |window| {
                let size = (window.size(), window.is_filled);
                window.bar.is_some().then_some((size, window.dpi))
            });
            let has_frame = self.nodes.borrow().get(&node).is_some_and(|e| e.has_frame);
            let Some(((content, is_filled), dpi)) = found.flatten().filter(|_| has_frame) else {
                continue;
            };
            // For a window that is not sized for its content: how many lines the bar has
            // then, Windows does not say.
            let higher = Scale::of(dpi).edge(f64::from(now.1 - before.1));
            if sys::is_minimized(handle) || sys::is_maximized(handle) {
                sys::grow_when_restored(handle, higher);
                continue;
            }
            // One that is being restored has another content than it was told last.
            let size = if is_filled {
                let place = sys::place_on_screen(handle);
                Some((place.width, place.height + higher))
            } else {
                self.outer(node, content)
            };
            if let Some(size) = size {
                sys::size_window(handle, None, size);
                self.sized(node);
            }
        }
    }

    /// The width of the content area up to which the minimum height of a window
    /// holds. `None` before the window has its first frame.
    fn holds_to(&self, node: NodeId) -> Option<i32> {
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&node).filter(|entry| entry.has_frame)?;
        let window = entry.window.as_ref()?;
        let width = entry.frame.width.max(window.min_size.width);
        Some(Scale::of(window.dpi).up(width))
    }

    /// Shows or hides a window as its property says. It is shown with its first
    /// frame, not before.
    pub fn toggle(&self, node: NodeId) {
        let found = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node).filter(|entry| entry.has_frame);
            // Dialogs follow their owners, too.
            let entry = entry.filter(|entry| entry.kind == WidgetKind::Window);
            entry.and_then(|entry| Some((entry.window.as_ref()?.handle, entry.visible)))
        };
        if let Some((handle, true)) = found.filter(|_| self.is_embedded(node)) {
            // It does not take the focus.
            sys::show_behind(handle);
        } else if let Some((handle, is_visible)) = found {
            if !is_visible {
                self.close_lists_in(node);
                sys::close_menu_in(handle);
            }
            sys::show(handle, is_visible, false);
        }
    }

    /// Gives a window the size of its frame.
    pub fn size_window(&self, node: NodeId, is_first: bool) {
        let found = {
            let mut nodes = self.nodes.borrow_mut();
            nodes.get_mut(&node).and_then(|entry| {
                let window = entry.window.as_mut()?;
                let scale = Scale::of(window.dpi);
                let size = (
                    scale.edge(entry.frame.width),
                    scale.edge(entry.frame.height),
                );
                window.asked = (size.0.min(MAX_SIZE), size.1.min(MAX_SIZE));
                // Whatever Windows makes of it is reported, even if it is the size
                // that it had.
                window.reported = None;
                let is_shown = entry.visible && entry.kind == WidgetKind::Window;
                Some((window.handle, window.asked, is_shown))
            })
        };
        let Some((handle, size, is_visible)) = found else {
            return;
        };
        if self.is_embedded(node) {
            // It is asked what it wants, see `sizes_of`, and tells what it has got.
            if is_first && is_visible {
                sys::show_behind(handle);
            }
            self.sized(node);
            return;
        }
        let Some(size) = self.outer(node, size) else {
            return;
        };
        if is_first {
            let place = self.place_over_owner(node, size);
            let place = place.unwrap_or_else(|| place_for(handle, size));
            sys::size_window(handle, Some(place), size);
            // Windows may have made it larger.
            let around = sys::place_on_screen(handle);
            if let Some(place) = self.place_over_owner(node, (around.width, around.height)) {
                sys::size_window(handle, Some(place), (around.width, around.height));
            }
            if is_visible {
                sys::show(handle, true, true);
            }
        } else if sys::is_minimized(handle) || sys::is_maximized(handle) {
            sys::size_when_restored(handle, size);
        } else {
            sys::size_window(handle, None, size);
        }
        self.sized(node);
    }

    /// Tells the core the size that a window has, if it is another one.
    pub fn sized(&self, node: NodeId) {
        let found = self.with_window(node, |window| (window.handle, window.is_refitted));
        let Some((handle, false)) = found else {
            return;
        };
        // Windows may tell of the higher bar before it tells of the new font.
        self.keep_contents();
        // Its content is as large as before, and nobody sees it.
        if sys::is_minimized(handle) {
            return;
        }
        let size = sys::client_size(handle);
        let is_filled = sys::is_maximized(handle);
        let Some(holds_to) = self.holds_to(node) else {
            return;
        };
        let logical = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            let Some(window) = &mut entry.window else {
                return;
            };
            window.is_filled = is_filled;
            if window.reported.replace(size) == Some(size) {
                return;
            }
            window.may_be_small |= size.0 > holds_to;
            let scale = Scale::of(window.dpi);
            let logical = Size {
                width: scale.logical(size.0),
                height: scale.logical(size.1),
            };
            // The core does not send this size back.
            (entry.frame.width, entry.frame.height) = (logical.width, logical.height);
            logical
        };
        // Computes the layout and applies the new frames before it returns, unless
        // a turn or a method of the backend is under way.
        self.resizing.set(self.resizing.get() + 1);
        let result = self.sink.resize(node, logical);
        self.resizing.set(self.resizing.get() - 1);
        if let Err(error) = result {
            self.report(error);
        }
        if self.busy.get() == 0 && !self.is_acting.get() && self.resizing.get() == 0 {
            self.keep_minimum_sizes();
        }
    }

    /// Has the windows grow that are smaller than their minimum, because what is in
    /// them needs more than before, or because Windows was told no minimum height
    /// for a greater width. It is asked once.
    pub fn keep_minimum_sizes(&self) {
        for (node, handle) in self.windows() {
            let is_small =
                self.with_window(node, |window| std::mem::take(&mut window.may_be_small));
            if is_small != Some(true)
                || !self.nodes.borrow().get(&node).is_some_and(|e| e.has_frame)
            {
                continue;
            }
            let is_fixed = sys::is_minimized(handle) || sys::is_maximized(handle);
            if is_fixed || self.is_embedded(node) {
                continue;
            }
            let size = sys::client_size(handle);
            let needed = self.with_window(node, |window| {
                let scale = Scale::of(window.dpi);
                let needed = (
                    size.0.max(scale.up(window.min_size.width)),
                    size.1.max(scale.up(window.min_size.height)),
                );
                (needed != size).then_some(needed)
            });
            if let Some(size) = needed.flatten().and_then(|size| self.outer(node, size)) {
                sys::size_window(handle, None, size);
            }
        }
    }

    /// Keeps a window from getting smaller than it may be, whoever asks for the
    /// size. Windows itself would do so with one minimum height for all widths.
    fn limit(&self, node: NodeId, place: &mut WINDOWPOS) -> Option<isize> {
        let holds_to = self.holds_to(node)?;
        let handle = self.with_window(node, |window| window.handle)?;
        if sys::is_minimized(handle) || sys::is_maximized(handle) {
            return None;
        }
        if !place.flags.contains(SWP_NOSIZE) {
            let least = self.least(node, place.cx, holds_to)?;
            place.cx = place.cx.max(least.0);
            place.cy = place.cy.max(least.1);
        }
        Some(0)
    }

    /// The same while the user drags a border: the other one stays where it is.
    fn limit_drag(&self, node: NodeId, [left, top]: [bool; 2], frame: &mut RECT) {
        let Some(holds_to) = self.holds_to(node) else {
            return;
        };
        let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
        let least = self.least(node, width, holds_to);
        let Some(least) = least else {
            return;
        };
        let (width, height) = (width.max(least.0), height.max(least.1));
        if left {
            frame.left = frame.right - width;
        } else {
            frame.right = frame.left + width;
        }
        if top {
            frame.top = frame.bottom - height;
        } else {
            frame.bottom = frame.top + height;
        }
    }

    /// What Windows wants to know before the user drags a border: only the width,
    /// as the height depends on it.
    fn limit_user(&self, node: NodeId, limits: &mut MINMAXINFO) -> Option<()> {
        self.holds_to(node)?;
        let least = self.least(node, 0, 0)?;
        limits.ptMinTrackSize.x = limits.ptMinTrackSize.x.max(least.0);
        Some(())
    }

    /// Does what a user does who drags the border of a window: asks Windows for
    /// another size of the content area. What it gives is reported like any size;
    /// the core is asked for nothing, and the properties stay as they are.
    pub fn drag_border(&self, node: NodeId, width: Option<f64>, height: Option<f64>) {
        let found = self.with_window(node, |window| {
            let scale = Scale::of(window.dpi);
            let wanted = |length: Option<f64>, current| {
                length.map_or(current, |length| scale.edge(length).clamp(1, MAX_SIZE))
            };
            let current = window.size();
            let size = (wanted(width, current.0), wanted(height, current.1));
            (window.handle, size)
        });
        let Some((handle, size)) = found else {
            return;
        };
        let Some(size) = self.outer(node, size) else {
            return;
        };
        // Such a window has no border to drag.
        if !sys::is_maximized(handle) && !sys::is_minimized(handle) {
            sys::size_window(handle, None, size);
        }
    }

    /// The size with its frame at another scale, for the content area to keep its
    /// logical size.
    ///
    /// `None` for a window that fills the screen or is minimized: its size is not that
    /// of its content.
    fn size_at(&self, node: NodeId, dpi: u32) -> Option<(i32, i32)> {
        let handle = self.with_window(node, |window| window.handle)?;
        if sys::is_minimized(handle) || sys::is_maximized(handle) {
            return None;
        }
        let width = self.with_window(node, |window| {
            window.size().0 + sys::decoration(window.class, window.dpi).0
        })?;
        let bar = self.around(node, width)?.1;
        self.with_window(node, |window| {
            let (width, height) = window.size();
            let (from, to) = (Scale::of(window.dpi), Scale::of(dpi));
            let around = sys::decoration(window.class, dpi);
            // Windows says nothing of a bar at another scale.
            let bar = from.logical(bar - sys::decoration(window.class, window.dpi).1);
            (
                to.edge(from.logical(width)) + around.0,
                to.edge(from.logical(height)) + around.1 + to.edge(bar),
            )
        })
    }

    /// Windows shows a window at another scale from now on.
    pub fn rescale(&self, node: NodeId, dpi: u32) {
        self.with_window(node, |window| {
            window.dpi = dpi;
            window.reported = None;
        });
        // The frames are the same in logical pixels until the texts are measured
        // again, so the core need not send any.
        if let Err(error) = self.busy(|| self.follow([node])) {
            self.report(nativane_core::TurnError::Apply(error));
        }
        let settled = self.busy(|| {
            self.settle_views();
            let settled = self.settle_lists();
            self.settle_tables();
            self.animate();
            settled
        });
        if let Err(error) = settled {
            self.report(nativane_core::TurnError::Apply(error));
        }
        self.renew_menus();
    }

    // --------------------------------------------------- the drawing -----

    /// See [`Backend::is_current`](nativane_core::Backend::is_current). Windows
    /// has moved every control when a call returns, and remembers itself what is
    /// still to be drawn. A minimized window draws nothing, but knows how it
    /// would: see [`picture`](Self::picture).
    ///
    /// The widgets of the application are not asked: [`draw`](Self::draw) has
    /// them draw once, and one that asks for this again in each drawing would
    /// never be done.
    pub fn is_drawn(&self, root: NodeId) -> bool {
        let state = self.with_window(root, |window| (window.handle, window.may_be_small));
        let Some((handle, may_be_small)) = state else {
            return true;
        };
        let is_seen = sys::is_visible(handle) && !sys::is_minimized(sys::top(handle));
        let is_host = |window| self.kind_of(window) == Some(WidgetKind::NativeHost);
        let is_drawn = || sys::is_drawn(handle, &is_host) && !self.is_decoding_in(root);
        !is_seen || (!may_be_small && is_drawn())
    }

    /// See [`Backend::request_drawing`](nativane_core::Backend::request_drawing).
    pub fn draw(&self, root: NodeId) {
        self.keep_minimum_sizes();
        let Some(handle) = self.with_window(root, |window| window.handle) else {
            return;
        };
        // Else it would come after the turns that others ask for meanwhile.
        if sys::is_visible(handle) {
            sys::draw_now(handle);
        }
        self.with_window(root, |window| window.is_awaited = true);
        sys::post(self.hub, LOOK);
    }

    /// In the loop of a program nobody looks after each message whether a window is drawn
    /// that somebody waits for. The timer does it, which comes after the drawing.
    fn look_again(&self) {
        if event_loop::is_running() {
            return;
        }
        self.tell_drawn();
        let is_awaited = |node| self.with_window(node, |window| window.is_awaited) == Some(true);
        if self.windows().iter().any(|(node, _)| is_awaited(*node)) {
            sys::start_timer(self.hub);
        }
    }

    /// Tells those who wait that a window is drawn, if one is.
    pub fn tell_drawn(&self) {
        if self.busy.get() > 0 {
            return;
        }
        let is_awaited = |node| self.with_window(node, |window| window.is_awaited) == Some(true);
        let mut is_new = false;
        for (node, _) in self.windows() {
            if is_awaited(node) && self.is_drawn(node) {
                self.with_window(node, |window| window.is_awaited = false);
                is_new = true;
            }
        }
        if is_new {
            self.sink.drawn();
        }
    }

    pub fn picture(&self, node: NodeId) -> Result<Image, CaptureError> {
        let failed = |reason: &str| CaptureError::Failed(reason.into());
        let window = Self::top(&self.nodes.borrow(), node).ok_or(CaptureError::StaleNode(node))?;
        let state = self.with_window(window, |window| (window.handle, window.size()));
        let (handle, size) = state.ok_or_else(|| failed("the node is in no window"))?;
        if !sys::is_visible(handle) {
            return Err(CaptureError::NotReady);
        }
        let (area, _) = self.places(node).ok_or(CaptureError::StaleNode(node))?;
        let pixels = if sys::is_minimized(sys::top(handle)) {
            sys::print_minimized(handle, size)
        } else {
            // What the widget of the application draws with the graphics card is
            // on the screen only.
            let shown = self.has_content(window).then(|| sys::copy(handle, size));
            shown.flatten().or_else(|| sys::print(handle, size))
        };
        let pixels = pixels.ok_or_else(|| failed("Windows gives no picture of the window"))?;
        let span =
            |start: i32, length: i32, end: i32| start.clamp(0, end)..(start + length).clamp(0, end);
        let area = self.part_in_view(node, area);
        let columns = span(area.x, area.width, size.0);
        let lines = span(area.y, area.height, size.1);
        if columns.is_empty() || lines.is_empty() {
            return Err(failed("the node has no size, or is outside its window"));
        }
        let png = encode(&pixels, columns, lines).map_err(|error| failed(&error.to_string()))?;
        Ok(Image { png })
    }
}

/// Where a new window goes: where Windows has put it, but not beyond the part of
/// the screen that is free, if it has room there.
fn place_for(window: HWND, (width, height): (i32, i32)) -> (i32, i32) {
    let place = sys::place_on_screen(window);
    let Some(free) = sys::work_area(window) else {
        return (place.x, place.y);
    };
    (
        place.x.min(free.x + free.width - width).max(free.x),
        place.y.min(free.y + free.height - height).max(free.y),
    )
}

/// A part of a picture as a PNG file.
fn encode(
    pixels: &Pixels,
    columns: std::ops::Range<i32>,
    lines: std::ops::Range<i32>,
) -> Result<Vec<u8>, png::EncodingError> {
    let mut colors = Vec::with_capacity(columns.len() * lines.len() * 3);
    let stride = pixels.width as usize * 4;
    let rows = pixels.bytes.chunks_exact(stride.max(4));
    for line in rows.skip(lines.start as usize).take(lines.len()) {
        let part = &line[columns.start as usize * 4..columns.end as usize * 4];
        for [blue, green, red, _] in part.as_chunks().0 {
            colors.extend([*red, *green, *blue]);
        }
    }
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, columns.len() as u32, lines.len() as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&colors)?;
    writer.finish()?;
    Ok(file)
}
