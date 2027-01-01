//! The windows of Windows, Dialogs and Messages: their sizes, and their pictures.

use block2::RcBlock;
use nativane_core::{CaptureError, Image, NodeId, Size, WidgetKind};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSAppearanceCustomization, NSBezierPath, NSColor, NSFont, NSGraphicsContext,
    NSLineBreakMode, NSProgressIndicator, NSTextField, NSView, NSWindow, NSWindowStyleMask,
    NSWindowTabbingMode,
};
use objc2_foundation::{NSCopying, NSIntersectionRect, NSPoint, NSRect, NSSize, NSString};

use crate::backend::Shared;
use crate::controls::logical;
use crate::menu::Menus;
use crate::scale::{MAX_SIZE, Scale};
use crate::sys::{self, Listener};
use crate::{menu_bar, presence};

/// The space around the title in a Dialog, at its sides and above it. Below it is
/// what the application puts there.
const HEADING_SPACE: (f64, f64) = (16.0, 12.0);

/// What is in the window of a Dialog: a sheet has no title bar.
struct Around {
    /// The view with the title and the content.
    view: Retained<NSView>,
    heading: Retained<NSTextField>,
}

/// What only a Window, a Dialog or a Message has. Sizes are of the content area, unless
/// something else is said.
pub(crate) struct Window {
    /// `None` for an embedded Window, which is in one of the program.
    pub native: Option<Retained<NSWindow>>,
    /// The view with all controls.
    pub content: Retained<NSView>,
    /// The windows of an application count from 0.
    pub number: u64,
    pub scale: Scale,
    /// Whether it was on the screen.
    pub was_shown: bool,
    /// What AppKit allows the user, with the frame of the window.
    least: NSSize,
    min_size: Size,
    /// Whether the window may be smaller than that.
    may_be_small: bool,
    /// What the core was told last.
    reported: Option<NSSize>,
    /// The size asked for last.
    pub asked: NSSize,
    /// Whether that waits until the window does not fill the screen any more.
    is_delayed: bool,
    /// Whether somebody waits for the window to be drawn.
    is_awaited: bool,
    /// Whether a Column or Row in it has a name.
    pub has_groups: bool,
    around: Option<Around>,
    title: Retained<NSString>,
    /// What the application has given it for a screen reader.
    name: Option<Retained<NSString>>,
    /// Of a Dialog or a Message: whether it is on the screen.
    pub is_up: bool,
    /// What a Window has in the menu bar.
    pub menus: Menus,
}

impl Window {
    pub fn new(
        main: MainThreadMarker,
        listener: &Listener,
        number: u64,
        kind: WidgetKind,
        is_embedded: bool,
    ) -> Window {
        let content = sys::new_content_view(main, listener);
        if is_embedded {
            return Window::of(content, number);
        }
        let is_dialog = kind == WidgetKind::Dialog;
        let native = sys::new_window(main, listener, kind);
        // Else the size of a window could be that of another one.
        native.setTabbingMode(NSWindowTabbingMode::Disallowed);
        native.setRestorable(false);
        // The default of the spec. A new one of macOS 15 and 26 has no title either.
        native.setTitle(&NSString::new());
        let around = is_dialog.then(|| {
            let view = NSView::new(main);
            let heading = NSTextField::labelWithString(&NSString::new(), main);
            heading.setFont(Some(
                &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
            ));
            heading.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            heading.setHidden(true);
            view.addSubview(&heading);
            view.addSubview(&content);
            Around { view, heading }
        });
        native.setContentView(Some(
            around.as_ref().map_or(&content, |around| &around.view),
        ));
        // Tab follows the order of the tree, and begins before the first control.
        native.setAutorecalculatesKeyViewLoop(false);
        native.setInitialFirstResponder(Some(&content));
        Window {
            scale: Scale(native.backingScaleFactor()),
            least: native.minSize(),
            native: Some(native),
            around,
            ..Window::of(content, number)
        }
    }

