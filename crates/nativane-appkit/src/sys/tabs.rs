//! The views of Tabs: the row of tabs with the box around the pages, and a page.
//!
//! `NSTabView` is on the screen a row of segments over the edge of a box, but it keeps the
//! row to itself: no tab of it can be disabled. So here it draws the box alone, and says
//! where a page is in it, and the row is an `NSSegmentedControl` of the backend.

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

/// The size of the box of which AppKit is asked where a page is in it.
const LENGTH: f64 = 1000.0;

/// What the views of Tabs know.
pub(crate) struct OfTabs {
    frame: Retained<NSTabView>,
    row: Retained<NSSegmentedControl>,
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
        let frame = new_box(main);
        let row = NSSegmentedControl::new(main);
        row.setTrackingMode(NSSegmentSwitchTracking::SelectOne);
        row.setSegmentCount(0);
        // SAFETY: the method takes the sender. The row does not hold its target, and the
        // backend takes that away from it before it drops the listener.
        unsafe {
            row.setTarget(Some(listener));
            row.setAction(Some(sel!(pageChosen:)));
        }
        let this = TabsView::alloc(main).set_ivars(OfTabs { frame, row });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<TabsView> = unsafe { msg_send![super(this), init] };
        this.addSubview(&this.ivars().frame);
        this.addSubview(&this.ivars().row);
        // It is the box alone, without a tab.
        this.ivars().frame.setAccessibilityElement(false);
        if let Some(cell) = this.ivars().row.cell() {
            // SAFETY: a constant of the system.
            cell.setAccessibilityRole(Some(unsafe { NSAccessibilityTabGroupRole }));
        }
        this
    }

    pub fn row(&self) -> &NSSegmentedControl {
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
        let OfTabs { frame, row } = self.ivars();
        let size = self.bounds().size;
        let around = frame.frameForAlignmentRect(NSRect::new(NSPoint::ZERO, size));
        if frame.frame() != around {
            frame.setFrame(around);
        }
        let natural = row.intrinsicContentSize();
        let width = (size.width - 2.0 * EDGE).min(natural.width.ceil()).max(0.0);
        let left = ((size.width - width) / 2.0).floor();
        let place = NSRect::new(NSPoint::new(left, 0.0), NSSize::new(width, natural.height));
        let place = row.frameForAlignmentRect(place);
        if row.frame() != place {
            row.setFrame(place);
        }
        // Nothing of it is to lie over a neighbour. Where it has room it is not cut, which
        // would take from the ring of the focus.
        self.setClipsToBounds(size.height < natural.height || size.width < 2.0 * EDGE);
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
    frame.setFrame(frame.frameForAlignmentRect(all));
    let (own, outer) = (
        frame.contentRect(),
        frame.alignmentRectForFrame(frame.bounds()),
    );
    let row = NSSegmentedControl::new(main).intrinsicContentSize().height;
    let top = (own.origin.y - outer.origin.y).max(row);
    let left = own.origin.x - outer.origin.x;
    [
        top,
        outer.size.width - own.size.width - left,
        outer.size.height - own.size.height - top,
        left,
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
