//! The view that a program puts into its window for an embedded Window, and what the backend
//! has to know of the events there.

use std::cell::{Cell, RefCell};
use std::ptr::{NonNull, null_mut};
use std::rc::Weak;

use block2::RcBlock;
use objc2::rc::{Retained, Weak as ObjectWeak};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultHigh, NSLayoutPriorityDefaultLow, NSView, NSWindow,
};
use objc2_foundation::{NSRect, NSSize};

use super::around;
use super::classes::guard;
use crate::backend::Shared;
use nativane_core::NodeId;

/// Tells the backend when nobody has the shell any more, as it goes with this.
struct Lost(Weak<Shared>, NodeId);

impl Drop for Lost {
    fn drop(&mut self) {
        if let Some(shared) = self.0.upgrade() {
            shared.lose(self.1);
        }
    }
}

pub(crate) struct OfShell {
    lost: Lost,
    /// Not less wide and not less high than what the content needs. The view holds them, and
    /// they hold what they were made of, which leads back to it.
    least: RefCell<Vec<ObjectWeak<NSLayoutConstraint>>>,
    least_size: Cell<NSSize>,
    /// Itself, until it is in a view, if nobody else may hold it before.
    kept: RefCell<Option<Retained<Shell>>>,
    was_kept: Cell<bool>,
}

define_class!(
    /// What the program gets. The content area of the Window is in it.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = OfShell]
    pub(crate) struct Shell;

    impl Shell {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(viewDidMoveToSuperview))]
        fn did_move_to_superview(&self) {
            // SAFETY: the method of `NSView` has these arguments.
            let () = unsafe { msg_send![super(self), viewDidMoveToSuperview] };
            if around(self).is_some() {
                self.let_go();
            }
        }

        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            self.ask(NSSize::ZERO, |shared, node| shared.size_wanted(node))
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.ask((), |shared, node| shared.shell_sized(node));
        }

        /// Not at once: a constraint that changes while AppKit gives the views their frames
        /// has no effect before something else changes.
        #[unsafe(method(updateConstraints))]
        fn update_constraints(&self) {
            self.follow_least_size();
            // SAFETY: the method takes nothing.
            unsafe { msg_send![super(self), updateConstraints] }
        }

        /// The program gives it the focus, which goes on to a control.
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            self.ask((), |shared, node| shared.enter_later(node));
            true
        }
    }
);

impl Shell {
    /// Until it is in a view, or the Window has gone. Once, as from then on it is held like
    /// any other view.
    pub fn keep_until_placed(&self) {
        if !self.ivars().was_kept.replace(true) && around(self).is_none() {
            self.ivars().kept.replace(Some(self.retain()));
        }
    }

    pub fn let_go(&self) {
        // Not borrowed any more, as it may end with this.
        let kept = self.ivars().kept.take();
        drop(kept);
    }

    pub fn new(main: MainThreadMarker, shared: Weak<Shared>, node: NodeId) -> Retained<Shell> {
        let this = Shell::alloc(main).set_ivars(OfShell {
            lost: Lost(shared, node),
            least: RefCell::default(),
            least_size: Cell::new(NSSize::ZERO),
            kept: RefCell::default(),
            was_kept: Cell::new(false),
        });
        // SAFETY: the initializer of `NSView`, which the class does not change.
        let shell: Retained<Shell> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // What does not fit is cut off here and does not lie over a neighbour.
        shell.setClipsToBounds(true);
        super::make_group(&shell, true);
        // It takes less than its natural size before the window grows for it, but not less
        // than the least one, for which there are constraints as strong as those of a control.
        for direction in [
            NSLayoutConstraintOrientation::Horizontal,
            NSLayoutConstraintOrientation::Vertical,
        ] {
            shell.setContentCompressionResistancePriority_forOrientation(
                NSLayoutPriorityDefaultLow,
                direction,
            );
        }
        let least = [shell.widthAnchor(), shell.heightAnchor()].map(|length| {
            let least = length.constraintGreaterThanOrEqualToConstant(0.0);
            least.setPriority(NSLayoutPriorityDefaultHigh);
            least.setActive(true);
            ObjectWeak::from_retained(&least)
        });
        shell.ivars().least.replace(least.into());
        shell
    }