    fn of(content: Retained<NSView>, number: u64) -> Window {
        Window {
            scale: Scale(1.0),
            least: NSSize::ZERO,
            native: None,
            content,
            number,
            was_shown: false,
            around: None,
            title: NSString::new(),
            name: None,
            is_up: false,
            menus: Menus::default(),
            min_size: Size::default(),
            may_be_small: false,
            reported: None,
            asked: NSSize::ZERO,
            is_delayed: false,
            is_awaited: false,
            has_groups: false,
        }
    }

    pub fn size(&self) -> NSSize {
        self.reported.unwrap_or(self.asked)
    }

    pub fn set_min_size(&mut self, size: Size) {
        self.min_size = size;
        let Some(native) = &self.native else {
            // The shell asks for it, see `follow_size`.
            return;
        };
        self.may_be_small = true;
        // Only the width: the height that is needed depends on it, and AppKit knows
        // one for all. See `limit`.
        let width = self.scale.up(size.width);
        native.setContentMinSize(NSSize::new(width, 0.0));
    }

    /// The title of the window, which a Dialog also shows above its content.
    pub fn set_title(&mut self, title: &NSString) {
        self.title = title.copy();
        if let Some(native) = &self.native {
            native.setTitle(title);
        }
        if let Some(around) = &self.around {
            around.heading.setStringValue(title);
            around.heading.setHidden(title.is_empty());
            let name = self.name.take();
            self.set_name(name.as_deref());
        }
    }

    /// The name for a screen reader. AppKit gives a sheet none of itself.
    pub fn set_name(&mut self, name: Option<&NSString>) {
        self.name = name.map(NSString::copy);
        if let Some(native) = &self.native {
            let title = (self.around.is_some() && !self.title.is_empty()).then_some(&*self.title);
            native.setAccessibilityLabel(self.name.as_deref().or(title));
        }
    }

    /// That of an embedded Window, which has no title bar.
    pub fn name_in_program(&self) -> Option<Retained<NSString>> {
        let title = (!self.title.is_empty()).then(|| self.title.clone());
        self.name.clone().or(title)
    }

    /// How high the title in a Dialog is, with the space above it.
    fn heading_height(&self) -> f64 {
        let around = self.around.as_ref();
        let heading = around.map(|around| &around.heading);
        let heading = heading.filter(|heading| !heading.isHidden());
        heading.map_or(0.0, |heading| {
            heading.intrinsicContentSize().height + HEADING_SPACE.1
        })
    }

    /// Puts the content of a Dialog below its title.
    fn place_content(&self) {
        let Some(around) = &self.around else {
            return;
        };
        let NSSize { width, height } = around.view.bounds().size;
        let (side, above) = HEADING_SPACE;
        let heading = self.heading_height();
        let area = |x: f64, y: f64, width: f64, height: f64| {
            NSRect::new(
                NSPoint::new(x, y),
                NSSize::new(width.max(0.0), height.max(0.0)),
            )
        };
        self.content
            .setFrame(area(0.0, 0.0, width, height - heading));
        let text = area(side, height - heading, width - 2.0 * side, heading - above);
        // A label has its text a little beside its frame.
        around
            .heading
            .setFrame(around.heading.frameForAlignmentRect(text));
    }

    /// The size of the window with its frame.
    fn outer(&self, size: NSSize) -> NSSize {
        let size = NSSize::new(size.width, size.height + self.heading_height());
        let area = NSRect::new(NSPoint::ZERO, size);
        let native = self.native.as_ref();
        native.map_or(size, |native| native.frameRectForContentRect(area).size)
    }

    fn fills_screen(&self) -> bool {
        self.native
            .as_ref()
            .is_some_and(|native| native.styleMask().contains(NSWindowStyleMask::FullScreen))
    }

