//! A Window in a window of another program (architecture, section 6, "The other
//! direction"). The program gets the shell, a child window that it puts into its own. The
//! window of the node, with all controls, is the content area in the shell.
//!
//! The shell ends with the window around it. The content is taken out of it before, so that
//! nothing of the tree is destroyed behind the back of the core, and the Window closes. When
//! the Window goes first, the shell stays, empty.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{ActionError, Application, NodeId, RootSizes, UsageError, WidgetKind};
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Gdi::HDC;

use crate::backend::{Shared, all_backends};
use crate::event_loop::FOLLOW;
use crate::host::find;
use crate::scale::Scale;
use crate::sys::{self, Area, Message, Theme, Watch};

/// How many answers about the size are looked at after a turn.
const ANSWERS: usize = 8;

/// A Window that is embedded.
pub(crate) struct Embedded {
    shell: HWND,
    content: HWND,
    /// Whether the program has destroyed the shell.
    is_gone: bool,
    /// What was around it when it was looked at last.
    around: Option<Around>,
    /// That of the window around it. `None` for that of the backend.
    theme: Option<Rc<Theme>>,
    /// What the program was told about the size since it was last told to ask again, each
    /// with the width of the question.
    answers: Vec<(Option<i32>, RootSizes)>,
    /// What had the focus in the window around as a Dialog came up.
    returns_to: Option<HWND>,
    /// Which of those of the application it is, in the order in which they were made.
    number: usize,
}

/// What the window around a shell gives it.
#[derive(Clone, Copy, PartialEq)]
struct Around {
    parent: HWND,
    top: Option<HWND>,
    is_visible: bool,
    dpi: u32,
    color: Option<COLORREF>,
}

impl Around {
    fn of(shell: HWND) -> Around {
        Around {
            parent: sys::parent(shell),
            top: sys::window_around(shell),
            is_visible: sys::is_visible(shell),
            dpi: sys::dpi(shell),
            // A contrast theme has the same colours for all.
            color: sys::color_behind(shell).filter(|_| !sys::high_contrast()),
        }
    }
}

/// The least and the natural size of the content of an embedded Window, see
/// [`sizes`](crate::sizes): widths and heights in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes {
    /// In less than this the content is cut off.
    pub least: (i32, i32),
    /// What the content takes if there is room, or the `width` and `height` of the Window.
    pub natural: (i32, i32),
}

/// A window of a program that is disabled, as a Dialog is over an embedded Window in it.
struct Cover {
    window: HWND,
    /// The backend and the embedded Window.
    by: (u64, NodeId),
}

thread_local! {
    /// Of all applications of the thread, as they may be in the same window.
    static COVERS: RefCell<Vec<Cover>> = const { RefCell::new(Vec::new()) };
}

/// See [`widget`](crate::widget).
pub(crate) fn widget(app: &Application, window: NodeId) -> Result<HWND, UsageError> {
    let shared = find(app)?;
    if app.kind(window)? != WidgetKind::Window {
        return Err(UsageError::NotEmbeddable("it is no Window"));
    }
    if let Some(embedded) = shared.embedded.borrow().get(&window) {
        return match embedded.is_gone {
            true => Err(UsageError::NotEmbeddable("its window was destroyed")),
            false => Ok(embedded.shell),
        };
    }
    if shared.nodes.borrow().contains_key(&window) {
        let reason = "it is in a window of its own already";
        return Err(UsageError::NotEmbeddable(reason));
    }
    let failed = |_| UsageError::NotEmbeddable("Windows cannot make a window for it");
    shared.watch().map_err(failed)?;
    let (shell, content) = sys::create_shell().map_err(failed)?;
    let number = {
        let all = shared.embedded.borrow();
        let last = all.values().map(|embedded| embedded.number).max();
        last.map_or(0, |last| last + 1)
    };
    let embedded = Embedded {
        number,
        shell,
        content,
        is_gone: false,
        around: None,
        theme: None,
        answers: vec![(None, RootSizes::default())],
        returns_to: None,
    };
    shared.embedded.borrow_mut().insert(window, embedded);
    Ok(shell)
}

/// See [`sizes`](crate::sizes).
pub(crate) fn sizes(shell: HWND, width: Option<i32>) -> Sizes {
    let mut all = all_backends().into_iter();
    let found = all.find_map(|shared| shared.sizes_of(shell, width));
    found.unwrap_or_default()
}