    /// Asks the backend, as long as the Window is there.
    fn ask<T: Default>(&self, without: T, work: impl FnOnce(&Shared, NodeId) -> T) -> T {
        let Lost(shared, node) = &self.ivars().lost;
        guard(|| shared.upgrade().map(|shared| work(&shared, *node))).unwrap_or(without)
    }

    /// Has Auto Layout ask for the natural size again, and gives it the least one.
    pub fn ask_again(&self, least: NSSize) {
        self.ivars().least_size.set(least);
        self.invalidateIntrinsicContentSize();
        self.setNeedsUpdateConstraints(true);
    }

    fn follow_least_size(&self) {
        let NSSize { width, height } = self.ivars().least_size.get();
        let least = self.ivars().least.borrow();
        for (constraint, length) in least.iter().zip([width, height]) {
            if let Some(constraint) = constraint.load()
                && constraint.constant() != length
            {
                constraint.setConstant(length);
            }
        }
    }
}

/// Is shown the keys that go down and the clicks before `NSApplication` hands them on. Those
/// of the loops in which AppKit follows the mouse or a menu are not among them.
pub(crate) struct Monitor(Option<Retained<AnyObject>>);

impl Monitor {
    /// `takes` says whether an event is done with.
    pub fn new(takes: impl Fn(&NSEvent) -> bool + 'static) -> Monitor {
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
            // SAFETY: AppKit gives an event, which lives longer than this call.
            let is_taken = guard(|| takes(unsafe { event.as_ref() }));
            if is_taken { null_mut() } else { event.as_ptr() }
        });
        let events =
            NSEventMask::KeyDown | NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
        // SAFETY: the block returns the event that it got, or none. It is called on the main
        // thread, on which this is, as whoever makes one has a backend.
        let monitor =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(events, &handler) };
        Monitor(monitor)
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(monitor) = &self.0 {
            // SAFETY: it is one of `addLocalMonitorForEventsMatchingMask`, and is removed once.
            unsafe { NSEvent::removeMonitor(monitor) };
        }
    }
}

/// The view that the user sees at the place of an event in a window.
pub(crate) fn view_under(window: &NSWindow, event: &NSEvent) -> Option<Retained<NSView>> {
    let content = window.contentView()?;
    let around = super::around(&content)?;
    content.hitTest(around.convertPoint_fromView(event.locationInWindow(), None))
}

/// Where the links for Tab lead that begin at a shell.
pub(crate) enum Way {
    /// Out of it, to this view.
    Out(Retained<NSView>),
    /// Around in it, or the shell leads nowhere itself.
    Nowhere,
    /// To a view in it that is not linked any more, as its control is gone.
    Broken,
}

pub(crate) fn way_from(shell: &NSView) -> Way {
    // Of links that go around without the first of them.
    const MOST: usize = 100_000;
    // SAFETY: AppKit takes a view out of the links to it before it is gone.
    let next = |view: &NSView| unsafe { view.nextKeyView() };
    let Some(first) = next(shell) else {
        return Way::Nowhere;
    };
    let mut view = first.clone();
    for _ in 0..MOST {
        if !view.isDescendantOf(shell) {
            let window = view.window();
            return match window == shell.window() {
                true => Way::Out(view),
                // A control that has just been taken out.
                false if window.is_none() => Way::Broken,
                false => Way::Nowhere,
            };
        }
        view = match next(&view) {
            None => return Way::Broken,
            Some(next) if next == first || std::ptr::eq(&*next, shell) => return Way::Nowhere,
            Some(next) => next,
        };
    }
    Way::Nowhere
}

/// Whether the program has hidden itself. Its windows are off the screen then, and come back.
pub(crate) fn is_hidden(main: MainThreadMarker) -> bool {
    NSApplication::sharedApplication(main).isHidden()
}