    /// The least width and the least height that the window may have when it gets
    /// this width, all with its frame. The core has computed the minimum height
    /// for a width up to `holds_to`; at a greater one the content may need less,
    /// and the core tells afterwards.
    fn least(&self, width: f64, holds_to: f64) -> NSSize {
        let min = NSSize::new(
            self.scale.up(self.min_size.width),
            self.scale.up(self.min_size.height),
        );
        let least_width = self.outer(min).width.max(self.least.width);
        let holds_to = self.outer(NSSize::new(holds_to, 0.0)).width;
        let is_free = width.max(least_width) > holds_to;
        let height = if is_free { 0.0 } else { min.height };
        let least_height = self.outer(NSSize::new(0.0, height)).height;
        NSSize::new(least_width, least_height.max(self.least.height))
    }
}

/// Gives a window a size, with its frame. The title bar stays where it is, and so does
/// the middle of a sheet.
pub(crate) fn set_size(window: &NSWindow, size: NSSize) {
    let old = window.frame();
    let top = old.origin.y + old.size.height;
    let left = match window.isSheet() {
        true => old.origin.x + (old.size.width - size.width) / 2.0,
        false => old.origin.x,
    };
    let corner = NSPoint::new(left, top - size.height);
    window.setFrame_display(NSRect::new(corner, size), false);
}

impl Shared {
    // ----------------------------------------------------- the sizes -----

    pub fn with_window<T>(&self, node: NodeId, work: impl FnOnce(&mut Window) -> T) -> Option<T> {
        let mut nodes = self.nodes.borrow_mut();
        nodes.get_mut(&node)?.window.as_mut().map(work)
    }