/// Something has become of this window of the thread, which may be around a shell.
pub(crate) fn changed_around(window: HWND) {
    for shared in all_backends() {
        let is_concerned = {
            let embedded = shared.embedded.borrow();
            let mut shells = embedded.values().filter(|embedded| !embedded.is_gone);
            shells.any(|embedded| sys::contains(window, embedded.shell))
        };
        if is_concerned {
            sys::post(shared.hub, FOLLOW);
        }
    }
}

/// Keeps the user out of a window that is behind a Dialog, if anybody has enabled it
/// meanwhile, as a message box of the program does. Returns whether it was so.
pub(crate) fn is_kept_out(target: HWND) -> bool {
    let window = sys::top(target);
    if !is_covered(window) || !sys::is_enabled(window) {
        return false;
    }
    sys::enable(window, false);
    if let Some(dialog) = dialog_over(window) {
        sys::activate(dialog);
    }
    true
}

fn is_covered(window: HWND) -> bool {
    COVERS.with_borrow(|covers| covers.iter().any(|cover| cover.window == window))
}

/// The Dialog in front of a window of a program.
pub(crate) fn dialog_over(window: HWND) -> Option<HWND> {
    let by: Vec<_> = COVERS.with_borrow(|covers| {
        let covers = covers.iter().filter(|cover| cover.window == window);
        covers.map(|cover| cover.by).collect()
    });
    let backends = all_backends();
    by.into_iter().rev().find_map(|(id, node)| {
        let shared = backends.iter().find(|shared| shared.id == id)?;
        shared.dialog_in_front_of(node)
    })
}

/// A shell whose tree is gone. Windows draws nothing in it by itself.
pub(crate) fn handle_empty(shell: HWND, message: &Message) -> Option<isize> {
    let &Message::Erase(context) = message else {
        return None;
    };
    sys::is_shell(shell).then(|| {
        sys::draw_behind(shell, context);
        1
    })
}

impl Embedded {
    /// The application ends, and the shell stays.
    pub fn end(self) {
        sys::destroy(self.content);
        self.empty();
    }

    fn empty(&self) {
        if !self.is_gone {
            sys::repaint(self.shell);
            sys::tell_size_changed(self.shell);
        }
    }
}

impl Shared {
    /// Follows the loop of the program from now on.
    pub fn watch(&self) -> windows::core::Result<()> {
        if self.watch.borrow().is_none() {
            *self.watch.borrow_mut() = Some(Watch::new()?);
        }
        Ok(())
    }

    pub fn with_embedded<T>(
        &self,
        window: NodeId,
        work: impl FnOnce(&mut Embedded) -> T,
    ) -> Option<T> {
        self.embedded.borrow_mut().get_mut(&window).map(work)
    }

    /// The content area of an embedded Window.
    pub fn embedded_content(&self, window: NodeId) -> Option<HWND> {
        self.with_embedded(window, |embedded| embedded.content)
    }

    pub fn is_embedded(&self, window: NodeId) -> bool {
        self.embedded.borrow().contains_key(&window)
    }

    fn embedded_nodes(&self) -> Vec<NodeId> {
        self.embedded.borrow().keys().copied().collect()
    }

    /// The embedded Window whose shell this is.
    pub fn node_of_shell(&self, shell: HWND) -> Option<NodeId> {
        let embedded = self.embedded.borrow();
        let mut all = embedded.iter();
        let found = all.find(|(_, embedded)| embedded.shell == shell && !embedded.is_gone);
        found.map(|(node, _)| *node)
    }

    /// The content area of the embedded Window that a window is in.
    pub fn embedded_around(&self, handle: HWND) -> Option<HWND> {
        let embedded = self.embedded.borrow();
        let mut contents = embedded.values().map(|embedded| embedded.content);
        contents.find(|content| sys::contains(*content, handle))
    }

    /// The window of the backend that a control is in: that of the node at the top.
    pub fn window_of(&self, handle: HWND) -> HWND {
        self.embedded_around(handle)
            .unwrap_or_else(|| sys::top(handle))
    }

