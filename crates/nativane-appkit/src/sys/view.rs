//! The views of a ScrollView and of a List: the one that scrolls, and in it the one with
//! what is scrolled.

use std::cell::Cell;
use std::rc::Weak;

use nativane_core::ScrollAxis;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityListRole, NSAccessibilityRoleDescription,
    NSAccessibilityTableRole, NSApplication, NSBezierPath, NSBorderType, NSControlSize, NSEvent,
    NSEventModifierFlags, NSEventPhase, NSFocusRingType, NSScrollElasticity, NSScrollView,
    NSScroller, NSScrollerStyle, NSView, NSViewBoundsDidChangeNotification,
};
use objc2_foundation::{NSArray, NSInteger, NSNotificationCenter, NSPoint, NSRect, NSSize};

use super::classes::{Listener, guard};
use crate::backend::{Shared, retain};

/// Where a key takes a ScrollView.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Way {
    /// So many lines forwards, or back if it is negative.
    Line(f64),
    /// The same with what is in view.
    Page(f64),
    Start,
    End,
}

/// What only the view that scrolls has.
pub(crate) struct Own {
    axis: Cell<ScrollAxis>,
    /// Whether what the user scrolls now is for the view around this one, once that
    /// is decided.
    passes_on: Cell<Option<bool>>,
    content: Retained<DocumentView>,
}

define_class!(
    /// The view of a ScrollView or a List.
    // SAFETY: `NSScrollView` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSScrollView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Own]
    pub(crate) struct ScrollingView;

    impl ScrollingView {
        /// AppKit scrolls beside the main thread's work also with the method below.
        #[unsafe(method(isCompatibleWithResponsiveScrolling))]
        fn is_compatible() -> bool {
            true
        }

        /// `NSScrollView` keeps every event, also one along the other axis, and one
        /// where it has no further to go.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            if guard(|| self.passes_on(event)) {
                // SAFETY: the view around this one lives longer than the call.
                if let Some(next) = unsafe { self.nextResponder() } {
                    next.scrollWheel(event);
                }
                return;
            }
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), scrollWheel: event] }
        }

        /// A key that nothing in the view has taken. `NSScrollView` would scroll with an
        /// animation, and keep a key also where it has no further to go.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !guard(|| self.scroll_by_key(event)) {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }
    }
);

impl ScrollingView {
    pub fn new(main: MainThreadMarker, listener: &Listener) -> Retained<ScrollingView> {
        let content = DocumentView::new(main, listener);
        let this = ScrollingView::alloc(main).set_ivars(Own {
            axis: Cell::new(ScrollAxis::Vertical),
            passes_on: Cell::new(None),
            content: content.clone(),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<ScrollingView> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setDrawsBackground(false);
        this.setBorderType(NSBorderType::NoBorder);
        // A bar that takes room is there also if there is nothing to scroll.
        this.setAutohidesScrollers(false);
        this.setAutomaticallyAdjustsContentInsets(false);
        this.setDocumentView(Some(&content));
        this.set_axis(ScrollAxis::Vertical);
        this
    }

    /// The view of a List: it tells the backend of each step, takes the focus itself, and is a
    /// list for screen readers.
    pub fn new_list(main: MainThreadMarker, listener: &Listener) -> Retained<ScrollingView> {
        let this = ScrollingView::new(main, listener);
        this.content().ivars().is_list.set(true);
        this.content().set_takes_focus(true);
        this.content().setAccessibilityElement(true);
        // SAFETY: constants of the system.
        let (table, list) = unsafe { (NSAccessibilityTableRole, NSAccessibilityListRole) };
        // The rows of a table say their place and their number, those of a list do not.
        this.content().setAccessibilityRole(Some(table));
        let name = NSAccessibilityRoleDescription(list, None);
        this.content()
            .setAccessibilityRoleDescription(name.as_deref());
        let clip = this.contentView();
        clip.setPostsBoundsChangedNotifications(true);
        let listener: &AnyObject = listener;
        // SAFETY: the method takes a notification. The center forgets an observer that is
        // gone.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                listener,
                sel!(listScrolled:),
                Some(NSViewBoundsDidChangeNotification),
                Some(&clip),
            );
        }
        this
    }

    /// The view with what is scrolled.
    pub fn content(&self) -> &DocumentView {
        &self.ivars().content
    }

    pub fn axis(&self) -> ScrollAxis {
        self.ivars().axis.get()
    }

