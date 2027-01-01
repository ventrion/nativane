//! The canvas of macOS: a view of a class of its own, which draws with Core Graphics and the
//! texts of AppKit (`appkit_paint.rs`). The parts are no views but places in it, which a
//! screen reader gets as radio buttons (`appkit_reader.rs`).
//!
//! The pen draws when the view gets its size, so within the layout, and else when the loop
//! comes to it, or right before a picture if that is sooner.

// To define a class of Objective-C, and to have it called, is `unsafe`.
#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibilityPostNotification, NSAccessibilityRole, NSApplication, NSBezierPath, NSEvent,
    NSEventModifierFlags, NSEventType, NSView, NSWindow, NSWindowOcclusionState, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer,
};
use objc2_quartz_core::CADisplayLink;

use crate::library::{CanvasShape, Error, Part};
use crate::platform::Drawing;

#[path = "appkit_paint.rs"]
mod paint;
#[path = "appkit_reader.rs"]
mod reader;

pub type Widget = Retained<NSView>;

/// How often the timer comes where macOS has no clock of the screen for a view, which is
/// before macOS 14.
const PICTURE: f64 = 1.0 / 60.0;
/// How often it comes beside that clock. It stands still while the view is on no screen that
/// is on, and what glides has to end then too.
const WATCH: f64 = 0.25;

// What `NSEvent` has for the keys, wherever they are and whatever they type.
const RETURN: [u16; 2] = [36, 76];
const SPACE: u16 = 49;
const LEFT: u16 = 123;
const RIGHT: u16 = 124;
const DOWN: u16 = 125;
const UP: u16 = 126;

pub struct View(Retained<CanvasView>);

/// What calls the view while something glides.
struct Clock {
    screen: Option<Retained<CADisplayLink>>,
    timer: Retained<NSTimer>,
}

impl Drop for Clock {
    /// Both hold the view until then.
    fn drop(&mut self) {
        if let Some(screen) = &self.screen {
            screen.invalidate();
        }
        self.timer.invalidate();
    }
}

#[derive(Default)]
struct Own {
    drawing: OnceCell<Weak<Drawing>>,
    shapes: RefCell<Vec<CanvasShape>>,
    /// Those that can be chosen, in the order of the elements for a screen reader.
    parts: RefCell<Vec<Part>>,
    elements: RefCell<Vec<Retained<reader::Element>>>,
    value: RefCell<String>,
    /// The place of the part that has the focus while the view has it.
    focus: Cell<usize>,
    /// None before the first layout.
    size: Cell<Option<[f64; 2]>>,
    /// The size of a drawing with an error before that, which is no reason for another one
    /// if the layout brings the same.
    tried: Cell<Option<[f64; 2]>>,
    /// Whether a picture has shown a drawing.
    is_seen: Cell<bool>,
    is_painting: Cell<bool>,
    /// The name of the part that the button of the mouse went down on.
    pressed: RefCell<Option<String>>,
    /// Whether [`wake`](CanvasView::wake) is on its way.
    waits: Cell<bool>,
    /// Whether the pen has drawn while the view was painted, maybe into a picture for an
    /// agent only.
    owes_picture: Cell<bool>,
    /// Whether a screen reader has yet to hear where the focus is.
    owes_focus: Cell<bool>,
    clock: RefCell<Option<Clock>>,
    /// Whether the drawing wants another tick of it.
    wants_tick: Cell<bool>,
}