    /// The window on the screen for that of a node: that around an embedded Window, if it is
    /// in one.
    pub fn ground(&self, node: NodeId) -> Option<HWND> {
        match self.with_embedded(node, |embedded| (embedded.shell, embedded.is_gone)) {
            Some((_, true)) => None,
            Some((shell, false)) => sys::window_around(shell),
            None => self.window(node),
        }
    }

    /// An embedded Window in this window of the program.
    pub fn embedded_in(&self, window: HWND) -> Option<NodeId> {
        let mut all = self.embedded_nodes().into_iter();
        all.find(|node| self.ground(*node) == Some(window))
    }

    /// Something of the program has the focus in this window. So Tab does not go on from
    /// where it was in the embedded Windows there.
    pub fn focus_is_around(&self, window: HWND) {
        let all = self.embedded_nodes().into_iter();
        all.filter(|node| self.ground(*node) == Some(window))
            .for_each(|node| self.sink.focus_gained(node));
    }

    /// Whether what is over a Window can be shown: an embedded one has to be seen itself.
    pub fn is_place_shown(&self, node: NodeId) -> bool {
        let state = self.with_embedded(node, |embedded| (embedded.shell, embedded.is_gone));
        state.is_none_or(|(shell, is_gone)| {
            !is_gone && sys::window_around(shell).is_some() && sys::is_visible(shell)
        })
    }

    /// Why the user cannot do anything in an embedded Window, if that is so. What the program
    /// around does, the core does not know.
    pub fn check_place(&self, window: NodeId, is_scrolling: bool) -> Result<(), ActionError> {
        let Some(shell) = self.with_embedded(window, |embedded| embedded.shell) else {
            return Ok(());
        };
        if !sys::is_visible(shell) {
            return Err(ActionError::Hidden);
        }
        if is_scrolling {
            return Ok(());
        }
        // Behind a Dialog over it the core refuses by itself. One over another embedded
        // Window in the same window disables that, and so this one. Of another application
        // there is no node to name.
        let cover = sys::window_around(shell).and_then(|around| self.covering(around));
        if let Some(front) = cover.and_then(|by| self.front_of(by)) {
            return Err(ActionError::Covered(front));
        }
        if !sys::is_enabled_within(shell) {
            return Err(ActionError::Disabled);
        }
        Ok(())
    }

    /// The embedded Window of this application over which something disables a window.
    fn covering(&self, window: HWND) -> Option<NodeId> {
        COVERS.with_borrow(|covers| {
            let mut all = covers.iter().filter(|cover| cover.window == window);
            let found = all.find(|cover| cover.by.0 == self.id);
            found.map(|cover| cover.by.1)
        })
    }

    /// What the shell is told by Windows.
    pub fn handle_in_shell(&self, node: NodeId, shell: HWND, message: Message) -> Option<isize> {
        match message {
            Message::Sized => {
                let (width, height) = sys::client_size(shell);
                let area = Area {
                    width,
                    height,
                    ..Area::default()
                };
                let content = self.embedded_content(node)?;
                sys::fill(content, area);
            }
            // Windows makes the message about the size of this one.
            Message::Placed => {
                self.follow_place(node);
                return None;
            }
            // The program gives it the focus. It goes where it was, or to the first control.
            Message::Focused => {
                let saved = self.with_window(node, |window| window.focus.take());
                let target = saved.flatten().or_else(|| self.first_focus(node));
                target.into_iter().for_each(sys::set_focus);
            }
            // Else Windows destroys it. Only the application closes the Window.
            Message::CloseRequested => {}
            Message::Erase(context) => return Some(self.erase_shell(node, shell, context)),
            Message::Ending => {
                self.lose_shell(node);
                return None;
            }
            _ => return None,
        }
        Some(0)
    }

    /// Where the content is not shown.
    fn erase_shell(&self, node: NodeId, shell: HWND, context: HDC) -> isize {
        if !self.embedded_content(node).is_some_and(sys::is_visible) {
            sys::draw_behind(shell, context);
        }
        1
    }

    /// The window around is destroyed, and with it the shell.
    fn lose_shell(&self, node: NodeId) {
        let content = self.with_embedded(node, |embedded| {
            embedded.is_gone = true;
            embedded.content
        });
        self.forget_cover(node);
        // With the windows of the application that are in it.
        content.into_iter().for_each(sys::take_out);
        self.close_lost();
    }