    /// Has it scroll along another axis, from the beginning.
    pub fn set_axis(&self, axis: ScrollAxis) {
        self.ivars().axis.set(axis);
        let is_vertical = axis == ScrollAxis::Vertical;
        self.setHasVerticalScroller(is_vertical);
        self.setHasHorizontalScroller(!is_vertical);
        let elasticity = |is_on| match is_on {
            true => NSScrollElasticity::Automatic,
            false => NSScrollElasticity::None,
        };
        self.setVerticalScrollElasticity(elasticity(is_vertical));
        self.setHorizontalScrollElasticity(elasticity(!is_vertical));
        self.follow_style();
        self.scroll_to(0.0);
    }

    /// Takes over whether the user wants bars that take room.
    pub fn follow_style(&self) {
        self.setScrollerStyle(NSScroller::preferredScrollerStyle(self.mtm()));
        self.tile();
    }

    /// The part of the content that is in view.
    pub fn page(&self) -> NSSize {
        self.contentView().bounds().size
    }

    /// Gives the content its end on the axis. Across, it is what the view shows.
    pub fn set_end(&self, end: f64) {
        self.tile();
        let page = self.page();
        let size = match self.axis() {
            ScrollAxis::Vertical => NSSize::new(page.width, end.max(page.height)),
            ScrollAxis::Horizontal => NSSize::new(end.max(page.width), page.height),
        };
        if self.content().frame().size != size {
            self.content().setFrameSize(size);
        }
        // AppKit leaves it past the end in some cases.
        let now = self.on_axis(self.contentView().bounds().origin);
        if now != self.position() {
            self.scroll_to(self.position());
        }
    }

    fn on_axis(&self, place: NSPoint) -> f64 {
        match self.axis() {
            ScrollAxis::Vertical => place.y,
            ScrollAxis::Horizontal => place.x,
        }
    }

    fn on_axis_size(&self, size: NSSize) -> f64 {
        self.on_axis(NSPoint::new(size.width, size.height))
    }

    /// How far it can be scrolled.
    pub fn last(&self) -> f64 {
        let (all, page) = (self.content().frame().size, self.page());
        (self.on_axis_size(all) - self.on_axis_size(page)).max(0.0)
    }

    /// How far it is scrolled. While it springs back from beyond an end, it is there
    /// already.
    pub fn position(&self) -> f64 {
        self.on_axis(self.contentView().bounds().origin)
            .clamp(0.0, self.last())
    }

    /// Scrolls to a position, as far as it goes, at once.
    pub fn scroll_to(&self, position: f64) {
        let position = position.clamp(0.0, self.last());
        let place = match self.axis() {
            ScrollAxis::Vertical => NSPoint::new(0.0, position),
            ScrollAxis::Horizontal => NSPoint::new(position, 0.0),
        };
        let clip = self.contentView();
        if clip.bounds().origin != place {
            clip.scrollToPoint(place);
            self.reflectScrolledClipView(&clip);
        }
    }

    /// Whether a key is one that scrolls, which it then does.
    fn scroll_by_key(&self, event: &NSEvent) -> bool {
        let held = NSEventModifierFlags::Command
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Shift;
        if event.modifierFlags().intersects(held) {
            return false;
        }
        let keys = event.charactersIgnoringModifiers();
        // The characters that AppKit has for the keys without one.
        let way = match keys.and_then(|keys| keys.to_string().chars().next()) {
            Some('\u{f700}') => (ScrollAxis::Vertical, Way::Line(-1.0)),
            Some('\u{f701}') => (ScrollAxis::Vertical, Way::Line(1.0)),
            Some('\u{f702}') => (ScrollAxis::Horizontal, Way::Line(-1.0)),
            Some('\u{f703}') => (ScrollAxis::Horizontal, Way::Line(1.0)),
            Some('\u{f729}') => (ScrollAxis::Vertical, Way::Start),
            Some('\u{f72b}') => (ScrollAxis::Vertical, Way::End),
            Some('\u{f72c}') => (ScrollAxis::Vertical, Way::Page(-1.0)),
            Some('\u{f72d}') => (ScrollAxis::Vertical, Way::Page(1.0)),
            _ => return false,
        };
        self.go(way.0, way.1);
        true
    }

    /// Scrolls this view, or the first around it that scrolls along this axis and has a
    /// way to go.
    pub fn go(&self, axis: ScrollAxis, way: Way) {
        if self.axis() == axis {
            let (line, page) = (self.verticalLineScroll(), self.on_axis_size(self.page()));
            let before = self.position();
            self.scroll_to(match way {
                Way::Line(count) => before + count * line,
                // A line of the last page stays in view.
                Way::Page(count) => before + count * (page - line).max(line),
                Way::Start => 0.0,
                Way::End => self.last(),
            });
            if self.position() != before {
                return;
            }
        }
        if let Some(around) = self.around() {
            around.go(axis, way);
        }
    }