define_class!(
    // SAFETY: `NSView` has no requirements for these methods, which call it where it does
    // something itself, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "NativaneCanvas"]
    #[ivars = Own]
    struct CanvasView;

    impl CanvasView {
        /// Places are from the upper left corner.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.placed([size.width, size.height]);
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            let own = self.ivars();
            // Never a picture without the drawing.
            let before = own.is_painting.replace(true);
            self.draw();
            own.is_painting.set(before);
            paint::paint(self, &own.shapes.borrow(), self.is_enabled());
            let is_drawn = self.drawing().is_some_and(|drawing| drawing.is_drawn());
            own.is_seen.set(own.is_seen.get() || is_drawn);
        }

        /// Dark or light, a stronger contrast, another colour of the user.
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn look_changed(&self) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.repaint();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn screen_changed(&self) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.repaint();
        }

        // ---------------------------------------------- the focus -----

        /// Not with a click on it: no button of macOS takes the focus then.
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            // Maybe before there was a layout.
            if let Some(drawing) = self.drawing() {
                drawing.draw_first();
            }
            !self.ivars().parts.borrow().is_empty() && !self.is_clicked()
        }

        /// Tab stops at radio buttons only with the setting "Keyboard navigation".
        #[unsafe(method(canBecomeKeyView))]
        fn can_become_key_view(&self) -> bool {
            let has_all_keys =
                NSApplication::sharedApplication(self.mtm()).isFullKeyboardAccessEnabled();
            // SAFETY: with what this method was called with.
            has_all_keys && unsafe { msg_send![super(self), canBecomeKeyView] }
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            self.ivars().focus.set(self.chosen().unwrap_or(0));
            // SAFETY: with what this method was called with.
            let has_it: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if has_it {
                // Once the window knows it.
                self.tell_focus_later();
            }
            has_it
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.ring()
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(self.ring(), 3.0, 3.0).fill();
        }

        // -------------------------------------- the mouse and keys -----

        /// A click on a part chooses it also in a window that is not in front, as one on a
        /// button does.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let part = self.part_at(self.place_of_event(event));
            let is_part = part.is_some();
            self.ivars().pressed.replace(part);
            if !is_part {
                // SAFETY: with what this method was called with.
                let () = unsafe { msg_send![super(self), mouseDown: event] };
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.released_at(self.place_of_event(event));
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !self.takes_key(event) {
                // SAFETY: with what this method was called with.
                let () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }

        // ------------------------------------------------ the loop -----

        /// Something waits to be told or drawn.
        #[unsafe(method(nativaneWake))]
        fn wake(&self) {
            self.ivars().waits.set(false);
            if let Some(drawing) = self.drawing() {
                drawing.tell_change();
            }
            self.draw();
            if self.ivars().owes_picture.take() {
                self.setNeedsDisplay(true);
            }
            if self.ivars().owes_focus.get() {
                self.tell_focus();
            }
        }

        // SAFETY: the signature is that of an action, whose sender is the clock.
        #[unsafe(method(nativaneTick:))]
        fn tick(&self, _: Option<&AnyObject>) {
            let own = self.ivars();
            own.wants_tick.set(false);
            if let Some(drawing) = self.drawing() {
                drawing.set_due();
                drawing.draw();
            }
            if !own.wants_tick.get() {
                drop(own.clock.take());
            }
        }

        // ------------------------------------------ screen readers -----

        /// All that a screen reader is told goes through here, so that a test can hear it.
        // SAFETY: both are objects, and the sender gives a notification and who it is about.
        #[unsafe(method(nativanePost:from:))]
        fn post(&self, what: &NSString, from: &AnyObject) {
            // SAFETY: an element or the view, which both take part.
            unsafe { NSAccessibilityPostNotification(from, what) };
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            true
        }

        #[unsafe(method(isAccessibilityEnabled))]
        fn is_accessibility_enabled(&self) -> bool {
            self.is_enabled()
        }

        #[unsafe(method_id(accessibilityRole))]
        fn accessibility_role(&self) -> Option<Retained<NSAccessibilityRole>> {
            Some(reader::role(self.ivars().parts.borrow().is_empty()))
        }

        /// The name for people is that of the view around, as an application names the node
        /// and not the view in it.
        #[unsafe(method_id(accessibilityLabel))]
        fn accessibility_label(&self) -> Option<Retained<NSString>> {
            // SAFETY: AppKit keeps the view around as long as this one is in it.
            let around = unsafe { self.superview() };
            // SAFETY: a method of every view, with its type.
            around.and_then(|around| unsafe { msg_send![&around, accessibilityLabel] })
        }

        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Option<Retained<NSArray>> {
            let elements = self.ivars().elements.borrow();
            let elements: Vec<&AnyObject> = elements.iter().map(|one| one.as_ref()).collect();
            Some(NSArray::from_slice(&elements))
        }

        #[unsafe(method_id(accessibilitySelectedChildren))]
        fn accessibility_selected_children(&self) -> Option<Retained<NSArray>> {
            let chosen = self.chosen().and_then(|place| self.element(place));
            let chosen: Vec<&AnyObject> = chosen.iter().map(|one| one.as_ref()).collect();
            Some(NSArray::from_slice(&chosen))
        }

        #[unsafe(method_id(accessibilityFocusedUIElement))]
        fn accessibility_focus(&self) -> Option<Retained<AnyObject>> {
            let focus = self.ivars().focus.get();
            let element = self.element(focus).filter(|_| self.has_focus());
            Some(element.map_or_else(|| self.retain().into(), Into::into))
        }

        /// The uppermost part at a place on the screen, or else the whole.
        #[unsafe(method_id(accessibilityHitTest:))]
        fn accessibility_hit_test(&self, place: NSPoint) -> Option<Retained<AnyObject>> {
            let element = self.element_at(place);
            Some(element.map_or_else(|| self.retain().into(), Into::into))
        }
    }

    // SAFETY: it has no requirements.
    unsafe impl NSObjectProtocol for CanvasView {}
);