    /// The width of the content area up to which the minimum height of a window
    /// holds. `None` before the window has its first frame.
    fn holds_to(&self, node: NodeId) -> Option<f64> {
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&node).filter(|entry| entry.has_frame)?;
        let window = entry.window.as_ref()?;
        let width = entry.frame.width.max(window.min_size.width);
        Some(window.scale.up(width))
    }

    /// Shows or hides a window as its property says. It is shown with its first
    /// frame, not before.
    pub fn toggle(&self, node: NodeId) {
        let found = {
            let mut nodes = self.nodes.borrow_mut();
            let entry = nodes.get_mut(&node).filter(|entry| entry.has_frame);
            // Dialogs and Messages follow their owners, too.
            let entry = entry.filter(|entry| entry.kind == WidgetKind::Window);
            entry.and_then(|entry| {
                let window = entry.window.as_mut()?;
                let is_first = entry.visible && !std::mem::replace(&mut window.was_shown, true);
                Some((window.native.clone(), entry.visible, is_first))
            })
        };
        let Some((native, is_visible, is_first)) = found else {
            return;
        };
        let Some(native) = native else {
            // It has its place, and does not take the focus.
            if !is_visible {
                self.close_menus_in(node);
            }
            let content = self.with_window(node, |window| window.content.clone());
            if let Some(content) = content {
                content.setHidden(!is_visible);
            }
            self.color_buttons(node);
            return;
        };
        if !is_visible {
            menu_bar::outdate();
            self.close_menus_in(node);
            native.orderOut(None);
            return;
        }
        // Of the whole application.
        let is_very_first = self.next_place.get().is_none();
        if is_first {
            // In the middle of the screen, and the others each a little below the one
            // before.
            let place = self.next_place.get().unwrap_or_else(|| {
                native.center();
                NSPoint::ZERO
            });
            let next = native.cascadeTopLeftFromPoint(place);
            self.next_place.set(Some(next));
        }
        self.is_in_front(node);
        // A program that runs already comes to the front when the user wants it.
        let is_very_first = is_very_first && !self.is_guest.get();
        presence::show(self.main, &native, is_very_first);
        self.color_buttons(node);
        self.color_sheets(node);
        // AppKit lets no window open larger than the screen.
        self.sized(node);
    }

    /// Gives a window the size of its frame.
    pub fn size_window(&self, node: NodeId, is_first: bool) {
        let found = {
            let mut nodes = self.nodes.borrow_mut();
            nodes.get_mut(&node).and_then(|entry| {
                let window = entry.window.as_mut()?;
                let (width, height) = (entry.frame.width, entry.frame.height);
                window.asked = NSSize::new(window.scale.up(width), window.scale.up(height));
                window.is_delayed = window.fills_screen();
                // Whatever AppKit makes of it is reported, even if it is the size
                // that it had.
                window.reported = None;
                let size = window.outer(window.asked);
                Some((window.native.clone(), size, window.is_delayed))
            })
        };
        let Some((native, size, is_delayed)) = found else {
            return;
        };
        if let Some(native) = native.filter(|_| !is_delayed) {
            set_size(&native, size);
        }
        if is_first {
            self.toggle(node);
        }
        // An embedded Window tells what it has got after the turn, see `follow_embedded`.
        if !self.is_embedded(node) {
            self.sized(node);
        }
    }

    /// A Dialog has another title: its content keeps its size, and the window makes
    /// room for the title or takes it back.
    pub fn retitled(&self, node: NodeId) {
        if self.holds_to(node).is_none() {
            return;
        }
        let found = self.with_window(node, |window| {
            let size = window.outer(window.size());
            window
                .around
                .as_ref()
                .and_then(|_| Some((window.native.clone()?, size)))
        });
        if let Some((native, size)) = found.flatten() {
            set_size(&native, size);
            self.sized(node);
        }
    }

    /// The window does not fill the screen any more.
    pub fn left_full_screen(&self, node: NodeId) {
        let size = self.with_window(node, |window| {
            let is_delayed = std::mem::take(&mut window.is_delayed);
            let native = window.native.clone().filter(|_| is_delayed)?;
            Some((native, window.outer(window.asked)))
        });
        if let Some((native, size)) = size.flatten() {
            set_size(&native, size);
        }
    }

    /// Tells the core the size that a window has, if it is another one.
    pub fn sized(&self, node: NodeId) {
        if self.is_following.get() {
            // It is told afterwards.
            return;
        }
        // Its size is no business of the core.
        let is_message = self.with_node(node, |entry| entry.question.is_some()) == Some(true);
        let size = self.with_window(node, |window| {
            window.place_content();
            let size = window.content.frame().size;
            if is_message {
                window.asked = size;
            }
            size
        });
        let Some(size) = size else {
            return;
        };
        {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node).filter(|entry| entry.has_frame) else {
                return;
            };
            let Some(window) = &mut entry.window else {
                return;
            };
            if window.reported.replace(size) == Some(size) {
                return;
            }
            window.may_be_small = window.native.is_some();
            // The core does not send this size back.
            (entry.frame.width, entry.frame.height) = (size.width, size.height);
        }
        // Computes the layout and applies the new frames before it returns, unless
        // a turn or a method of the backend is under way.
        self.resizing.set(self.resizing.get() + 1);
        let result = self.sink.resize(node, logical(size));
        self.resizing.set(self.resizing.get() - 1);
        if let Err(error) = result {
            self.report(error);
        }
        if self.busy.get() == 0 && !self.is_acting.get() && self.resizing.get() == 0 {
            self.keep_minimum_sizes();
        }
    }

    /// Has the windows grow that are smaller than their minimum, because what is in
    /// them needs more than before, or because AppKit was told no minimum height
    /// for a greater width. It is asked once.
    pub fn keep_minimum_sizes(&self) {
        for (node, native) in self.windows() {
            if self.holds_to(node).is_none() {
                continue;
            }
            let needed = self.with_window(node, |window| {
                if !std::mem::take(&mut window.may_be_small) || window.fills_screen() {
                    return None;
                }
                let size = window.content.frame().size;
                let needed = NSSize::new(
                    size.width.max(window.scale.up(window.min_size.width)),
                    size.height.max(window.scale.up(window.min_size.height)),
                );
                (needed != size).then(|| window.outer(needed))
            });
            if let Some(size) = needed.flatten() {
                set_size(&native, size);
            }
        }
    }

    /// The size that a window gets while the user drags its border, with its frame,
    /// if they ask for this one.
    pub fn limit(&self, window: &NSWindow, size: NSSize) -> Option<NSSize> {
        let node = self.node_of(window)?;
        let holds_to = self.holds_to(node)?;
        let least = self.with_window(node, |window| window.least(size.width, holds_to))?;
        Some(NSSize::new(
            size.width.max(least.width),
            size.height.max(least.height),
        ))
    }

    /// Does what a user does who drags the border of a window: asks AppKit for
    /// another size of the content area. What it gives is reported like any size;
    /// the core is asked for nothing, and the properties stay as they are.
    pub fn drag_border(&self, node: NodeId, width: Option<f64>, height: Option<f64>) {
        let found = self.with_window(node, |window| {
            // Such a window has no border to drag.
            if window.fills_screen() {
                return None;
            }
            let least = 1.0 / window.scale.0;
            let wanted = |length: Option<f64>, current| {
                let length = length.map(|length| window.scale.edge(length));
                length.map_or(current, |length| length.clamp(least, MAX_SIZE))
            };
            let current = window.size();
            let size = NSSize::new(wanted(width, current.width), wanted(height, current.height));
            Some((window.native.clone()?, window.outer(size)))
        });
        if let Some((native, size)) = found.flatten() {
            set_size(&native, self.limit(&native, size).unwrap_or(size));
        }
    }

    /// A window may be on a screen with another scale.
    pub fn rescale(&self, node: NodeId) {
        let scale = self.window(node).map(|window| window.backingScaleFactor());
        if let Some(scale) = scale {
            self.rescale_to(node, Scale(scale));
        }
    }

    pub fn rescale_to(&self, node: NodeId, scale: Scale) {
        let is_new = self.with_window(node, |window| {
            std::mem::replace(&mut window.scale, scale) != scale
        });
        if is_new == Some(true) {
            // The frames of the core are the same until the texts are measured again.
            self.busy(|| {
                self.sync(node);
                self.settle_views();
                self.settle_lists();
            });
            self.lay_out_message(node);
            self.sink.invalidate_measurements();
        }
    }

    // --------------------------------------------------- the drawing -----

    /// See [`Backend::is_current`](nativane_core::Backend::is_current). AppKit has
    /// moved every control when a call returns, and a picture is drawn when somebody
    /// asks for it. Only a window that still has to grow is not as it will be.
    pub fn is_drawn(&self, root: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let entry = nodes
            .get(&root)
            .filter(|entry| entry.visible && entry.has_frame);
        let window = entry.and_then(|entry| entry.window.as_ref());
        let is_calm = window.is_none_or(|window| !window.may_be_small);
        drop(nodes);
        is_calm && self.has_calm_contents(root) && !self.is_decoding_in(root)
    }

    /// See [`Backend::request_drawing`](nativane_core::Backend::request_drawing).
    pub fn draw(&self, root: NodeId) {
        self.keep_minimum_sizes();
        self.look_at_contents();
        if self
            .with_window(root, |window| window.is_awaited = true)
            .is_some()
        {
            sys::wake();
        }
    }

    /// Tells those who wait that a window is drawn, if one is.
    pub fn tell_drawn(&self) {
        if self.busy.get() > 0 {
            return;
        }
        let mut is_new = false;
        let roots: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let roots = nodes.iter().filter(|(_, entry)| entry.window.is_some());
            roots.map(|(node, _)| *node).collect()
        };
        for node in roots {
            if self.is_drawn(node) {
                let was_awaited =
                    self.with_window(node, |window| std::mem::take(&mut window.is_awaited));
                is_new |= was_awaited == Some(true);
            }
        }
        if is_new {
            self.sink.drawn();
        }
    }

    pub fn picture(&self, node: NodeId) -> Result<Image, CaptureError> {
        let failed = |reason: &str| CaptureError::Failed(reason.into());
        let window = Self::top(&self.nodes.borrow(), node).ok_or(CaptureError::StaleNode(node))?;
        let found = self.with_window(window, |window| {
            let was_shown = window.was_shown;
            (window.content.clone(), was_shown)
        });
        let (content, was_shown) = found.ok_or_else(|| failed("the node is in no window"))?;
        let native = self.window(window).filter(|_| was_shown);
        let native = native.ok_or(CaptureError::NotReady)?;
        let place = self.place(node).ok_or(CaptureError::StaleNode(node))?;
        let place = NSIntersectionRect(self.part_in_view(node, place), content.bounds());
        if place.size.width <= 0.0 || place.size.height <= 0.0 {
            return Err(failed("the node has no size, or is outside its window"));
        }
        let missing = self.missing_from_views(window, place);
        // The background of an embedded one is that of the program.
        let has_background = !self.is_embedded(window);
        let png = draw(&native, &content, place, &missing, has_background);
        let png = png.ok_or_else(|| failed("AppKit gives no picture of the window"))?;
        Ok(Image { png })
    }

    /// The parts of an area of a window that are missing where the views draw themselves
    /// into a picture.
    fn missing_from_views(&self, window: NodeId, area: NSRect) -> Vec<NSRect> {
        let views = self
            .controls_of(window)
            .map_or_else(Vec::new, |found| found.1);
        let mut missing = Vec::new();
        for (node, view) in views {
            if view.isHiddenOrHasHiddenAncestor() {
                continue;
            }
            // On macOS 26 a Table costs the whole picture its rows, and also what is
            // around them.
            if self.with_node(node, |entry| entry.kind) == Some(WidgetKind::Table) {
                return vec![area];
            }
            let bar = view.downcast_ref::<NSProgressIndicator>();
            let content = self.content(node);
            let is_missing = bar.is_some_and(|bar| bar.isIndeterminate())
                || content.is_some_and(|content| sys::is_drawn_elsewhere(&content));
            let Some(place) = self.place(node).filter(|_| is_missing) else {
                continue;
            };
            let place = NSIntersectionRect(self.part_in_view(node, place), area);
            if place.size.width > 0.0 && place.size.height > 0.0 {
                missing.push(place);
            }
        }
        missing
    }
}