    /// Closes the Windows that have lost their shells.
    fn close_lost(&self) {
        if self.busy.get() > 0 {
            self.is_outdated.set(true);
            return;
        }
        let lost: Vec<NodeId> = {
            let embedded = self.embedded.borrow();
            let lost = embedded.iter().filter(|(_, embedded)| embedded.is_gone);
            lost.map(|(node, _)| *node).collect()
        };
        for node in lost {
            self.close_at_once(node);
        }
    }

    /// Closes what the program around has taken away. Its loop may be about to end, so the
    /// turn cannot wait for a timer, also if one is waiting for it already.
    fn close_at_once(&self, node: NodeId) {
        self.is_losing.set(true);
        self.sink.close(node);
        self.requests.ask();
    }

    /// Windows destroys a window of the backend with its owner. For a Dialog over an
    /// embedded Window that is a window of the program, which may have moved that Window to
    /// another one, and the loop has not moved the Dialog after it yet. It closes then, as
    /// nothing would be in front of the other window.
    pub fn close_left_behind(&self, dialog: NodeId) {
        let below = self
            .owner_of(dialog)
            .filter(|owner| self.is_embedded(*owner));
        if let (Some(below), Some(handle)) = (below, self.window(dialog))
            && self.busy.get() == 0
            // Also where the Window is in no window for now.
            && sys::owner(handle) != self.ground(below)
        {
            self.close_at_once(dialog);
        }
    }

    // ----------------------------------------------- what is around it -----

    /// Looks at what is around each embedded Window.
    pub fn follow_places(&self) {
        self.close_lost();
        for node in self.embedded_nodes() {
            self.follow_place(node);
        }
    }

    fn follow_place(&self, node: NodeId) {
        if self.busy.get() > 0 {
            // Once that is over.
            self.is_outdated.set(true);
            return;
        }
        let state = self.with_embedded(node, |embedded| (embedded.shell, embedded.is_gone));
        let Some((shell, false)) = state else {
            return;
        };
        let now = Around::of(shell);
        let before = self.with_embedded(node, |embedded| embedded.around.replace(now));
        let before = before.flatten();
        if let Some(top) = now.top
            && sys::active_window() == top
            && !self.is_behind_dialog(node)
        {
            // Of a `focus` while another window had the keyboard.
            self.restore_focus(node);
        }
        // Also where the colours of the user are others now, which has taken what was worn.
        let is_bare = now.color.is_some() && self.embedded_theme(node).is_none();
        if before == Some(now) && !is_bare {
            return;
        }
        if let Some(content) = self.embedded_content(node)
            && before.map(|before| before.parent) != Some(now.parent)
            && now.top.is_some()
        {
            sys::copy_cues(content, now.parent);
        }
        let dpi = self.with_window(node, |window| window.dpi);
        if dpi.is_some_and(|dpi| dpi != now.dpi) {
            self.rescale(node, now.dpi);
            self.sized(node);
            self.sink.invalidate_measurements();
        }
        if before.and_then(|before| before.color) != now.color || is_bare {
            self.wear(node, now.color);
        }
        let place = |around: Around| (around.top, around.is_visible);
        if before.map(place) != Some(place(now)) {
            self.follow_ground(node);
        }
    }

    /// Whether the application is dark: where it is embedded, as the window around it is.
    pub fn is_dark(&self) -> bool {
        if sys::high_contrast() {
            return false;
        }
        let color = {
            let embedded = self.embedded.borrow();
            let mut all: Vec<_> = embedded.values().collect();
            // The first one, whatever the order of the map.
            all.sort_by_key(|embedded| embedded.number);
            let mut colors = all.into_iter().map(|embedded| embedded.around?.color);
            colors.find_map(|color| color)
        };
        color.map_or_else(sys::wants_dark, sys::is_dark_color)
    }

    /// Gives an embedded Window the colour of the window around it.
    fn wear(&self, node: NodeId, color: Option<COLORREF>) {
        // If it is the first one that decides whether the application is dark.
        self.settings_changed(false);
        let is_dark = self.theme().is_dark;
        let theme = color.map(|color| Rc::new(Theme::on(is_dark, color)));
        let old = self.with_embedded(node, |embedded| {
            (
                std::mem::replace(&mut embedded.theme, theme),
                embedded.content,
            )
        });
        if let Some((_old, content)) = old {
            sys::repaint_all(content);
        }
    }