impl View {
    pub fn new() -> Result<View, Error> {
        let main = MainThreadMarker::new()
            .ok_or_else(|| Error::Platform("views are for the main thread only".into()))?;
        let view = CanvasView::alloc(main).set_ivars(Own::default());
        // SAFETY: the initializer of `NSView`.
        let view: Retained<CanvasView> = unsafe { msg_send![super(view), init] };
        // The default depends on what the program was linked for. What a letter has beyond the
        // room of its text is shown.
        view.setClipsToBounds(false);
        Ok(View(view))
    }

    pub(crate) fn connect(&self, drawing: Weak<Drawing>) {
        self.0.ivars().drawing.get_or_init(|| drawing);
    }

    pub fn widget(&self) -> Widget {
        self.0.clone().into_super()
    }

    pub fn address(&self) -> *mut c_void {
        Retained::as_ptr(&self.0).cast_mut().cast()
    }

    /// Shows another drawing.
    pub fn show(&self, shapes: Vec<CanvasShape>, parts: Vec<Part>, value: &str) {
        let own = self.0.ivars();
        own.tried.set(None);
        own.shapes.replace(shapes);
        value.clone_into(&mut own.value.borrow_mut());
        self.0.set_parts(parts);
        self.0.repaint();
    }

    /// There was a drawing for this size with an error.
    pub fn tried(&self, size: [f64; 2]) {
        let own = self.0.ivars();
        if own.size.get().is_none() {
            own.tried.set(Some(size));
        }
    }

    /// Shows which part is chosen, as far as the drawing does not.
    pub fn choose(&self, value: &str) {
        let (view, own) = (&self.0, self.0.ivars());
        let before = view.chosen();
        value.clone_into(&mut own.value.borrow_mut());
        let chosen = view.chosen();
        if let Some(place) = chosen {
            view.move_focus(place);
        }
        if chosen != before {
            reader::tell_choice(view, chosen.and_then(|place| view.element(place)));
        }
    }

    /// Has the pen draw before the next picture.
    pub fn draw_later(&self) -> bool {
        self.0.wake_later();
        true
    }

    /// Has the loop tell what waits to be told.
    pub fn wake_later(&self) {
        self.0.wake_later();
    }

    /// That of the last layout.
    pub fn size(&self) -> [f64; 2] {
        self.0.ivars().size.get().unwrap_or_default()
    }

    pub fn time(&self) -> f64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64()
    }

    pub fn is_animated(&self) -> bool {
        // Before the first picture there is nothing that could move.
        let is_seen = self.0.ivars().is_seen.get() && self.0.is_in_view();
        is_seen && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }

    /// Tells the drawing when the next picture comes.
    pub fn animate(&self) {
        let own = self.0.ivars();
        own.wants_tick.set(true);
        if own.clock.borrow().is_none() {
            own.clock.replace(Some(self.0.start_clock()));
        }
    }

    pub fn measure(&self, text: &str, size: f64) -> [f64; 2] {
        paint::measure(text, size)
    }
}