/// A part of the content of a window, as a PNG file. Its views draw themselves into
/// the picture, so it does not matter whether the user sees the window. Over what is
/// `missing` then comes what the window server has composed, if the window is on the
/// screen.
fn draw(
    window: &NSWindow,
    content: &NSView,
    area: NSRect,
    missing: &[NSRect],
    has_background: bool,
) -> Option<Vec<u8>> {
    // The background belongs to the view around it.
    let around = sys::around(content)?;
    let area = content.convertRect_toView(area, Some(&around));
    let picture = around.bitmapImageRepForCachingDisplayInRect(area)?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&picture)?;
    // The corners of the window are round, and would be holes.
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let fill = RcBlock::new(move || {
        if !has_background {
            return;
        }
        NSColor::windowBackgroundColor().setFill();
        NSBezierPath::fillRect(NSRect::new(NSPoint::ZERO, area.size));
    });
    let look = window.effectiveAppearance();
    look.performAsCurrentDrawingAppearance(&fill);
    NSGraphicsContext::restoreGraphicsState_class();
    around.cacheDisplayInRect_toBitmapImageRep(area, &picture);
    let composed = (!missing.is_empty()).then(|| sys::composed(window));
    if let Some(composed) = composed.flatten() {
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));
        for place in missing {
            let to = content.convertRect_toView(*place, Some(&around));
            let corner = NSPoint::new(to.origin.x - area.origin.x, to.origin.y - area.origin.y);
            let from = content.convertRect_toView(*place, None);
            sys::draw_over(&composed, from, NSRect::new(corner, from.size));
        }
        NSGraphicsContext::restoreGraphicsState_class();
    }
    sys::png(&picture)
}