    /// The ScrollView that this one is in.
    fn around(&self) -> Option<Retained<ScrollingView>> {
        // SAFETY: the returned pointer holds the view.
        let around = unsafe { self.superview() };
        around?.enclosingScrollView()?.downcast().ok()
    }

    /// Whether an event of the wheel or a touchpad is for the view around this one. A
    /// movement of the fingers stays with the view that its first step is for.
    fn passes_on(&self, event: &NSEvent) -> bool {
        // Each turn of a wheel is a movement of its own.
        let passes_on = &self.ivars().passes_on;
        if is_new(event) {
            passes_on.set(None);
        }
        let (x, y) = (event.scrollingDeltaX(), event.scrollingDeltaY());
        // Fingers that rest on the touchpad do not say yet where they go.
        if passes_on.get().is_none() && (x != 0.0 || y != 0.0) {
            let is_vertical = self.axis() == ScrollAxis::Vertical;
            let (along, across) = if is_vertical { (y, x) } else { (x, y) };
            // A positive number scrolls back.
            let has_way = match along > 0.0 {
                true => self.position() > 0.0,
                false => self.position() < self.last(),
            };
            let is_ours = along.abs() >= across.abs() && (has_way || self.around().is_none());
            passes_on.set(Some(!is_ours));
        }
        passes_on.get().unwrap_or(false)
    }
}

/// For whom the user scrolls in a view that keeps the wheel at its ends, and leaves it to
/// the view around it where it has nothing to scroll.
#[derive(Default)]
pub(super) struct Fingers {
    /// Whether that is for the view around it, once that is decided.
    passes_on: Cell<Option<bool>>,
}

impl Fingers {
    /// Whether an event of the wheel or a touchpad is for the view around the one that can
    /// be scrolled so far. A movement of the fingers stays with the view that its first step
    /// is for.
    pub fn pass_on(&self, event: &NSEvent, last: NSPoint) -> bool {
        // Each turn of a wheel is a movement of its own.
        if is_new(event) {
            self.passes_on.set(None);
        }
        let (x, y) = (event.scrollingDeltaX(), event.scrollingDeltaY());
        // Fingers that rest on the touchpad do not say yet where they go.
        if self.passes_on.get().is_none() && (x != 0.0 || y != 0.0) {
            let end = if y.abs() >= x.abs() { last.y } else { last.x };
            self.passes_on.set(Some(end == 0.0));
        }
        self.passes_on.get().unwrap_or(false)
    }

    /// The same for one that keeps nothing at its ends, as in a browser. `has_way` says
    /// whether it can go where a number leads, a positive one back.
    pub fn pass_on_at_end(&self, event: &NSEvent, has_way: impl Fn(f64) -> bool) -> bool {
        if is_new(event) {
            self.passes_on.set(None);
        }
        let (x, y) = (event.scrollingDeltaX(), event.scrollingDeltaY());
        if self.passes_on.get().is_none() && (x != 0.0 || y != 0.0) {
            let along = if y.abs() >= x.abs() { y } else { x };
            self.passes_on.set(Some(!has_way(along)));
        }
        self.passes_on.get().unwrap_or(false)
    }
}

/// Whether a movement of the fingers begins with this event, or it is of a wheel.
fn is_new(event: &NSEvent) -> bool {
    let begins = NSEventPhase::Began | NSEventPhase::MayBegin;
    let phase = event.phase();
    event.momentumPhase() == NSEventPhase::None
        && (phase == NSEventPhase::None || phase.intersects(begins))
}

/// What the ring of the focus lies around in a view that scrolls: what is in view of it.
pub(super) fn ring(view: &NSView) -> NSRect {
    const WIDTH: f64 = 4.0;
    let mut ring = view.visibleRect();
    ring.origin.x += WIDTH;
    ring.origin.y += WIDTH;
    ring.size.width = (ring.size.width - 2.0 * WIDTH).max(0.0);
    ring.size.height = (ring.size.height - 2.0 * WIDTH).max(0.0);
    ring
}

/// The width of a vertical bar and the height of a horizontal one, if it takes room.
pub(crate) fn bar_size(main: MainThreadMarker) -> f64 {
    let style = NSScroller::preferredScrollerStyle(main);
    if style == NSScrollerStyle::Overlay {
        return 0.0;
    }
    NSScroller::scrollerWidthForControlSize_scrollerStyle(NSControlSize::Regular, style, main)
}