impl Drop for View {
    /// Whoever shows the view may hold it for a while.
    fn drop(&mut self) {
        drop(self.0.ivars().clock.take());
    }
}

impl CanvasView {
    fn drawing(&self) -> Option<Rc<Drawing>> {
        self.ivars().drawing.get()?.upgrade()
    }

    /// Whether what the application is at is a click on the view, for which AppKit would give
    /// it the focus.
    fn is_clicked(&self) -> bool {
        let Some(event) = NSApplication::sharedApplication(self.mtm()).currentEvent() else {
            return false;
        };
        let number = self.window().map(|window| window.windowNumber());
        if event.r#type() != NSEventType::LeftMouseDown || number != Some(event.windowNumber()) {
            return false;
        }
        let [x, y] = self.place_of_event(&event);
        let size = self.bounds().size;
        (0.0..size.width).contains(&x) && (0.0..size.height).contains(&y)
    }

    /// Not within a picture, which shows it already. That picture may be one for an agent, and
    /// then the screen has still to be asked for one, which the loop does.
    fn repaint(&self) {
        if self.ivars().is_painting.get() {
            self.ivars().owes_picture.set(true);
            self.wake_later();
        } else {
            self.setNeedsDisplay(true);
        }
    }

    fn wake_later(&self) {
        if self.ivars().waits.replace(true) {
            return;
        }
        // SAFETY: a constant of the system.
        let modes = NSArray::from_slice(&[unsafe { NSRunLoopCommonModes }]);
        let nothing = None::<&AnyObject>;
        // SAFETY: the view has this method. The loop holds it until then.
        let () = unsafe {
            msg_send![
                self,
                performSelector: sel!(nativaneWake),
                withObject: nothing,
                afterDelay: 0.0,
                inModes: &*modes
            ]
        };
    }

    /// Has the pen draw what is due, once there is a size.
    fn draw(&self) {
        if self.ivars().size.get().is_some()
            && let Some(drawing) = self.drawing()
        {
            drawing.draw();
        }
    }

    /// The view has another size, maybe.
    fn placed(&self, size: [f64; 2]) {
        let own = self.ivars();
        if own.size.replace(Some(size)) == Some(size) {
            return;
        }
        // AppKit may have made whole pixels of it.
        let is_near = |tried: [f64; 2]| (0..2).all(|at| (tried[at] - size[at]).abs() < 1.0);
        if own.tried.take().is_some_and(is_near) {
            return;
        }
        if let Some(drawing) = self.drawing() {
            drawing.set_outdated();
            self.draw();
        }
        self.repaint();
    }

    fn start_clock(&self) -> Clock {
        let (tick, main) = (sel!(nativaneTick:), NSRunLoop::mainRunLoop());
        // SAFETY: a constant of the system.
        let mode = unsafe { NSRunLoopCommonModes };
        let has_screen = self.respondsToSelector(sel!(displayLinkWithTarget:selector:));
        let screen = has_screen.then(|| {
            // SAFETY: the view has this method, which takes the clock.
            let screen = unsafe { self.displayLinkWithTarget_selector(self, tick) };
            // SAFETY: the loop is that of this thread.
            unsafe { screen.addToRunLoop_forMode(&main, mode) };
            screen
        });
        let every = if has_screen { WATCH } else { PICTURE };
        // SAFETY: the view has this method, which takes the timer. The loop is that of this
        // thread.
        let timer = unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                every, self, tick, None, true,
            );
            main.addTimer_forMode(&timer, mode);
            timer
        };
        Clock { screen, timer }
    }

    /// Whether the user could see something of it.
    fn is_in_view(&self) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        let is_visible = NSWindowOcclusionState::Visible;
        if !window.occlusionState().contains(is_visible) || self.isHiddenOrHasHiddenAncestor() {
            return false;
        }
        // What the views around it leave of it, such as that of a ScrollView.
        let seen = self.visibleRect();
        let [width, height] = self.ivars().size.get().unwrap_or_default();
        seen.origin.x.max(0.0) < (seen.origin.x + seen.size.width).min(width)
            && seen.origin.y.max(0.0) < (seen.origin.y + seen.size.height).min(height)
    }

    /// Whether what it is in is enabled. AppKit has no disabled views, so those that can be
    /// disabled say it themselves, such as that of a NativeHost.
    fn is_enabled(&self) -> bool {
        // SAFETY: AppKit keeps a view as long as another one is in it.
        let around = |view: &Retained<NSView>| unsafe { view.superview() };
        // SAFETY: as above.
        let first = unsafe { self.superview() };
        std::iter::successors(first, around).all(|view| {
            // SAFETY: whoever has this method has it as `NSControl` does.
            !view.respondsToSelector(sel!(isEnabled)) || unsafe { msg_send![&view, isEnabled] }
        })
    }

    /// Whether the user reaches it now: enabled, on the screen, and with no Dialog over it.
    fn is_in_reach(&self) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        let modal = NSApplication::sharedApplication(self.mtm()).modalWindow();
        let is_behind = |modal: Retained<NSWindow>| *modal != *window && !window.worksWhenModal();
        self.is_enabled()
            && !self.isHiddenOrHasHiddenAncestor()
            && window.attachedSheet().is_none()
            && !modal.is_some_and(is_behind)
    }

    // ---------------------------------------------------- the parts -----

    fn set_parts(&self, parts: Vec<Part>) {
        let own = self.ivars();
        let had_focus = self.has_focus();
        let is_same = {
            let before = own.parts.borrow();
            let names = before.iter().map(|part| &part.name);
            names.eq(parts.iter().map(|part| &part.name))
        };
        let is_empty = parts.is_empty();
        if !is_same {
            let elements = self.elements_for(&parts);
            own.elements.replace(elements);
        }
        own.parts.replace(parts);
        if !is_same {
            // It stays in the canvas: on the chosen part, or on the first one.
            own.focus.set(self.chosen().unwrap_or(0));
            reader::tell_others(self);
        }
        if had_focus {
            match is_empty {
                true => _ = self.window().map(|window| window.makeFirstResponder(None)),
                false if is_same => self.noteFocusRingMaskChanged(),
                false => self.tell_focus_later(),
            }
        }
    }

    /// One for each part. That of a name that was there stays.
    fn elements_for(&self, parts: &[Part]) -> Vec<Retained<reader::Element>> {
        let mut before: std::collections::HashMap<_, _> = {
            let elements = self.ivars().elements.borrow();
            elements
                .iter()
                .map(|one| (one.name(), one.clone()))
                .collect()
        };
        let element = |part: &Part| {
            let known = before.remove(&part.name);
            known.unwrap_or_else(|| reader::Element::new(self, &part.name))
        };
        parts.iter().map(element).collect()
    }

    fn element(&self, place: usize) -> Option<Retained<reader::Element>> {
        self.ivars().elements.borrow().get(place).cloned()
    }

    /// That of the uppermost part at a place on the screen.
    fn element_at(&self, place: NSPoint) -> Option<Retained<reader::Element>> {
        let place = self.window()?.convertPointFromScreen(place);
        let place = self.convertPoint_fromView(place, None);
        let name = self.part_at([place.x, place.y])?;
        self.element(self.place_of(&name)?)
    }

    fn part(&self, name: &str) -> Option<Part> {
        let place = self.place_of(name)?;
        self.ivars().parts.borrow().get(place).cloned()
    }

    fn place_of(&self, name: &str) -> Option<usize> {
        let parts = self.ivars().parts.borrow();
        parts.iter().position(|part| part.name == name)
    }

    /// The place of the chosen part.
    fn chosen(&self) -> Option<usize> {
        self.place_of(&self.ivars().value.borrow())
    }

    fn has_focus(&self) -> bool {
        let focus = self.window().and_then(|window| window.firstResponder());
        focus.is_some_and(|focus| std::ptr::addr_eq(Retained::as_ptr(&focus), self))
    }

    /// The place of the ring.
    fn ring(&self) -> NSRect {
        let parts = self.ivars().parts.borrow();
        let part = parts.get(self.ivars().focus.get());
        part.map_or(NSRect::ZERO, |part| paint::rect(frame_of(part)))
    }

    /// Another part has the focus, as far as the view has it.
    fn move_focus(&self, place: usize) {
        if self.ivars().focus.replace(place) != place && self.has_focus() {
            self.tell_focus();
        }
    }

    /// When the loop comes to it.
    fn tell_focus_later(&self) {
        self.ivars().owes_focus.set(true);
        self.wake_later();
    }

    fn tell_focus(&self) {
        if self.has_focus() {
            self.ivars().owes_focus.set(false);
            self.noteFocusRingMaskChanged();
            if let Some(element) = self.element(self.ivars().focus.get()) {
                reader::tell_focus(self, &element);
            }
        }
    }

    fn choose(&self, name: &str) {
        if let Some(drawing) = self.drawing() {
            drawing.choose(name);
        }
    }

    /// The same for a screen reader. Returns whether that can be.
    fn choose_for_reader(&self, name: &str) -> bool {
        let can_be = self.is_in_reach() && self.place_of(name).is_some();
        if can_be {
            self.choose(name);
        }
        can_be
    }

    fn focus_for_reader(&self, name: &str) {
        if let Some(place) = self.place_of(name).filter(|_| self.is_in_reach())
            && let Some(window) = self.window()
            && (self.has_focus() || window.makeFirstResponder(Some(self)))
        {
            self.move_focus(place);
        }
    }

    /// The uppermost part at this place. While the button of the mouse is held that may lie
    /// beyond the canvas, where there is none.
    fn part_at(&self, [x, y]: [f64; 2]) -> Option<String> {
        let own = self.ivars();
        let [width, height] = own.size.get()?;
        if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
            return None;
        }
        let parts = own.parts.borrow();
        let is_there = |part: &&Part| {
            (part.x..part.x + part.width).contains(&x)
                && (part.y..part.y + part.height).contains(&y)
        };
        let part = parts.iter().rev().find(is_there);
        part.map(|part| part.name.clone())
    }

    fn place_of_event(&self, event: &NSEvent) -> [f64; 2] {
        let place = self.convertPoint_fromView(event.locationInWindow(), None);
        [place.x, place.y]
    }

    fn released_at(&self, place: [f64; 2]) {
        let pressed = self.ivars().pressed.take();
        // AppKit brings it also if it was disabled or hidden meanwhile, or a Dialog came up.
        if !self.is_in_reach() {
            return;
        }
        // As a button: with the mouse still on it. The parts may have moved meanwhile, and the
        // name that was pressed is what counts.
        let part = self.part_at(place);
        if let Some(name) = part.filter(|name| pressed.as_ref() == Some(name)) {
            // Also to the chosen part, if a screen reader has moved it away from there.
            if let Some(place) = self.place_of(&name) {
                self.move_focus(place);
            }
            self.choose(&name);
        }
    }

    /// Whether the key means something here: the arrows go to the part before or behind and
    /// choose it, around at the ends, as those of a RadioGroup do.
    fn takes_key(&self, event: &NSEvent) -> bool {
        let held = NSEventModifierFlags::Shift
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Command;
        let count = self.ivars().parts.borrow().len();
        if count == 0 || event.modifierFlags().intersects(held) {
            return false;
        }
        let step = match event.keyCode() {
            LEFT | UP => count - 1,
            RIGHT | DOWN => 1,
            SPACE => 0,
            // It does nothing, and macOS would beep.
            key => return RETURN.contains(&key),
        };
        if self.is_in_reach() {
            let place = (self.ivars().focus.get() + step) % count;
            self.move_focus(place);
            let name = self
                .ivars()
                .parts
                .borrow()
                .get(place)
                .map(|part| part.name.clone());
            if let Some(name) = name {
                self.choose(&name);
            }
        }
        true
    }
}

fn frame_of(part: &Part) -> [f64; 4] {
    [part.x, part.y, part.width, part.height]
}
