//! The views of Tabs: the row of tabs with the box around the pages, and a page.
//!
//! An `NSTabView` shows a row of segments over the edge of a box, but it keeps the row to
//! itself: no tab of it can be disabled. So here it draws the box alone, and says where a
//! page is in it, and the row is an `NSSegmentedControl` of the backend. That lets through
//! what is behind it, so the box has a hole there: it is drawn in three parts around it.

use std::rc::Weak;

use nativane_core::NodeId;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityTabButtonSubrole, NSAccessibilityTabGroupRole,
    NSSegmentSwitchTracking, NSSegmentedControl, NSTabView, NSView,
};
use objc2_foundation::{NSArray, NSInteger, NSPoint, NSRect, NSSize, NSString};

use super::classes::{Listener, guard};
use crate::backend::{Shared, retain};

/// A tab as the row and a screen reader have it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TabLook {
    /// Without line breaks.
    pub text: String,
    /// What a screen reader says for it, if that is not the text.
    pub label: String,
    pub description: String,
    pub is_enabled: bool,
}

/// How far the row stays away from the left and the right edge of the box at least, as in
/// an `NSTabView`.
const EDGE: f64 = 4.0;

/// AppKit makes no segment narrower than this, whatever is left of its text then.
const LEAST: f64 = 24.0;

/// The size of the box of which AppKit is asked where a page is in it.
const LENGTH: f64 = 1000.0;

/// What the views of Tabs know.
pub(crate) struct OfTabs {
    /// To the left of the row, to the right of it and below it.
    parts: [Retained<BoxPart>; 3],
    row: Retained<TabRow>,
}

define_class!(
    /// The row of tabs. The backend knows what its keys do.
    // SAFETY: `NSSegmentedControl` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSSegmentedControl)]
    #[thread_kind = MainThreadOnly]
    pub(crate) struct TabRow;

    impl TabRow {
        /// There is nothing to choose without a page.
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            // SAFETY: with what this method was called with.
            let own: bool = unsafe { msg_send![super(self), acceptsFirstResponder] };
            own && self.selectedSegment() >= 0
        }
    }
);

impl TabRow {
    fn new(main: MainThreadMarker) -> Retained<TabRow> {
        let this = TabRow::alloc(main).set_ivars(());
        // SAFETY: the initializer of `NSSegmentedControl`.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    /// Shows a part of the box, and cuts off the rest.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<NSTabView>]
    struct BoxPart;

    impl BoxPart {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl BoxPart {
    fn new(main: MainThreadMarker) -> Retained<BoxPart> {
        let this = BoxPart::alloc(main).set_ivars(new_box(main));
        // SAFETY: the initializer of `NSView`.
        let this: Retained<BoxPart> = unsafe { msg_send![super(this), init] };
        this.setClipsToBounds(true);
        // It is no `NSTabView` with tabs for a screen reader.
        this.ivars().setAccessibilityElement(false);
        this.addSubview(this.ivars());
        this
    }

    /// Shows this part of a box of a size, in the place where that has it.
    fn show(&self, part: NSRect, size: NSSize) {
        if self.frame() != part {
            self.setFrame(part);
        }
        let own = self.ivars();
        let corner = NSPoint::new(-part.origin.x, -part.origin.y);
        let place = own.frameForAlignmentRect(NSRect::new(corner, size));
        if own.frame() != place {
            own.setFrame(place);
        }
    }
}

define_class!(
    /// The row of tabs, in the middle over the edge of the box around the pages. These are
    /// beside this view, and over it.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = OfTabs]
    pub(crate) struct TabsView;

    impl TabsView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// The box would take the focus for a click.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, place: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: with what this method was called with.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: place] };
            hit.map(|hit| match hit.isDescendantOf(&self.ivars().row) {
                true => hit,
                false => retain(self),
            })
        }
    }
);

impl TabsView {
    /// Without tabs. The row tells `listener` which tab the user has chosen.
    pub fn new(main: MainThreadMarker, listener: &Listener) -> Retained<TabsView> {
        let parts = [(); 3].map(|()| BoxPart::new(main));
        let row = TabRow::new(main);
        row.setTrackingMode(NSSegmentSwitchTracking::SelectOne);
        row.setSegmentCount(0);
        // SAFETY: the method takes the sender. The row does not hold its target, and the
        // backend takes that away from it before it drops the listener.
        unsafe {
            row.setTarget(Some(listener));
            row.setAction(Some(sel!(pageChosen:)));
        }
        let this = TabsView::alloc(main).set_ivars(OfTabs { parts, row });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<TabsView> = unsafe { msg_send![super(this), init] };
        this.ivars()
            .parts
            .iter()
            .for_each(|part| this.addSubview(part));
        this.addSubview(&this.ivars().row);
        if let Some(cell) = this.ivars().row.cell() {
            // SAFETY: a constant of the system.
            cell.setAccessibilityRole(Some(unsafe { NSAccessibilityTabGroupRole }));
        }
        this
    }

    pub fn row(&self) -> &TabRow {
        &self.ivars().row
    }