/// What the view with the content of a ScrollView or a List knows.
pub(crate) struct Content {
    shared: Weak<Shared>,
    is_list: Cell<bool>,
    /// Whether it takes the focus, so that the keys can scroll it.
    is_stop: Cell<bool>,
}

define_class!(
    /// Everything in a ScrollView or a List. It counts from the top, as the core does.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Content]
    pub(crate) struct DocumentView;

    impl DocumentView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            self.ivars().is_stop.get()
        }

        /// `NSScrollView` would have Tab go on from itself, and so to this again. The key
        /// may come from a button in it, which has no use for it.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !guard(|| super::go_with_tab(&self.focus(), event)) {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        /// The ring of the focus is drawn around this, and is to be in view.
        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            ring(self)
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            NSBezierPath::fillRect(ring(self));
        }

        /// What a screen reader finds in it: the groups too, which are no views.
        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Option<Retained<NSArray>> {
            let own = guard(|| {
                let shared = self.ivars().shared.upgrade()?;
                let node = shared.node_of(self)?;
                match self.is_list() {
                    true => Some(shared.accessible_rows(node)),
                    false => shared.accessible_in_view(node),
                }
            });
            if own.is_some() {
                own
            } else {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), accessibilityChildren] }
            }
        }

        /// Of a List: those that a screen reader finds, as only they are there.
        #[unsafe(method_id(accessibilityRows))]
        fn accessibility_rows(&self) -> Option<Retained<NSArray>> {
            self.rows()
        }

        #[unsafe(method_id(accessibilityVisibleRows))]
        fn accessibility_visible_rows(&self) -> Option<Retained<NSArray>> {
            self.rows()
        }

        /// Of a List: how many rows there are, with those that have no view.
        #[unsafe(method(accessibilityRowCount))]
        fn accessibility_row_count(&self) -> NSInteger {
            let count = guard(|| {
                let shared = self.ivars().shared.upgrade()?;
                shared.row_count(shared.node_of(self)?)
            });
            count.map_or(0, |count| NSInteger::try_from(count).unwrap_or(NSInteger::MAX))
        }
    }
);

impl DocumentView {
    fn new(main: MainThreadMarker, listener: &Listener) -> Retained<DocumentView> {
        let this = DocumentView::alloc(main).set_ivars(Content {
            shared: listener.ivars().clone(),
            is_list: Cell::new(false),
            is_stop: Cell::new(false),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<DocumentView> = unsafe { msg_send![super(this), init] };
        this.setFocusRingType(NSFocusRingType::Exterior);
        this
    }

    /// Whether Tab stops here. That is for the setting "Keyboard navigation" alone:
    /// without it Tab goes to text fields.
    pub fn set_stop(&self, is_stop: bool) {
        let has_all_keys =
            NSApplication::sharedApplication(self.mtm()).isFullKeyboardAccessEnabled();
        self.ivars().is_stop.set(is_stop && has_all_keys);
    }

    pub fn is_stop(&self) -> bool {
        self.ivars().is_stop.get()
    }

    /// Whether the view of a List takes the focus. Tab stops there also without the setting,
    /// as it does at every list of macOS.
    pub fn set_takes_focus(&self, takes_focus: bool) {
        self.ivars().is_stop.set(takes_focus);
    }

    /// The ring of the focus lies along the edge of what is in view, which has moved.
    pub fn follow_ring(&self) {
        let window = self.window();
        let focus = window.and_then(|window| window.firstResponder());
        if focus.is_some_and(|focus| std::ptr::addr_eq(&raw const *focus, self)) {
            self.noteFocusRingMaskChanged();
        }
    }

    pub fn is_list(&self) -> bool {
        self.ivars().is_list.get()
    }

    /// The view with the focus, if that is in this one.
    fn focus(&self) -> Retained<NSView> {
        let focus = self.window().and_then(|window| window.firstResponder());
        let focus = focus.and_then(|focus| focus.downcast::<NSView>().ok());
        let focus = focus.filter(|focus| focus.isDescendantOf(self));
        focus.unwrap_or_else(|| retain(self))
    }

    fn rows(&self) -> Option<Retained<NSArray>> {
        guard(|| {
            let shared = self.ivars().shared.upgrade()?;
            let list = shared.node_of(self).filter(|_| self.is_list())?;
            Some(shared.accessible_rows(list))
        })
    }
}