    pub fn embedded_theme(&self, node: NodeId) -> Option<Rc<Theme>> {
        self.with_embedded(node, |embedded| embedded.theme.clone())?
    }

    /// The colours of the user are others now, and those around may be, too. What is known
    /// of the latter stays until it is looked at again: whether the application is dark
    /// must not change between the looks at one window and at the next.
    pub fn forget_places(&self) {
        let mut embedded = self.embedded.borrow_mut();
        for embedded in embedded.values_mut() {
            embedded.theme = None;
            self.is_outdated.set(true);
        }
        drop(embedded);
        self.follow_outdated();
    }

    /// Has the loop look at what is around the embedded Windows, if anything has changed
    /// while that was not possible.
    pub fn follow_outdated(&self) {
        if self.busy.get() == 0 && self.is_outdated.take() {
            sys::post(self.hub, FOLLOW);
        }
    }

    /// The window around may have another colour by now. It draws itself anew then, and
    /// what is in it.
    pub fn check_color(&self, node: NodeId) {
        let state = self.with_embedded(node, |e| Some((e.shell, e.around?.color)));
        if let Some((shell, color)) = state.flatten()
            && !sys::high_contrast()
            && sys::color_behind(shell) != color
        {
            sys::post(self.hub, FOLLOW);
        }
    }

    // ------------------------------------------------------- the size -----

    fn sizes_of(&self, shell: HWND, width: Option<i32>) -> Option<Sizes> {
        let node = self.node_of_shell(shell)?;
        let scale = Scale::of(sys::dpi(shell));
        let sizes = self
            .sink
            .measure_root(node, width.map(|width| scale.logical(width)));
        let sizes = self.with_embedded(node, |embedded| {
            let known = embedded.answers.iter().find(|(at, _)| *at == width);
            // While the core has no answer, the last one. The program is told if it was wrong.
            let sizes = sizes.or(known.map(|(_, sizes)| *sizes)).unwrap_or_default();
            embedded.answers.retain(|(at, _)| *at != width);
            embedded.answers.truncate(ANSWERS - 1);
            embedded.answers.insert(0, (width, sizes));
            sizes
        })?;
        Some(Sizes {
            least: (scale.up(sizes.min.width), scale.up(sizes.min.height)),
            natural: (
                scale.up(sizes.natural.width),
                scale.up(sizes.natural.height),
            ),
        })
    }

    /// After a turn: a shell in no window has the size that it asks for. A window around is
    /// told if an answer would be another one now.
    pub fn follow_sizes(&self) {
        for node in self.embedded_nodes() {
            let state = self.with_embedded(node, |embedded| {
                let answers = embedded.answers.clone();
                (!embedded.is_gone).then_some((embedded.shell, answers))
            });
            let Some((shell, answers)) = state.flatten() else {
                continue;
            };
            let scale = Scale::of(sys::dpi(shell));
            let ask = |width: Option<i32>| {
                let width = width.map(|width| scale.logical(width));
                self.sink.measure_root(node, width)
            };
            let Some(natural) = ask(None) else {
                continue;
            };
            let is_other = |(width, sizes): &(Option<i32>, RootSizes)| {
                ask(*width).is_some_and(|now| now != *sizes)
            };
            if !answers.iter().any(is_other) {
                continue;
            }
            self.with_embedded(node, |embedded| embedded.answers = vec![(None, natural)]);
            if sys::is_in_a_window(shell) {
                sys::tell_size_changed(shell);
            } else {
                let size = natural.natural;
                let size = (scale.up(size.width), scale.up(size.height));
                sys::size_window(shell, None, size);
            }
        }
        // Of Windows that are closed.
        let emptied = self.emptied.take();
        emptied.iter().for_each(Embedded::empty);
    }

    /// An embedded Window is destroyed. The window of the node goes as that of any other.
    pub fn leave_shell(&self, node: NodeId) {
        let embedded = self.embedded.borrow_mut().remove(&node);
        if let Some(embedded) = embedded {
            self.forget_cover(node);
            self.emptied.borrow_mut().push(embedded);
        }
    }