    /// Gives the row these tabs.
    pub fn set_tabs(&self, tabs: &[TabLook]) {
        let row = self.row();
        row.setSegmentCount(tabs.len().cast_signed());
        for (place, tab) in tabs.iter().enumerate() {
            let place = place.cast_signed();
            row.setLabel_forSegment(&NSString::from_str(&tab.text), place);
            row.setEnabled_forSegment(tab.is_enabled, place);
        }
        let told = row.cell().and_then(|cell| cell.accessibilityChildren());
        let told = told.map(|told| told.to_vec()).unwrap_or_default();
        for (segment, tab) in told.iter().zip(tabs) {
            name_segment(segment, tab);
        }
    }

    /// The place of the tab that is shown as the chosen one.
    pub fn chosen(&self) -> Option<usize> {
        usize::try_from(self.row().selectedSegment()).ok()
    }

    /// Shows a tab as the chosen one, or none, and tells nobody.
    pub fn choose(&self, tab: Option<usize>) {
        if self.chosen() != tab {
            let none: NSInteger = -1;
            self.row()
                .setSelectedSegment(tab.map_or(none, usize::cast_signed));
        }
    }

    /// How wide all tabs are beside each other, with the edges of the box.
    pub fn natural_width(&self) -> f64 {
        match self.row().segmentCount() {
            0 => 0.0,
            _ => self.row().intrinsicContentSize().width.ceil() + 2.0 * EDGE,
        }
    }

    /// Puts the row and the box into their places. Where the row has too little room,
    /// AppKit shortens the texts.
    pub fn arrange(&self) {
        let OfTabs { parts, row } = self.ivars();
        let size = self.bounds().size;
        let natural = row.intrinsicContentSize();
        let width = (size.width - 2.0 * EDGE).min(natural.width.ceil()).max(0.0);
        let left = ((size.width - width) / 2.0).floor();
        let rect = |x: f64, y: f64, width: f64, height: f64| {
            NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
        };
        let place = rect(left, 0.0, width, natural.height);
        if row.frame() != place {
            row.setFrame(place);
        }
        let (right, height) = (left + width, natural.height);
        let below = (size.height - height).max(0.0);
        let places = [
            rect(0.0, 0.0, left, height),
            rect(right, 0.0, (size.width - right).max(0.0), height),
            rect(0.0, height, size.width, below),
        ];
        for (part, place) in parts.iter().zip(places) {
            part.show(place, size);
        }
        // Nothing of it is to lie over a neighbour. Where it has room it is not cut, which
        // would take from the ring of the focus.
        let least = row.segmentCount() as f64 * LEAST + 2.0 * EDGE;
        self.setClipsToBounds(size.height < height || size.width < least);
    }
}

/// The box of an `NSTabView`, with the place for a row of tabs over its upper edge.
fn new_box(main: MainThreadMarker) -> Retained<NSTabView> {
    NSTabView::new(main)
}

/// What the row of tabs and the box keep of the Tabs for themselves: at the top, the
/// right, the bottom and the left.
pub(crate) fn tabs_insets(main: MainThreadMarker) -> [f64; 4] {
    let frame = new_box(main);
    let all = NSRect::new(NSPoint::ZERO, NSSize::new(LENGTH, LENGTH));
    frame.setFrame(all);
    let row = NSSegmentedControl::new(main);
    row.setSegmentCount(1);
    let row = row.intrinsicContentSize().height;
    // It counts from the top.
    let (page, edges) = (frame.contentRect(), frame.alignmentRectInsets());
    let right = page.origin.x + page.size.width;
    let bottom = page.origin.y + page.size.height;
    [
        (page.origin.y - edges.top).max(row),
        LENGTH - right - edges.right,
        LENGTH - bottom - edges.bottom,
        page.origin.x - edges.left,
    ]
}

/// Says to a screen reader what a segment of the row is.
fn name_segment(segment: &AnyObject, tab: &TabLook) {
    let is_named = !tab.label.is_empty();
    let name = if is_named { &tab.label } else { &tab.text };
    let name = NSString::from_str(name);
    let help = (!tab.description.is_empty()).then(|| NSString::from_str(&tab.description));
    // SAFETY: AppKit gives an object for accessibility for each segment, which has these
    // methods of `NSAccessibility`. The subrole is a constant of the system.
    unsafe {
        let _: () = msg_send![segment, setAccessibilitySubrole: NSAccessibilityTabButtonSubrole];
        let _: () = msg_send![segment, setAccessibilityLabel: &*name];
        let _: () = msg_send![segment, setAccessibilityHelp: help.as_deref()];
    }
}

/// What the view of a page knows.
pub(crate) struct OfPage {
    shared: Weak<Shared>,
    page: NodeId,
}

define_class!(
    /// The view with what is on a page. It counts from the top, as the core does, and cuts
    /// off what is larger than the page.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = OfPage]
    pub(crate) struct PageView;

    impl PageView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// The groups in it too, which are no views.
        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Option<Retained<NSArray>> {
            let own = guard(|| {
                let shared = self.ivars().shared.upgrade()?;
                shared.accessible_in_view(self.ivars().page)
            });
            if own.is_some() {
                own
            } else {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), accessibilityChildren] }
            }
        }
    }
);

impl PageView {
    pub fn new(main: MainThreadMarker, listener: &Listener, page: NodeId) -> Retained<PageView> {
        let this = PageView::alloc(main).set_ivars(OfPage {
            shared: listener.ivars().clone(),
            page,
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<PageView> = unsafe { msg_send![super(this), init] };
        this.setClipsToBounds(true);
        super::make_group(&this, true);
        this
    }
}