    /// Embedded Windows that were destroyed before a turn has created them. The core never
    /// mentions those.
    pub fn drop_unused_embedded(&self) {
        let unused: Vec<Embedded> = {
            let nodes = self.nodes.borrow();
            let mut embedded = self.embedded.borrow_mut();
            let unused = embedded.extract_if(|window, _| !nodes.contains_key(window));
            unused.map(|(_, embedded)| embedded).collect()
        };
        unused.into_iter().for_each(Embedded::end);
    }

    // ---------------------------------------------------- the Dialogs -----

    /// The window around an embedded Window is another one, or is shown or hidden: the
    /// Dialogs go with it.
    fn follow_ground(&self, node: NodeId) {
        if self.is_behind_dialog(node) {
            // The one that it was in is free.
            self.cover_ground(node, false);
            self.cover_ground(node, true);
        }
        self.busy(|| {
            self.hide_dialogs(&[], Vec::new());
            self.show_dialogs();
        });
        self.animate();
    }

    /// Puts a Dialog over the window that the embedded Window below it is in now.
    pub fn put_over_ground(&self, dialog: NodeId) {
        let below = self
            .owner_of(dialog)
            .filter(|owner| self.is_embedded(*owner));
        let below = below.and_then(|owner| self.ground(owner));
        if let (Some(handle), Some(below)) = (self.window(dialog), below)
            && sys::owner(handle) != Some(below)
        {
            sys::set_owner(handle, below);
            let around = sys::place_on_screen(handle);
            let size = (around.width, around.height);
            sys::size_window(handle, Some(sys::place_over(below, size)), size);
        }
    }

    /// What has the focus in the window around, for when the Dialog that comes up is gone.
    pub fn note_focus_around(&self, node: NodeId) {
        let Some(ground) = self.ground(node).filter(|_| self.is_embedded(node)) else {
            return;
        };
        if self.is_behind_dialog(node) || sys::active_window() != ground {
            return;
        }
        self.save_focus(node, self.focus_in(node));
        let focus = sys::focus();
        let focus = sys::contains(ground, focus).then_some(focus);
        self.with_embedded(node, |embedded| embedded.returns_to = focus);
    }

    /// Gives the focus back in the window around, if that has not done so itself.
    pub fn return_focus_around(&self, node: NodeId) {
        let Some(ground) = self.ground(node).filter(|_| self.is_embedded(node)) else {
            return;
        };
        let focus = sys::focus();
        if sys::active_window() != ground || !(focus.is_invalid() || focus == ground) {
            return;
        }
        let saved = self.with_window(node, |window| window.focus.take());
        let outside = self.with_embedded(node, |embedded| embedded.returns_to.take());
        let outside = outside.flatten().filter(|focus| {
            // What was in the tree is known better.
            self.embedded_around(*focus).is_none() && sys::contains(ground, *focus)
        });
        let target = saved.flatten().or(outside);
        target.into_iter().for_each(sys::set_focus);
    }

    /// Has the user operate the window around an embedded Window, or not. One that the
    /// program has disabled itself is left alone.
    pub fn cover_ground(&self, node: NodeId, is_covered: bool) {
        if self.is_behind_dialog(node) == is_covered {
            return;
        }
        if !is_covered {
            self.with_window(node, |window| window.is_covered = false);
            self.forget_cover(node);
            return;
        }
        let Some(window) = self.ground(node) else {
            return;
        };
        if !self::is_covered(window) {
            if !sys::is_enabled(window) {
                return;
            }
            sys::enable(window, false);
        }
        self.with_window(node, |window| window.is_covered = true);
        let by = (self.id, node);
        COVERS.with_borrow_mut(|covers| covers.push(Cover { window, by }));
    }

    /// The window around is free, unless something else is over it.
    fn forget_cover(&self, node: NodeId) {
        let found = COVERS.with_borrow_mut(|covers| {
            let place = covers
                .iter()
                .position(|cover| cover.by == (self.id, node))?;
            Some(covers.remove(place).window)
        });
        if let Some(window) = found
            && !is_covered(window)
        {
            sys::enable(window, true);
        }
    }

    /// The same for all, as the application ends.
    pub fn forget_covers(&self) {
        for node in self.embedded_nodes() {
            self.forget_cover(node);
        }
    }
}
