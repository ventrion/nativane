//! Section 7 of the architecture document: the pointer and keys of a user for the widget in a
//! NativeHost, made within the process.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use block2::{DynBlock, RcBlock};
use nativane_appkit::objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSEventModifierFlags as Flags, NSEventType, NSMenu,
    NSMenuItem, NSOpenPanel, NSPopover, NSPopoverBehavior, NSScrollView, NSSecureTextField,
    NSSlider, NSTextField, NSTextInputContext, NSTextView, NSTrackingArea, NSTrackingAreaOptions,
    NSView, NSViewController, NSWindow, NSWindowStyleMask,
};
use nativane_appkit::{attach, detach};
use nativane_core::{
    ActionError, Application, EventKind, HostInput, KeyPress, Modifiers, NodeId, Place,
    PointerButton, PropertyId, WidgetKind,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Imp, Sel};
use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadOnly, Message as _, define_class, msg_send, sel,
};
use objc2_foundation::{
    NSDate, NSDefaultRunLoopMode, NSObject, NSPoint, NSProcessInfo, NSRange, NSRect, NSRectEdge,
    NSRunLoop, NSSize, NSString,
};

use crate::support::{Test, Ui, handled, in_its_own_process, main_thread, platform, wheel};

crate::tests![
    a_widget_hears_what_the_pointer_does,
    a_widget_hears_keys,
    a_widget_hears_the_same_as_from_a_user,
    a_slider_is_dragged,
    a_text_field_is_typed_into_and_one_for_a_password_is_not,
    hover_comes_and_goes_and_is_refused_where_movements_are_wanted,
    only_what_a_user_reaches_gets_the_pointer,
    a_place_out_of_view_is_scrolled_to,
    a_view_of_another_process_gets_nothing,
    what_is_in_front_of_the_window_covers_it,
    a_window_that_nobody_knows_covers_it,
    a_popover_gets_nothing_but_escape,
    a_menu_gets_nothing_but_escape,
    the_keyboard_of_another_window_is_not_taken,
    nothing_is_given_while_the_person_holds_a_button_or_a_key,
    nothing_stays_pressed_when_a_drag_cannot_go_on,
    a_control_that_follows_the_pointer_gets_the_release,
    a_handler_with_a_loop_of_its_own_holds_nothing_up,
    a_panic_on_the_way_leaves_nothing_held,
    an_application_that_ends_in_a_press_leaves_nothing_behind,
    two_applications_take_turns,
    only_the_view_itself_takes_the_first_click,
    keys_stop_when_the_focus_goes_elsewhere,
    the_keys_of_the_clipboard_are_refused_in_every_layout,
    a_key_does_not_reach_the_bar,
    an_input_method_gets_no_keys,
    nothing_moves_the_window,
    nothing_is_dragged_out_of_the_widget,
    what_has_changed_on_the_way_is_seen,
    a_press_that_comes_too_late_reaches_nobody,
    two_presses_are_no_double_click,
    in_a_window_of_a_program_keys_with_command_are_refused,
    a_key_is_looked_at_when_the_window_gets_it,
    nothing_is_pressed_when_the_person_begins_meanwhile,
    a_control_with_an_unusual_loop_gets_the_release,
    a_control_that_asks_for_the_button_goes_on,
    all_presses_that_come_too_late_reach_nobody,
    a_widget_may_replace_the_methods_too,
    a_menu_of_the_person_stays_open,
    a_popover_that_was_open_before_stays_open,
    a_drag_ends_at_a_menu,
    a_key_is_given_without_those_of_the_person,
    the_release_does_not_end_what_the_person_drags,
    a_key_that_comes_too_late_reaches_nobody,
    a_drag_ends_when_the_person_clicks,
    a_click_of_the_person_before_ours_takes_nothing,
    the_release_is_withheld_where_it_would_go_elsewhere,
    steps_arrive_after_a_handler_that_fetches_nothing,
    what_follows_late_drags_nothing_out,
];

pub const CHILDREN: &[Test] = &[("use_a_remote_view", use_a_remote_view)];

type Act = Box<dyn FnMut(&Recorder, &str)>;

#[derive(Default)]
struct Log {
    lines: RefCell<Vec<String>>,
    /// Is called with each line.
    act: RefCell<Option<Act>>,
    is_not_flipped: Cell<bool>,
    takes_first_click: Cell<bool>,
    moves_window: Cell<bool>,
    passes_keys: Cell<bool>,
    last_key: RefCell<Option<Retained<NSEvent>>>,
}

define_class!(
    /// Writes down what it gets.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Log]
    struct Recorder;

    impl Recorder {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            !self.ivars().is_not_flipped.get()
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn takes_first_click(&self, _: Option<&NSEvent>) -> bool {
            self.ivars().takes_first_click.get()
        }
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn moves_window(&self) -> bool {
            self.ivars().moves_window.get()
        }
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts(&self) -> bool {
            true
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self, event: &NSEvent) {
            self.note("down", event);
        }
        #[unsafe(method(mouseUp:))]
        fn up(&self, event: &NSEvent) {
            self.note("up", event);
        }
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, event: &NSEvent) {
            self.note("dragged", event);
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_down(&self, event: &NSEvent) {
            self.note("right down", event);
        }
        #[unsafe(method(rightMouseUp:))]
        fn right_up(&self, event: &NSEvent) {
            self.note("right up", event);
        }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, event: &NSEvent) {
            self.note("entered", event);
        }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, event: &NSEvent) {
            self.note("exited", event);
        }
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self, event: &NSEvent) {
            self.note(&format!("wheel {}", event.scrollingDeltaY()), event);
        }
        #[unsafe(method(rightMouseDragged:))]
        fn right_dragged(&self, event: &NSEvent) {
            self.note("right dragged", event);
        }
        #[unsafe(method(keyDown:))]
        fn key(&self, event: &NSEvent) {
            self.ivars().last_key.replace(Some(event.retain()));
            self.note_key("key", event);
            if self.ivars().passes_keys.get() {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }
        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            self.note_key("key up", event);
        }
        #[unsafe(method(flagsChanged:))]
        fn flags(&self, event: &NSEvent) {
            self.add(format!("flags {} {}", event.keyCode(), held(event)));
        }
    }
);

fn held(event: &NSEvent) -> String {
    format!("{:x}", event.modifierFlags().0 >> 16)
}

impl Recorder {
    fn new() -> Retained<Recorder> {
        let this = Recorder::alloc(main_thread()).set_ivars(Log::default());
        // SAFETY: the initializer of `NSView`.
        unsafe { msg_send![super(this), initWithFrame: rect(120.0, 80.0)] }
    }

    fn note(&self, what: &str, event: &NSEvent) {
        let place = self.convertPoint_fromView(event.locationInWindow(), None);
        let count = match what {
            "down" | "up" | "right down" | "right up" => format!(" x{}", event.clickCount()),
            _ => String::new(),
        };
        let held = held(event);
        self.add(format!("{what} {},{} {held}{count}", place.x, place.y));
    }

    fn note_key(&self, what: &str, event: &NSEvent) {
        let text = |text: Option<Retained<NSString>>| text.map(|text| text.to_string());
        let own = text(event.characters()).unwrap_or_default();
        let plain = text(event.charactersIgnoringModifiers()).unwrap_or_default();
        let (code, held) = (event.keyCode(), held(event));
        self.add(format!("{what} {own:?} {plain:?} {code} {held}"));
    }

    fn add(&self, line: String) {
        self.ivars().lines.borrow_mut().push(line.clone());
        // It may be called again in the middle of itself.
        let act = self.ivars().act.borrow_mut().take();
        if let Some(mut act) = act {
            act(self, &line);
            self.ivars().act.borrow_mut().get_or_insert(act);
        }
    }

    fn take(&self) -> Vec<String> {
        self.ivars().lines.take()
    }

    /// What was pressed and dragged: what a key does is often of no interest.
    fn on(&self, act: impl FnMut(&Recorder, &str) + 'static) {
        self.ivars().act.replace(Some(Box::new(act)));
    }

    fn track(&self, more: NSTrackingAreaOptions) {
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | more;
        let area = NSTrackingArea::alloc();
        // SAFETY: the owner lives as long as the area, which the view has.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                area,
                rect(60.0, 80.0),
                options,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
    }
}

fn rect(width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::ZERO, NSSize::new(width, height))
}

fn at(x: f64, y: f64) -> Place {
    Place::At { x, y }
}

fn press(x: f64, y: f64, button: PointerButton, with: &str, is_double: bool) -> HostInput {
    let with = match with {
        "" => Modifiers::default(),
        with => with.parse().unwrap(),
    };
    let place = at(x, y);
    HostInput::Press {
        place,
        button,
        with,
        is_double,
    }
}

fn keys(keys: &[&str]) -> HostInput {
    let keys = keys.iter().map(|key| key.parse::<KeyPress>().unwrap());
    HostInput::Keys(keys.collect())
}

/// A window with this view in a host.
fn form(view: &NSView) -> (Ui, NodeId, NodeId) {
    let ui = Ui::new();
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    // An empty field would make a window in which there is no room for the click below.
    ui.length(host, PropertyId::Width, 200.0);
    ui.length(host, PropertyId::Height, 80.0);
    attach(&ui.app, host, view).unwrap();
    let (window, _) = ui.window(&[host]);
    ui.settle();
    ui.wait_for_mouse(window);
    ui.settle();
    (ui, window, host)
}

/// What AppKit has for the methods that are replaced while a button is held.
fn implementations() -> Vec<(Sel, usize)> {
    let (view, window) = (NSView::class(), NSWindow::class());
    let begin = sel!(beginDraggingSessionWithItems:event:source:);
    let image = sel!(dragImage:at:offset:event:pasteboard:source:slideBack:);
    [
        (NSEvent::class().metaclass(), sel!(pressedMouseButtons)),
        (view, sel!(acceptsFirstMouse:)),
        (NSSlider::class(), sel!(acceptsFirstMouse:)),
        (Recorder::class(), sel!(acceptsFirstMouse:)),
        (view, begin),
        (window, begin),
        (view, image),
        (window, image),
        (view, sel!(dragFile:fromRect:slideBack:event:)),
        (
            view,
            sel!(dragPromisedFilesOfTypes:fromRect:source:slideBack:event:),
        ),
        (window, sel!(performWindowDragWithEvent:)),
    ]
    .into_iter()
    .map(|(class, name)| {
        let method = class.instance_method(name);
        (
            name,
            method.map_or(0, |method| method.implementation() as usize),
        )
    })
    .collect()
}

/// Nothing stays pressed, and AppKit has all that it had before, however the input ends.
#[track_caller]
fn give(ui: &Ui, host: NodeId, input: &HostInput) -> Result<(), ActionError> {
    let app: &Application = &ui.app;
    let before = implementations();
    let way = app.input(host, input)?;
    ui.wait_for("the input is given", || way.result().is_some());
    assert_eq!(implementations(), before);
    way.result().unwrap()
}

#[track_caller]
fn refusal(ui: &Ui, host: NodeId, input: &HostInput) -> String {
    match give(ui, host, input) {
        Ok(()) => panic!("{input:?} is given"),
        Err(error) => error.to_string(),
    }
}

fn drag(places: &[(f64, f64)]) -> HostInput {
    HostInput::Drag {
        places: places.iter().map(|(x, y)| at(*x, *y)).collect(),
        button: PointerButton::Primary,
        with: Modifiers::default(),
    }
}

fn click(x: f64, y: f64) -> HostInput {
    press(x, y, PointerButton::Primary, "", false)
}

/// Another implementation of a method of AppKit, for as long as this is there.
struct StandIn {
    class: &'static AnyClass,
    name: Sel,
    own: Imp,
}

impl StandIn {
    /// # Safety
    ///
    /// `new` is a function with the signature of the method.
    unsafe fn new(class: &'static AnyClass, name: Sel, new: *const ()) -> StandIn {
        let method = class.instance_method(name).unwrap();
        // SAFETY: only the type of the pointer changes, and the caller sees to the function.
        let own = unsafe { method.set_implementation(std::mem::transmute::<*const (), Imp>(new)) };
        StandIn { class, name, own }
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let method = self.class.instance_method(self.name).unwrap();
        // SAFETY: what was there before.
        unsafe { method.set_implementation(self.own) };
    }
}

fn a_widget_hears_what_the_pointer_does() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    view.take();
    let before = NSEvent::mouseLocation();
    give(
        &ui,
        host,
        &press(20.0, 30.0, PointerButton::Primary, "", false),
    )
    .unwrap();
    assert_eq!(view.take(), ["down 20,30 0 x1", "up 20,30 0 x1"]);
    give(
        &ui,
        host,
        &press(20.0, 30.0, PointerButton::Primary, "Shift+Alt", true),
    )
    .unwrap();
    let double = [
        "down 20,30 a x1",
        "up 20,30 a x1",
        "down 20,30 a x2",
        "up 20,30 a x2",
    ];
    assert_eq!(view.take(), double);
    give(
        &ui,
        host,
        &press(20.0, 30.0, PointerButton::Secondary, "", false),
    )
    .unwrap();
    assert_eq!(
        view.take(),
        ["right down 20,30 0 x1", "right up 20,30 0 x1"]
    );
    let way = drag(&[(10.0, 10.0), (50.0, 20.0), (300.0, 20.0)]);
    let moved = Rc::new(RefCell::new(Vec::new()));
    let own = Rc::clone(&moved);
    view.on(move |_, line| {
        if line.starts_with("dragged") {
            let event = platform().currentEvent().unwrap();
            own.borrow_mut().push((event.deltaX(), event.deltaY()));
        }
    });
    give(&ui, host, &way).unwrap();
    // Down is above 0, as with a mouse.
    assert_eq!(moved.take(), [(40.0, 10.0), (250.0, 0.0)]);
    let dragged = [
        "down 10,10 0 x1",
        "dragged 50,20 0",
        "dragged 300,20 0",
        "up 300,20 0 x1",
    ];
    assert_eq!(view.take(), dragged);
    let place = at(20.0, 30.0);
    give(&ui, host, &HostInput::Wheel { place, notches: 2 }).unwrap();
    assert_eq!(view.take(), ["wheel -1 20,30 0", "wheel -1 20,30 0"]);
    assert_eq!(NSEvent::mouseLocation(), before);
    assert_eq!(NSEvent::pressedMouseButtons(), 0);
    assert!(!platform().isActive() && !ui.native(window).isKeyWindow());
}

fn a_widget_hears_keys() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    let window = view.window().unwrap();
    window.makeFirstResponder(None);
    view.take();
    let elsewhere = give(&ui, host, &keys(&["a"])).unwrap_err();
    assert!(elsewhere.to_string().contains("focus"), "{elsewhere}");
    window.makeFirstResponder(Some(&view));
    view.take();
    give(&ui, host, &keys(&["Left", "Shift+End"])).unwrap();
    let seen = view.take();
    let starts = seen.iter().map(|line| line.split(' ').next().unwrap());
    let starts: Vec<_> = starts.collect();
    assert_eq!(starts, ["key", "key", "flags", "key", "key", "flags"]);
}

fn a_slider_is_dragged() {
    let slider = NSSlider::initWithFrame(NSSlider::alloc(main_thread()), rect(200.0, 30.0));
    slider.setMaxValue(100.0);
    let (ui, _, host) = form(&slider);
    let middle = ui.observe(host).frame.height / 2.0;
    // The value at each place, and with the answer that of the last one.
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (own, of) = (Rc::clone(&seen), slider.clone());
    let noted = crate::support::repeat(move || own.borrow_mut().push(of.doubleValue()));
    let way = [20.0, 60.0, 90.0, 120.0, 150.0].map(|x| (x, middle));
    give(&ui, host, &drag(&way)).unwrap();
    let value = slider.doubleValue();
    noted.invalidate();
    assert!((60.0..90.0).contains(&value), "{value}");
    let mut seen = seen.take();
    seen.dedup();
    assert!(seen.len() >= way.len() - 1, "{seen:?}");
    assert!(seen.is_sorted(), "{seen:?}");
}

fn a_text_field_is_typed_into_and_one_for_a_password_is_not() {
    let field = NSTextField::textFieldWithString(&NSString::from_str(""), main_thread());
    let (ui, _, host) = form(&field);
    field.window().unwrap().makeFirstResponder(Some(&field));
    give(&ui, host, &HostInput::Text("Ab 1".into())).unwrap();
    assert_eq!(field.stringValue().to_string(), "Ab 1");
    let secret = NSSecureTextField::initWithFrame(
        NSSecureTextField::alloc(main_thread()),
        rect(100.0, 24.0),
    );
    // Two windows would lie on top of each other.
    drop(ui);
    let (ui, _, host) = form(&secret);
    secret.window().unwrap().makeFirstResponder(Some(&secret));
    let refused = give(&ui, host, &HostInput::Text("a".into())).unwrap_err();
    assert!(refused.to_string().contains("password"), "{refused}");
    assert_eq!(secret.stringValue().to_string(), "");
    // The view that AppKit has for one while it is edited, in a widget that uses it alone.
    drop(ui);
    let class = AnyClass::get(c"NSSecureTextView").expect("the class of AppKit");
    // SAFETY: a class made from `NSView`, with its initializer.
    let secret: Retained<NSView> = unsafe {
        let made: *mut AnyObject = msg_send![class, alloc];
        let made: *mut NSView = msg_send![made, initWithFrame: rect(100.0, 24.0)];
        Retained::from_raw(made).unwrap()
    };
    let (ui, _, host) = form(&secret);
    secret.window().unwrap().makeFirstResponder(Some(&secret));
    let refused = refusal(&ui, host, &HostInput::Text("a".into()));
    assert!(refused.contains("password"), "{refused}");
}

fn hover_comes_and_goes_and_is_refused_where_movements_are_wanted() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.track(NSTrackingAreaOptions::empty());
    view.take();
    give(&ui, host, &HostInput::Hover(at(20.0, 30.0))).unwrap();
    assert_eq!(view.take(), ["entered 20,30 0"]);
    give(&ui, host, &HostInput::Hover(at(90.0, 30.0))).unwrap();
    assert_eq!(view.take(), ["exited 90,30 0"]);
    view.track(NSTrackingAreaOptions::MouseMoved);
    let refused = give(&ui, host, &HostInput::Hover(at(20.0, 30.0))).unwrap_err();
    assert!(refused.to_string().contains("mouseMoved"), "{refused}");
    assert!(view.take().is_empty());
}

// ---------------------------------------------------------- the same log -----

/// A user for the tests, whose events take the way of those of a mouse and a keyboard.
struct Hand {
    view: Retained<Recorder>,
    host: Retained<NSView>,
    window: Retained<NSWindow>,
    ui: Ui,
    node: NodeId,
}

const SHIFT: Flags = Flags::Shift;
const OPTION: Flags = Flags::Option;
const COMMAND: Flags = Flags::Command;
const NONE: Flags = Flags::empty();

impl Hand {
    fn post(&self, kind: NSEventType, (x, y): (f64, f64), held: Flags, count: isize) {
        let place = self.host.convertPoint_toView(NSPoint::new(x, y), None);
        let is_up = matches!(kind, NSEventType::LeftMouseUp | NSEventType::RightMouseUp);
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind,
            place,
            held,
            NSProcessInfo::processInfo().systemUptime(),
            self.window.windowNumber(),
            None,
            0,
            count,
            if is_up { 0.0 } else { 1.0 },
        );
        platform().postEvent_atStart(&event.unwrap(), false);
    }

    fn click(&self, place: (f64, f64), held: Flags, count: isize) {
        self.post(NSEventType::LeftMouseDown, place, held, count);
        self.post(NSEventType::LeftMouseUp, place, held, count);
    }

    /// A key with what is held for it, each of which is a key of its own.
    fn strike(&self, code: u16, own: &str, plain: &str, held: &[(Flags, u16)], more: Flags) {
        let send = |kind: NSEventType, held: Flags, own: &str, plain: &str, code: u16| {
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind,
                NSPoint::ZERO,
                held,
                NSProcessInfo::processInfo().systemUptime(),
                self.window.windowNumber(),
                None,
                &NSString::from_str(own),
                &NSString::from_str(plain),
                false,
                code,
            );
            self.window.sendEvent(&event.unwrap());
        };
        let mut all = NONE;
        for (flag, code) in held {
            all |= *flag;
            send(NSEventType::FlagsChanged, all, "", "", *code);
        }
        send(NSEventType::KeyDown, all | more, own, plain, code);
        send(NSEventType::KeyUp, all | more, own, plain, code);
        for (flag, code) in held.iter().rev() {
            all &= !*flag;
            send(NSEventType::FlagsChanged, all, "", "", *code);
        }
    }

    fn real(&self, count: usize, act: impl FnOnce()) -> Vec<String> {
        act();
        let lines = || self.view.ivars().lines.borrow().len();
        self.ui
            .wait_for("the events of the user", || lines() >= count);
        self.ui.pass();
        self.view.take()
    }

    #[track_caller]
    fn same(&self, input: &HostInput, count: usize, act: impl FnOnce()) -> Vec<String> {
        let real = self.real(count, act);
        assert_eq!(real.len(), count, "{real:?}");
        give(&self.ui, self.node, input).unwrap();
        assert_eq!(self.view.take(), real, "{input:?}");
        real
    }
}

/// Where the widget is in its host.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lies {
    Flipped,
    AsAppKit,
    Scrolled,
}

fn a_widget_hears_the_same_as_from_a_user() {
    hears_the_same(|_, _| {});
}

/// Once by events as those of the user come, and once by the actions, with the window where
/// `place_window` has put it.
pub fn hears_the_same(place_window: impl Fn(&Ui, &NSWindow)) {
    use NSEventType as Kind;
    let _layout = Layout::new(&GERMAN);
    for lies in [Lies::Flipped, Lies::AsAppKit, Lies::Scrolled] {
        let view = Recorder::new();
        view.ivars().takes_first_click.set(true);
        view.ivars().is_not_flipped.set(lies == Lies::AsAppKit);
        let (ui, _, node) = if lies == Lies::Scrolled {
            let scroll =
                NSScrollView::initWithFrame(NSScrollView::alloc(main_thread()), rect(200.0, 80.0));
            view.setFrame(rect(200.0, 400.0));
            scroll.setDocumentView(Some(&view));
            let form = form(&scroll);
            view.scrollPoint(NSPoint::new(0.0, 100.0));
            form
        } else {
            form(&view)
        };
        let window = view.window().unwrap();
        let hand = Hand {
            host: unsafe { ui.view(node).superview() }.unwrap(),
            view: view.clone(),
            window: window.clone(),
            ui,
            node,
        };
        place_window(&hand.ui, &window);
        hand.ui.pass();
        view.take();
        let place = (20.0, 30.0);
        let (x, y) = place;
        let seen = hand.same(&click(x, y), 2, || hand.click(place, NONE, 1));
        let y_there = match lies {
            Lies::Flipped => 30,
            Lies::AsAppKit => 50,
            Lies::Scrolled => 130,
        };
        assert_eq!(seen[0], format!("down 20,{y_there} 0 x1"), "{lies:?}");
        if lies != Lies::Flipped {
            // Two presses are half a second apart, and the rest knows of no place.
            let way = [(10.0, 10.0), (50.0, 20.0)];
            hand.same(&drag(&way), 3, || {
                hand.post(Kind::LeftMouseDown, way[0], NONE, 1);
                hand.post(Kind::LeftMouseDragged, way[1], NONE, 1);
                hand.post(Kind::LeftMouseUp, way[1], NONE, 1);
            });
            continue;
        }
        let twice = press(x, y, PointerButton::Primary, "", true);
        hand.same(&twice, 4, || {
            hand.click(place, NONE, 1);
            hand.click(place, NONE, 2);
        });
        for (with, held) in [
            ("Shift", SHIFT),
            ("Alt", OPTION),
            ("Ctrl", COMMAND),
            ("Ctrl+Alt+Shift", SHIFT | OPTION | COMMAND),
        ] {
            let input = press(x, y, PointerButton::Primary, with, false);
            hand.same(&input, 2, || hand.click(place, held, 1));
        }
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            let way = [(10.0, 10.0), (50.0, 20.0), (60.0, 300.0)];
            let input = HostInput::Drag {
                places: way.iter().map(|(x, y)| at(*x, *y)).collect(),
                button,
                with: "Shift".parse().unwrap(),
            };
            let kinds = match button {
                PointerButton::Primary => [
                    Kind::LeftMouseDown,
                    Kind::LeftMouseDragged,
                    Kind::LeftMouseUp,
                ],
                PointerButton::Secondary => [
                    Kind::RightMouseDown,
                    Kind::RightMouseDragged,
                    Kind::RightMouseUp,
                ],
            };
            hand.same(&input, 4, || {
                hand.post(kinds[0], way[0], SHIFT, 1);
                hand.post(kinds[1], way[1], SHIFT, 1);
                hand.post(kinds[1], way[2], SHIFT, 1);
                hand.post(kinds[2], way[2], SHIFT, 1);
            });
        }
        window.makeFirstResponder(Some(&view));
        view.take();
        let shift = [(SHIFT, 56)];
        let option = [(OPTION, 58)];
        let command = [(COMMAND, 55)];
        hand.same(
            &HostInput::Text("aA\u{e4}\u{d6}\u{2202}".into()),
            16,
            || {
                hand.strike(0, "a", "a", &[], NONE);
                hand.strike(0, "A", "A", &shift, NONE);
                hand.strike(39, "\u{e4}", "\u{e4}", &[], NONE);
                hand.strike(41, "\u{d6}", "\u{d6}", &shift, NONE);
                hand.strike(2, "\u{2202}", "d", &option, NONE);
            },
        );
        let end = (Flags::Function, "\u{f72b}");
        let input = keys(&["Right", "Shift+End", "Ctrl+b", "Tab", "Shift+Tab", "Enter"]);
        view.ivars().passes_keys.set(false);
        hand.same(&input, 18, || {
            let arrow = Flags::Function | Flags::NumericPad;
            hand.strike(124, "\u{f703}", "\u{f703}", &[], arrow);
            hand.strike(119, end.1, end.1, &shift, end.0);
            hand.strike(11, "b", "b", &command, NONE);
            hand.strike(48, "\t", "\t", &[], NONE);
            hand.strike(48, "\u{19}", "\u{19}", &shift, NONE);
            hand.strike(36, "\r", "\r", &[], NONE);
        });
        let input = HostInput::Wheel {
            place: at(x, y),
            notches: -1,
        };
        let notch = wheel(1, 1);
        let real = format!("wheel {} 20,{y_there} 0", notch.scrollingDeltaY());
        give(&hand.ui, node, &input).unwrap();
        assert_eq!(view.take(), [real]);
    }
}

// ------------------------------------------------------------- a layout -----

/// What keys of a layout type: the key, alone, with Shift, with Option, and with Command.
type Table = [(u16, &'static str, &'static str, &'static str, &'static str)];

/// Nothing stands for a dead key.
const GERMAN: [(u16, &str, &str, &str, &str); 9] = [
    (0, "a", "A", "\u{e5}", "a"),
    (2, "d", "D", "\u{2202}", "d"),
    (7, "x", "X", "\u{2248}", "x"),
    (8, "c", "C", "\u{e7}", "c"),
    (9, "v", "V", "\u{221a}", "v"),
    (11, "b", "B", "\u{222b}", "b"),
    (24, "", "", "", ""),
    (39, "\u{e4}", "\u{c4}", "\u{e6}", "\u{e4}"),
    (41, "\u{f6}", "\u{d6}", "\u{153}", "\u{f6}"),
];
const DVORAK: [(u16, &str, &str, &str, &str); 7] = [
    (0, "a", "A", "\u{e5}", "a"),
    (7, "q", "Q", "\u{153}", "q"),
    (8, "j", "J", "\u{2206}", "j"),
    (9, "k", "K", "\u{2da}", "k"),
    (11, "x", "X", "\u{2248}", "x"),
    (34, "c", "C", "\u{e7}", "c"),
    (47, "v", "V", "\u{221a}", "v"),
];
const RUSSIAN: [(u16, &str, &str, &str, &str); 3] = [
    (8, "\u{441}", "\u{421}", "", "c"),
    (11, "\u{438}", "\u{418}", "", "b"),
    // Not where it is in the USA.
    (34, "\u{448}", "\u{428}", "", "v"),
];

/// A key that copies only with Command, or with Shift.
const MIXED: [(u16, &str, &str, &str, &str); 2] =
    [(34, "i", "I", "", "c"), (35, "p", "C", "", "p")];

thread_local! {
    static LAYOUT: Cell<&'static Table> = const { Cell::new(&GERMAN) };
}

/// Another layout of the keyboard. That of the person stays on.
struct Layout(StandIn);

impl Layout {
    fn new(table: &'static Table) -> Layout {
        extern "C-unwind" fn typed(event: &NSEvent, _: Sel, held: Flags) -> *mut NSString {
            let code = event.keyCode();
            let key = LAYOUT.get().iter().find(|key| key.0 == code);
            let typed = key.map_or("", |(_, plain, shift, option, command)| {
                match (
                    held.contains(Flags::Command),
                    held.contains(Flags::Option),
                    held.contains(Flags::Shift),
                ) {
                    (true, ..) => command,
                    (_, true, false) => option,
                    (_, true, true) => "",
                    (_, _, true) => shift,
                    _ => plain,
                }
            });
            Retained::autorelease_return(NSString::from_str(typed))
        }
        LAYOUT.set(table);
        let name = sel!(charactersByApplyingModifiers:);
        // SAFETY: the function has the signature of the method.
        Layout(unsafe { StandIn::new(NSEvent::class(), name, typed as *const ()) })
    }

    fn change(&self, table: &'static Table) {
        let _ = &self.0;
        LAYOUT.set(table);
    }
}

// ------------------------------------------------------ who gets nothing -----

/// AppKit is asked what is there: a neighbour on top, one that is not seen or takes nothing.
fn only_what_a_user_reaches_gets_the_pointer() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    view.take();
    let content = ui.native(window).contentView().unwrap();
    let over = Recorder::new();
    let area = view.convertRect_toView(rect(50.0, 80.0), Some(&content));
    over.setFrame(area);
    content.addSubview(&over);
    let turn = HostInput::Wheel {
        place: at(20.0, 30.0),
        notches: 1,
    };
    let all = [
        HostInput::Hover(at(20.0, 30.0)),
        click(20.0, 30.0),
        drag(&[(20.0, 30.0), (90.0, 30.0)]),
        turn,
    ];
    for input in &all {
        let why = refusal(&ui, host, input);
        assert!(why.contains("something else is on top"), "{why}");
    }
    // Beside it, and over it with the button held.
    give(&ui, host, &drag(&[(90.0, 30.0), (20.0, 30.0)])).unwrap();
    assert_eq!(view.take().len(), 3);
    assert_eq!(over.take(), [""; 0]);
    over.removeFromSuperview();

    let outside = refusal(&ui, host, &click(20.0, 90.0));
    assert!(
        outside.contains("200") && outside.contains("80"),
        "{outside}"
    );
    view.setHidden(true);
    for input in &all {
        let why = give(&ui, host, input).unwrap_err();
        assert_eq!(why, ActionError::Hidden);
    }
    view.setHidden(false);
    ui.set(host, PropertyId::Enabled, false);
    ui.settle();
    for input in &all {
        assert_eq!(give(&ui, host, input), Err(ActionError::Disabled));
    }
    ui.set(host, PropertyId::Enabled, true);
    ui.settle();
    view.take();
    // A view that lets the pointer through.
    let through = PassesThrough::alloc(main_thread()).set_ivars(());
    // SAFETY: the initializer of `NSView`.
    let through: Retained<PassesThrough> =
        unsafe { msg_send![super(through), initWithFrame: rect(50.0, 50.0)] };
    detach(&ui.app, host).unwrap();
    attach(&ui.app, host, &through).unwrap();
    ui.settle();
    let why = refusal(&ui, host, &click(20.0, 30.0));
    assert!(why.contains("takes no input"), "{why}");
    assert_eq!(view.take(), [""; 0]);
}

define_class!(
    // SAFETY: `NSView` has no requirements for the method, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct PassesThrough;

    impl PassesThrough {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

fn a_place_out_of_view_is_scrolled_to() {
    let ui = Ui::new();
    let scroll = ui.app.create(WidgetKind::ScrollView).unwrap();
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    ui.length(scroll, PropertyId::Height, 100.0);
    ui.length(host, PropertyId::Width, 200.0);
    ui.length(host, PropertyId::Height, 400.0);
    ui.app.append(scroll, host).unwrap();
    let view = Recorder::new();
    attach(&ui.app, host, &view).unwrap();
    let (window, _) = ui.window(&[scroll]);
    ui.settle();
    ui.wait_for_mouse(window);
    view.take();
    give(&ui, host, &click(20.0, 350.0)).unwrap();
    assert_eq!(view.take(), ["down 20,350 0 x1", "up 20,350 0 x1"]);
}

/// What another process draws is in a view of the class `NSRemoteView`, which hands on what it
/// gets. AppKit has none without such a process, so here a class of the test has that name, in a
/// process that has not loaded the real one.
fn a_view_of_another_process_gets_nothing() {
    in_its_own_process("use_a_remote_view", true);
}

fn use_a_remote_view() {
    extern "C-unwind" fn yes(_: &AnyObject, _: Sel) -> Bool {
        Bool::YES
    }
    let name = c"NSRemoteView";
    let mut class = ClassBuilder::new(name, NSView::class()).expect("a name that is free");
    let accepts = sel!(acceptsFirstResponder);
    // SAFETY: the function has the signature of the method.
    unsafe { class.add_method(accepts, yes as extern "C-unwind" fn(_, _) -> _) };
    let class = class.register();
    // SAFETY: a class made from `NSView`, with its initializer.
    let remote: Retained<NSView> = unsafe {
        let made: *mut AnyObject = msg_send![class, alloc];
        let made: *mut NSView = msg_send![made, initWithFrame: rect(200.0, 80.0)];
        Retained::from_raw(made).unwrap()
    };
    let (ui, _, host) = form(&remote);
    let window = remote.window().unwrap();
    window.makeFirstResponder(Some(&remote));
    for input in [
        click(20.0, 30.0),
        HostInput::Hover(at(20.0, 30.0)),
        keys(&["a"]),
    ] {
        let why = refusal(&ui, host, &input);
        assert!(why.contains("another process"), "{why}");
    }
}

/// A sheet, a modal window and a panel of macOS, which another process draws.
fn what_is_in_front_of_the_window_covers_it() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    native.makeFirstResponder(Some(&view));
    view.take();
    let all = [click(20.0, 30.0), keys(&["a"]), keys(&["Escape"])];
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    handled(ui.app.open(dialog, window));
    ui.settle();
    for input in &all {
        assert_eq!(give(&ui, host, input), Err(ActionError::Covered(dialog)));
    }
    ui.app.destroy(dialog).unwrap();
    ui.settle();
    ui.wait_for("the sheet goes", || native.attachedSheet().is_none());

    let sheet = plain_window();
    native.beginSheet_completionHandler(&sheet, None);
    ui.pass();
    for input in &all {
        let why = refusal(&ui, host, input);
        assert!(why.contains("a sheet is in front"), "{why}");
    }
    native.endSheet(&sheet);
    ui.wait_for("the sheet goes", || native.attachedSheet().is_none());

    // SAFETY: the method takes nothing. With a locked screen it has given nil.
    let panel: Option<Retained<NSOpenPanel>> =
        unsafe { msg_send![NSOpenPanel::class(), openPanel] };
    if let Some(panel) = panel {
        native.beginSheet_completionHandler(&panel, None);
        ui.pass();
        for input in &all {
            let why = refusal(&ui, host, input);
            assert!(why.contains("a sheet is in front"), "{why}");
        }
        native.endSheet(&panel);
        ui.wait_for("the panel goes", || native.attachedSheet().is_none());
    } else {
        println!("macOS gives no panel");
    }

    let modal = plain_window();
    let _modal = InFront::modal(&modal);
    for input in &all {
        let why = refusal(&ui, host, input);
        assert!(why.contains("a modal window"), "{why}");
    }
    assert_eq!(view.take(), [""; 0]);
}

fn plain_window() -> Retained<NSWindow> {
    // SAFETY: the initializer of `NSWindow`, and it goes with the last that holds it.
    unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main_thread()),
            rect(150.0, 60.0),
            NSWindowStyleMask::Borderless,
            nativane_appkit::objc2_app_kit::NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    }
}

thread_local! {
    static THE_WINDOW: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
}

/// Has `NSApplication` say that a window is modal, or that it has the keyboard while the
/// application is in front. No test brings one there.
struct InFront(#[allow(dead_code)] Vec<StandIn>);

impl InFront {
    fn of(window: &NSWindow, names: &[(Sel, *const ())]) -> InFront {
        THE_WINDOW.set(Some(window.retain()));
        let class = NSApplication::class();
        let all = names.iter().map(|(name, new)| {
            // SAFETY: both functions below have the signatures of their methods.
            unsafe { StandIn::new(class, *name, *new) }
        });
        InFront(all.collect())
    }

    fn modal(window: &NSWindow) -> InFront {
        InFront::of(window, &[(sel!(modalWindow), the_window as *const ())])
    }

    fn with_the_keyboard(window: &NSWindow) -> InFront {
        let window_of = (sel!(keyWindow), the_window as *const ());
        InFront::of(
            window,
            &[window_of, (sel!(isActive), is_active as *const ())],
        )
    }
}

impl Drop for InFront {
    fn drop(&mut self) {
        THE_WINDOW.take();
    }
}

extern "C-unwind" fn the_window(_: &AnyObject, _: Sel) -> *mut NSWindow {
    let window = THE_WINDOW.with_borrow(Clone::clone);
    window.map_or(std::ptr::null_mut(), Retained::autorelease_return)
}

extern "C-unwind" fn is_active(_: &AnyObject, _: Sel) -> Bool {
    Bool::YES
}

/// Such as the list of a text field that completes, or a popover if its name changes one day.
fn a_window_that_nobody_knows_covers_it() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    native.makeFirstResponder(Some(&view));
    view.take();
    let stranger = plain_window();
    // Over the lower part of the host, and not at the place.
    let area = native.convertRectToScreen(view.convertRect_toView(view.bounds(), None));
    stranger.setFrame_display(
        NSRect::new(area.origin, NSSize::new(area.size.width, 20.0)),
        false,
    );
    // SAFETY: both windows live until the end of the test.
    unsafe {
        native.addChildWindow_ordered(
            &stranger,
            nativane_appkit::objc2_app_kit::NSWindowOrderingMode::Above,
        );
    }
    ui.pass();
    for input in [click(20.0, 30.0), keys(&["a"]), keys(&["Escape"])] {
        let why = refusal(&ui, host, &input);
        assert!(why.contains("unknown"), "{why}");
    }
    assert_eq!(view.take(), [""; 0]);
    // What only shows something, as a tip does.
    stranger.setIgnoresMouseEvents(true);
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    give(&ui, host, &keys(&["Left"])).unwrap();
    assert_eq!(view.take().len(), 4);
    native.removeChildWindow(&stranger);
    // One that floats above and takes no keys covers only its own place.
    stranger.setIgnoresMouseEvents(false);
    stranger.setLevel(native.level() + 1);
    stranger.orderBack(None);
    let why = refusal(&ui, host, &click(20.0, 70.0));
    assert!(why.contains("another window is on top"), "{why}");
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    give(&ui, host, &keys(&["Left"])).unwrap();
    stranger.close();
}

/// One of a widget, with a text field in it.
fn popover(over: &NSView) -> (Retained<NSPopover>, Retained<NSTextField>) {
    let popover = NSPopover::new(main_thread());
    let inside = NSViewController::new(main_thread());
    let field = NSTextField::textFieldWithString(&NSString::from_str(""), main_thread());
    let around = NSView::initWithFrame(NSView::alloc(main_thread()), rect(120.0, 40.0));
    field.setFrame(rect(100.0, 24.0));
    around.addSubview(&field);
    inside.setView(&around);
    popover.setContentViewController(Some(&inside));
    popover.setBehavior(NSPopoverBehavior::Transient);
    popover.setAnimates(false);
    popover.showRelativeToRect_ofView_preferredEdge(over.bounds(), over, NSRectEdge::MaxY);
    (popover, field)
}

fn a_popover_gets_nothing_but_escape() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    ui.native(window).makeFirstResponder(Some(&view));
    let opened = Rc::new(RefCell::new(None));
    let own = Rc::clone(&opened);
    view.on(move |view, line| {
        if line.starts_with("down") {
            own.replace(Some(popover(view)));
        }
    });
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    view.on(|_, _| {});
    let (popover, field) = opened.take().unwrap();
    ui.pass();
    field.window().unwrap().makeFirstResponder(Some(&field));
    view.take();
    for input in [
        click(20.0, 30.0),
        HostInput::Hover(at(20.0, 30.0)),
        keys(&["a"]),
        keys(&["Enter"]),
        keys(&["Shift+Escape"]),
    ] {
        let why = refusal(&ui, host, &input);
        assert!(why.contains("a popover is open"), "{why}");
    }
    assert!(popover.isShown());
    assert_eq!(field.stringValue().to_string(), "");
    // The keys after it are the widget's again.
    give(&ui, host, &keys(&["Escape", "Left"])).unwrap();
    assert!(!popover.isShown());
    let seen = view.take();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen[0].starts_with("key \"\\u{f702}\""), "{seen:?}");
}

/// The context menu of the widget, which AppKit opens with a loop of its own.
fn a_menu_gets_nothing_but_escape() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    ui.native(window).makeFirstResponder(Some(&view));
    let menu = NSMenu::new(main_thread());
    let chosen = Target::new();
    let item = item("Paste", "", &chosen);
    menu.addItem(&item);
    view.take();
    let (own, has_closed) = (menu.clone(), Rc::new(Cell::new(false)));
    let closed = Rc::clone(&has_closed);
    view.on(move |view, line| {
        if line.starts_with("right down") {
            own.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::ZERO, Some(view));
            closed.set(true);
        }
    });
    let open = press(20.0, 30.0, PointerButton::Secondary, "", false);
    let opened = ui.app.input(host, &open).unwrap();
    let all = [click(20.0, 30.0), keys(&["Enter"]), keys(&["Escape"])];
    let all = all.map(|input| ui.app.input(host, &input).unwrap());
    ui.wait_for("the menu closes", || {
        all[2].result().is_some() && has_closed.get()
    });
    assert_eq!(opened.result(), Some(Ok(())));
    for refused in &all[..2] {
        let why = refused.result().unwrap().unwrap_err().to_string();
        assert!(why.contains("a menu is open"), "{why}");
    }
    assert_eq!(all[2].result(), Some(Ok(())));
    assert_eq!(chosen.ivars().get(), 0);
    ui.pass();
    give(&ui, host, &click(20.0, 30.0)).unwrap();
}

define_class!(
    /// Counts how often an item of a menu is chosen.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<u32>]
    struct Target;

    impl Target {
        #[unsafe(method(choose:))]
        fn choose(&self, _: Option<&AnyObject>) {
            self.ivars().set(self.ivars().get() + 1);
        }
    }
);

impl Target {
    fn new() -> Retained<Target> {
        let this = Target::alloc(main_thread()).set_ivars(Cell::new(0));
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}

fn item(title: &str, key: &str, target: &Retained<Target>) -> Retained<NSMenuItem> {
    // SAFETY: the target has the method, and outlives the menu in the tests.
    unsafe {
        let item = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(main_thread()),
            &NSString::from_str(title),
            Some(sel!(choose:)),
            &NSString::from_str(key),
        );
        item.setTarget(Some(target));
        item
    }
}

/// A press brings a window of the application in front to the keyboard.
fn the_keyboard_of_another_window_is_not_taken() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    view.take();
    let other = plain_window();
    let front = InFront::with_the_keyboard(&other);
    let why = refusal(&ui, host, &click(20.0, 30.0));
    assert!(why.contains("another window of the application"), "{why}");
    assert_eq!(view.take(), [""; 0]);
    drop(front);
    let _front = InFront::with_the_keyboard(&ui.native(window));
    give(&ui, host, &click(20.0, 30.0)).unwrap();
}

type Watching = dyn Fn(NonNull<NSEvent>) -> *mut NSEvent;

thread_local! {
    /// What the input does with an event that `NSApplication` is about to hand on.
    static WATCHING: RefCell<Option<RcBlock<Watching>>> = const { RefCell::new(None) };
}

/// Notes who watches the keys of the person. AppKit gives those in the queue to nobody while
/// the application is not in front.
fn note_who_watches() -> StandIn {
    type Handler = DynBlock<Watching>;
    type Add = extern "C-unwind" fn(&AnyClass, Sel, NSEventMask, &Handler) -> *mut AnyObject;
    static OWN: OnceLock<Imp> = OnceLock::new();
    extern "C-unwind" fn add(
        class: &AnyClass,
        name: Sel,
        events: NSEventMask,
        handler: &Handler,
    ) -> *mut AnyObject {
        if events.contains(NSEventMask::KeyUp | NSEventMask::MouseEntered) {
            WATCHING.set(Some(handler.copy()));
        }
        // SAFETY: what had the place of this function, with its signature.
        let own = unsafe { std::mem::transmute::<Imp, Add>(*OWN.get().unwrap()) };
        own(class, name, events, handler)
    }
    let name = sel!(addLocalMonitorForEventsMatchingMask:handler:);
    // SAFETY: the function has the signature of the method.
    let noted = unsafe { StandIn::new(NSEvent::class().metaclass(), name, add as *const ()) };
    OWN.get_or_init(|| noted.own);
    noted
}

/// What the person holds, as AppKit tells it.
static BUTTONS: AtomicUsize = AtomicUsize::new(0);
static HELD: AtomicUsize = AtomicUsize::new(0);

struct Person(#[allow(dead_code)] [StandIn; 2]);

impl Person {
    fn new() -> Person {
        extern "C-unwind" fn buttons(_: *const AnyClass, _: Sel) -> usize {
            BUTTONS.load(Ordering::Relaxed)
        }
        extern "C-unwind" fn held(_: *const AnyClass, _: Sel) -> Flags {
            Flags(HELD.load(Ordering::Relaxed))
        }
        let class = NSEvent::class().metaclass();
        // SAFETY: the functions have the signatures of the methods.
        Person(unsafe {
            [
                StandIn::new(class, sel!(pressedMouseButtons), buttons as *const ()),
                StandIn::new(class, sel!(modifierFlags), held as *const ()),
            ]
        })
    }

    fn holds(&self, buttons: usize, held: Flags) {
        BUTTONS.store(buttons, Ordering::Relaxed);
        HELD.store(held.0, Ordering::Relaxed);
    }
}

fn nothing_is_given_while_the_person_holds_a_button_or_a_key() {
    let noted = note_who_watches();
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    ui.native(window).makeFirstResponder(Some(&view));
    view.take();
    let person = Person::new();
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 10.0)]);
    let all = [click(20.0, 30.0), way.clone(), keys(&["Left"])];
    for (buttons, held, what) in [
        (1, NONE, "holds a button"),
        (2, NONE, "holds a button"),
        (0, SHIFT, "holds a key"),
        (0, COMMAND, "holds a key"),
    ] {
        person.holds(buttons, held);
        for input in &all {
            let why = refusal(&ui, host, input);
            assert!(why.contains(what), "{why}");
        }
    }
    person.holds(0, NONE);
    // A letter, which only its event tells of.
    let none = NONE;
    let [down, up] = crate::support::key_events(0, none, crate::support::Key("j", 38), false);
    drop(noted);
    let watching = WATCHING.take().expect("who watches the keys");
    let passes = |event: &NSEvent| !watching.call((NonNull::from(event),)).is_null();
    assert!(passes(&down));
    for input in &all {
        let why = refusal(&ui, host, input);
        assert!(why.contains("holds a key"), "{why}");
    }
    assert!(passes(&up));
    // One from here that the widget gives to `NSApplication`, as a page does later with what it
    // has not taken. It is not the person's, and no other window gets it.
    give(&ui, host, &keys(&["Left"])).unwrap();
    let own = view.ivars().last_key.take().unwrap();
    assert!(!passes(&own));
    give(&ui, host, &keys(&["Left"])).unwrap();
    view.take();
    assert_eq!(view.take(), [""; 0]);

    // In the middle, where the button that is held here does not count.
    view.on(|_, line| {
        if line.starts_with("down") {
            BUTTONS.store(1, Ordering::Relaxed);
        }
    });
    let why = refusal(&ui, host, &way);
    assert!(why.starts_with("after 1 of 3 places: "), "{why}");
    assert!(why.contains("holds a button"), "{why}");
    assert_eq!(view.take(), ["down 10,10 0 x1", "up 10,10 0 x1"]);
    person.holds(0, NONE);
    give(&ui, host, &click(20.0, 30.0)).unwrap();
}

// ------------------------------------------------------- however it ends -----

type Change = fn(&Application, NodeId, NodeId);

/// The answer says where a drag has ended, and the widget gets the release if it can.
fn nothing_stays_pressed_when_a_drag_cannot_go_on() {
    let gone: Change = |app, host, _| app.destroy(host).unwrap();
    let hidden: Change = |app, host, _| app.set(host, PropertyId::Visible, false).unwrap();
    let disabled: Change = |app, host, _| app.set(host, PropertyId::Enabled, false).unwrap();
    let out: Change = |app, host, _| drop(detach(app, host).unwrap());
    let closed: Change = |app, _, window| app.destroy(window).unwrap();
    let covered: Change = |app, _, window| {
        let dialog = app.create(WidgetKind::Dialog).unwrap();
        app.open(dialog, window).unwrap();
    };
    for (act, expected) in [
        (gone, "the widget is no longer in the NativeHost"),
        (out, "the widget is no longer in the NativeHost"),
        (closed, "the widget is no longer in the NativeHost"),
        (hidden, "the node is not shown"),
        (disabled, "the node is disabled"),
        (covered, "a Dialog or Message is in front"),
    ] {
        let view = Recorder::new();
        let (ui, window, host) = form(&view);
        view.take();
        // Without a window the application ends.
        ui.window(&[]);
        ui.settle();
        let poster = ui.app.poster();
        view.on(move |_, line| {
            if line.starts_with("down") {
                poster.post(move |app| act(app, host, window)).unwrap();
            }
        });
        let way = drag(&[(10.0, 10.0), (50.0, 10.0), (10.0, 75.0)]);
        let why = refusal(&ui, host, &way);
        let expected = format!("after 1 of 3 places: {expected}");
        assert!(why.starts_with(&expected), "{expected}: {why}");
        ui.settle();
        let seen = view.take();
        assert!(
            !seen.iter().any(|line| line.contains("dragged")),
            "{seen:?}"
        );
        assert_eq!(NSEvent::pressedMouseButtons(), 0);
    }
}

/// Many controls have a loop of their own from the press to the release, as AppKit's do.
fn a_control_that_follows_the_pointer_gets_the_release() {
    for ends in ["", "gone", "disabled"] {
        let view = Recorder::new();
        let (ui, _, host) = form(&view);
        view.take();
        let poster = ui.app.poster();
        view.on(move |view, line| {
            if !line.starts_with("down") {
                return;
            }
            let act = move |app: &Application| match ends {
                "gone" => app.destroy(host).unwrap(),
                "disabled" => app.set(host, PropertyId::Enabled, false).unwrap(),
                _ => {}
            };
            poster.post(act).unwrap();
            let kinds = NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp;
            loop {
                // SAFETY: a constant of AppKit.
                let mode = unsafe { nativane_appkit::objc2_app_kit::NSEventTrackingRunLoopMode };
                let soon = NSDate::dateWithTimeIntervalSinceNow(10.0);
                let event = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
                    kinds,
                    Some(&soon),
                    mode,
                    true,
                );
                let Some(event) = event else {
                    return view.add("nothing in ten seconds".into());
                };
                if event.r#type() == NSEventType::LeftMouseUp {
                    return view.note("up", &event);
                }
                view.note("dragged", &event);
            }
        });
        let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
        let result = give(&ui, host, &way);
        let seen = view.take();
        if ends.is_empty() {
            result.unwrap();
            let all = [
                "down 10,10 0 x1",
                "dragged 50,10 0",
                "dragged 60,20 0",
                "up 60,20 0 x1",
            ];
            assert_eq!(seen, all);
        } else {
            let why = result.unwrap_err().to_string();
            assert!(why.starts_with("after 1 of 3 places: "), "{ends}: {why}");
            assert_eq!(seen.len(), 2, "{ends}: {seen:?}");
            assert!(seen[1].starts_with("up "), "{ends}: {seen:?}");
        }
    }
}

/// As `runModalForWindow:` is, in which the input goes on, and the rest finds the modal window
/// in front.
fn a_handler_with_a_loop_of_its_own_holds_nothing_up() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.take();
    let is_answered = Rc::new(Cell::new(false));
    let own = Rc::clone(&is_answered);
    view.on(move |_, line| {
        if line.starts_with("down") {
            let modal = plain_window();
            let _modal = InFront::modal(&modal);
            while !own.get() {
                let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
                // SAFETY: a constant of AppKit.
                let mode = unsafe { nativane_appkit::objc2_app_kit::NSModalPanelRunLoopMode };
                NSRunLoop::mainRunLoop().runMode_beforeDate(mode, &soon);
            }
        }
    });
    let before = implementations();
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
    let way = ui.app.input(host, &way).unwrap();
    ui.wait_for("the answer, in the loop of the handler", || {
        if way.result().is_some() && !is_answered.replace(true) {
            assert_eq!(implementations(), before);
        }
        is_answered.get()
    });
    let why = way.result().unwrap().unwrap_err().to_string();
    let expected = "after 1 of 3 places: a modal window of the application";
    assert!(why.starts_with(expected), "{why}");
    // The loop of the handler has left it in the queue.
    ui.wait_for("the release", || view.ivars().lines.borrow().len() > 1);
    assert_eq!(view.take(), ["down 10,10 0 x1", "up 10,10 0 x1"]);
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    let seen = view.take();
    assert_eq!(seen.len(), 2, "{seen:?}");
}

fn a_panic_on_the_way_leaves_nothing_held() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.take();
    let poster = ui.app.poster();
    view.on(move |_, line| {
        if line.starts_with("down") {
            poster.post(|_| panic!("in the middle")).unwrap();
        }
    });
    let before = implementations();
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
    let way = ui.app.input(host, &way).unwrap();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let ended = catch_unwind(AssertUnwindSafe(|| {
        ui.wait_for("the panic", || false);
    }));
    std::panic::set_hook(hook);
    let panic = ended.unwrap_err();
    assert_eq!(panic.downcast_ref(), Some(&"in the middle"));
    assert_eq!(implementations(), before);
    assert_eq!(NSEvent::pressedMouseButtons(), 0);
    // The loop goes on, and so does the input.
    view.on(|_, _| {});
    ui.wait_for("the rest", || way.result().is_some());
    ui.pass();
    assert!(view.take().last().unwrap().starts_with("up"));
    give(&ui, host, &click(20.0, 30.0)).unwrap();
}

fn an_application_that_ends_in_a_press_leaves_nothing_behind() {
    let before = implementations();
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.take();
    let is_down = Rc::new(Cell::new(false));
    let own = Rc::clone(&is_down);
    view.on(move |_, line| own.set(own.get() || line.starts_with("down")));
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
    let way = ui.app.input(host, &way).unwrap();
    ui.wait_for("the press", || is_down.get());
    assert_ne!(implementations(), before);
    drop(ui);
    assert_eq!(implementations(), before);
    assert_eq!(NSEvent::pressedMouseButtons(), 0);
    drop(way);
    // The next application has the pointer.
    let (ui, _, host) = form(&Recorder::new());
    give(&ui, host, &click(20.0, 30.0)).unwrap();
}

/// There is one pointer for all of them.
fn two_applications_take_turns() {
    let before = implementations();
    let all: Vec<_> = (0..2)
        .map(|_| {
            let view = Recorder::new();
            let (ui, _, host) = form(&view);
            view.take();
            (ui, host, view)
        })
        .collect();
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
    let given: Vec<_> = (all.iter())
        .map(|(ui, host, _)| ui.app.input(*host, &way).unwrap())
        .collect();
    for ((ui, ..), way) in all.iter().zip(&given) {
        ui.wait_for("both", || way.result().is_some());
        assert_eq!(way.result(), Some(Ok(())));
    }
    assert_eq!(implementations(), before);
    for (_, _, view) in &all {
        assert_eq!(view.take().len(), 4);
    }
}

/// AppKit asks for one view whether it takes the click that brings its window to the front.
/// That answer is for this question, and no other view hears of it.
fn only_the_view_itself_takes_the_first_click() {
    let (view, other) = (Recorder::new(), Recorder::new());
    let (ui, _, host) = form(&view);
    view.take();
    let answers = Rc::new(RefCell::new(Vec::new()));
    let own = Rc::clone(&answers);
    view.on(move |view, line| {
        if line.starts_with("down") {
            let mut answers = own.borrow_mut();
            answers.push(view.acceptsFirstMouse(None));
            answers.push(other.acceptsFirstMouse(None));
        }
    });
    for _ in 0..2 {
        give(&ui, host, &click(20.0, 30.0)).unwrap();
        assert!(!view.acceptsFirstMouse(None));
    }
    assert_eq!(answers.take(), [false; 4]);
    assert_eq!(view.take().len(), 4);
}

// ------------------------------------------------------------------ keys -----

fn keys_stop_when_the_focus_goes_elsewhere() {
    let _layout = Layout::new(&GERMAN);
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    let beside = Recorder::new();
    beside.setFrame(rect(20.0, 20.0));
    native.contentView().unwrap().addSubview(&beside);
    let to = beside.clone();
    view.on(move |view, line| {
        if line.starts_with("key \"b\"") {
            view.window().unwrap().makeFirstResponder(Some(&to));
        }
    });
    native.makeFirstResponder(Some(&view));
    view.take();
    let why = refusal(&ui, host, &keys(&["a", "b", "a", "a"]));
    assert!(why.starts_with("after 2 of 4 keys: "), "{why}");
    assert!(why.contains("focus"), "{why}");
    // The release of the last one is nobody's.
    let seen = view.take();
    assert_eq!(seen.len(), 3, "{seen:?}");
    assert_eq!(beside.take(), [""; 0]);

    // With Tab to the next control of the window.
    drop(ui);
    let inside = NSTextField::textFieldWithString(&NSString::from_str(""), main_thread());
    let (ui, window, host) = form(&inside);
    let column = ui.app.parent(host).unwrap().unwrap();
    let after = ui.node(WidgetKind::TextInput, &[]);
    ui.app.append(column, after).unwrap();
    ui.settle();
    ui.native(window).makeFirstResponder(Some(&inside));
    let why = refusal(&ui, host, &keys(&["a", "Tab", "b"]));
    assert!(why.starts_with("after 2 of 3 keys: "), "{why}");
    assert_eq!(inside.stringValue().to_string(), "a");
    assert_eq!(ui.value(after, PropertyId::Value), "".into());

    // Into a field for a password in the same widget.
    drop(ui);
    let view = Recorder::new();
    let secret = NSSecureTextField::initWithFrame(
        NSSecureTextField::alloc(main_thread()),
        rect(100.0, 24.0),
    );
    view.addSubview(&secret);
    let (ui, window, host) = form(&view);
    let to = secret.clone();
    view.on(move |view, line| {
        if line.starts_with("key ") {
            view.window().unwrap().makeFirstResponder(Some(&to));
        }
    });
    ui.native(window).makeFirstResponder(Some(&view));
    let why = refusal(&ui, host, &HostInput::Text("ab".into()));
    assert!(why.starts_with("after 1 of 2 keys: "), "{why}");
    assert!(why.contains("password"), "{why}");
    assert_eq!(secret.stringValue().to_string(), "");
}

/// A key copies if it types a C alone, with Shift or with Command, and where the C is on a
/// keyboard of the USA. A text is given whole or not at all.
fn the_keys_of_the_clipboard_are_refused_in_every_layout() {
    let layout = Layout::new(&GERMAN);
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    ui.native(window).makeFirstResponder(Some(&view));
    view.take();
    let refused = |keys_: &[&str]| {
        for key in keys_ {
            let why = refusal(&ui, host, &keys(&["Left", key]));
            assert!(why.contains("clipboard"), "{key}: {why}");
        }
    };
    refused(&["Ctrl+c", "Ctrl+x", "Ctrl+v", "Ctrl+Shift+v", "Ctrl+Alt+c"]);
    for text in ["a\u{1f600}", "a\u{b4}", "a\u{e9}"] {
        let why = refusal(&ui, host, &HostInput::Text(text.into()));
        assert!(why.contains("no key of the keyboard types"), "{why}");
    }
    layout.change(&DVORAK);
    refused(&["Ctrl+c", "Ctrl+x", "Ctrl+v", "Ctrl+j", "Ctrl+q"]);
    layout.change(&MIXED);
    refused(&["Ctrl+i", "Ctrl+p"]);
    layout.change(&RUSSIAN);
    refused(&["Ctrl+\u{441}", "Ctrl+\u{448}"]);
    assert_eq!(view.take(), [""; 0]);
    layout.change(&DVORAK);
    give(&ui, host, &keys(&["Ctrl+a"])).unwrap();
    assert_eq!(view.take().len(), 4);
}

/// Neither that of the program nor the Menus of the Window.
fn a_key_does_not_reach_the_bar() {
    let _layout = Layout::new(&GERMAN);
    let view = Recorder::new();
    view.ivars().passes_keys.set(true);
    let (ui, window, host) = form(&view);
    let menu = ui.text(WidgetKind::Menu, "Edit");
    let bold = ui.text(WidgetKind::MenuItem, "Bold");
    ui.set(bold, PropertyId::Shortcut, "Ctrl+D");
    ui.app.append(menu, bold).unwrap();
    ui.app.append(window, menu).unwrap();
    ui.listen(bold, EventKind::Click);
    ui.settle();
    let chosen = Target::new();
    let (bar, inside) = (NSMenu::new(main_thread()), NSMenu::new(main_thread()));
    for key in ["b", "d", "\u{1b}"] {
        inside.addItem(&item("An item", key, &chosen));
    }
    // F5 alone.
    let alone = item("An item", "\u{f708}", &chosen);
    alone.setKeyEquivalentModifierMask(NONE);
    inside.addItem(&alone);
    let top = item("Top", "", &chosen);
    top.setSubmenu(Some(&inside));
    bar.addItem(&top);
    let before = platform().mainMenu();
    platform().setMainMenu(Some(&bar));
    ui.native(window).makeFirstResponder(Some(&view));
    // Those of a user do.
    ui.press(window, COMMAND, crate::support::Key("b", 11));
    ui.press(window, COMMAND, crate::support::Key("d", 2));
    ui.press(window, NONE, crate::support::Key("\u{f708}", 96));
    ui.settle();
    assert_eq!(chosen.ivars().take(), 2);
    assert_eq!(ui.take_events().len(), 1);
    view.take();
    // The widget asks the window itself, too.
    view.on(|view, line| {
        if line.starts_with("key \"") {
            let event = view.ivars().last_key.borrow().clone();
            view.window().unwrap().performKeyEquivalent(&event.unwrap());
        }
    });
    give(&ui, host, &keys(&["Ctrl+b", "Ctrl+d", "Escape", "F5"])).unwrap();
    platform().setMainMenu(before.as_deref());
    ui.settle();
    assert_eq!(chosen.ivars().get(), 0);
    assert!(!ui.has_event(EventKind::Click));
    let seen = view.take();
    let count = seen.iter().filter(|line| line.starts_with("key \""));
    assert_eq!(count.count(), 4, "{seen:?}");
}

fn an_input_method_gets_no_keys() {
    extern "C-unwind" fn source(_: &AnyObject, _: Sel) -> *mut NSString {
        let source = NSString::from_str("com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese");
        Retained::autorelease_return(source)
    }
    let _layout = Layout::new(&GERMAN);
    let field = NSTextField::textFieldWithString(&NSString::from_str(""), main_thread());
    let (ui, _, host) = form(&field);
    field.window().unwrap().makeFirstResponder(Some(&field));
    let class = NSTextInputContext::class();
    let name = sel!(selectedKeyboardInputSource);
    // SAFETY: the function has the signature of the method.
    let method = unsafe { StandIn::new(class, name, source as *const ()) };
    let why = refusal(&ui, host, &HostInput::Text("a".into()));
    assert!(why.contains("an input method is on"), "{why}");
    assert_eq!(field.stringValue().to_string(), "");
    drop(method);
    give(&ui, host, &HostInput::Text("a".into())).unwrap();
    assert_eq!(field.stringValue().to_string(), "a");
}

// ------------------------------------------ what follows the real pointer -----

fn nothing_moves_the_window() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    let before = native.frame();
    view.take();
    let all = [click(20.0, 30.0), drag(&[(20.0, 30.0), (90.0, 30.0)])];
    native.setMovableByWindowBackground(true);
    view.ivars().moves_window.set(true);
    // It would hear of the pointer before the press.
    view.track(NSTrackingAreaOptions::empty());
    for input in &all {
        let why = refusal(&ui, host, input);
        assert!(
            why.starts_with("here a press would move the window"),
            "{why}"
        );
    }
    assert_eq!(view.take(), [""; 0]);
    native.setMovableByWindowBackground(false);
    give(&ui, host, &all[0]).unwrap();

    // By the widget itself.
    view.take();
    let down: Rc<RefCell<Option<Retained<NSEvent>>>> = Rc::default();
    view.on(move |view, line| {
        if line.starts_with("down") {
            let event = platform().currentEvent().unwrap();
            view.window().unwrap().performWindowDragWithEvent(&event);
            down.replace(Some(event));
        }
    });
    for (input, kind) in all.iter().zip(["clicks", "places"]) {
        let why = refusal(&ui, host, input);
        assert!(why.contains("performWindowDragWithEvent"), "{why}");
        assert!(why.starts_with("after 1 of ") || kind == "clicks", "{why}");
        let mut seen = view.take();
        seen.retain(|line| !line.starts_with("exited"));
        assert_eq!(seen.len(), 2, "{seen:?}");
    }
    assert_eq!(native.frame(), before);
}

define_class!(
    /// What drags, without being a view or saying that it is an `NSDraggingSource`.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Vec<usize>>]
    struct Source;

    impl Source {
        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _: &AnyObject, _: NSPoint, operation: usize) {
            self.ivars().borrow_mut().push(operation);
        }
    }
);

/// macOS would take the real pointer for it, and drop what is dragged wherever that is.
fn nothing_is_dragged_out_of_the_widget() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.take();
    let source = Source::alloc(main_thread()).set_ivars(RefCell::default());
    // SAFETY: the initializer of `NSObject`.
    let source: Retained<Source> = unsafe { msg_send![super(source), init] };
    let way = drag(&[(20.0, 30.0), (40.0, 30.0), (90.0, 30.0), (95.0, 30.0)]);
    for old in [false, true] {
        let own = source.clone();
        view.on(move |view, line| {
            if line.starts_with("dragged 40") {
                let event = platform().currentEvent().unwrap();
                let none: Option<&AnyObject> = None;
                // SAFETY: the signatures of `NSView`. Neither has anything to drag, should it
                // ever reach AppKit.
                unsafe {
                    if old {
                        let image = nativane_appkit::objc2_app_kit::NSImage::new();
                        let () = msg_send![view, dragImage: &*image, at: NSPoint::ZERO,
                            offset: NSSize::ZERO, event: &*event, pasteboard: none,
                            source: &*own, slideBack: false];
                    } else {
                        let items = objc2_foundation::NSArray::<AnyObject>::new();
                        let session: Option<Retained<AnyObject>> = msg_send![view,
                            beginDraggingSessionWithItems: &*items, event: &*event,
                            source: &*own];
                        assert!(session.is_some());
                    }
                }
            }
        });
        let why = refusal(&ui, host, &way);
        assert!(why.starts_with("after 2 of 4 places: "), "{why}");
        assert!(why.contains("drag something out"), "{why}");
        let all = ["down 20,30 0 x1", "dragged 40,30 0", "up 40,30 0 x1"];
        assert_eq!(view.take(), all);
        ui.pass();
        let ended: &[usize] = if old { &[] } else { &[0] };
        assert_eq!(source.ivars().take(), ended);
    }
    drop(ui);

    // What is selected in a text, which AppKit drags, and then nothing is.
    let text = NSTextView::initWithFrame(NSTextView::alloc(main_thread()), rect(200.0, 80.0));
    text.setString(&NSString::from_str("Some text"));
    let (ui, _, host) = form(&text);
    text.setSelectedRange(NSRange::new(0, 9));
    let way = drag(&[(8.0, 6.0), (40.0, 6.0)]);
    let why = refusal(&ui, host, &way);
    assert!(why.contains("would begin to drag something out"), "{why}");
    assert_eq!(text.selectedRange(), NSRange::new(0, 9));
    text.setSelectedRange(NSRange::new(0, 0));
    give(&ui, host, &way).unwrap();
    assert!(text.selectedRange().length > 0);
}

// -------------------------------------------------------- at other times -----

define_class!(
    /// Is found at a place so many times, and then lets the pointer through.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Vanishes]
    struct Vanishing;

    impl Vanishing {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _: NSPoint) -> *const NSView {
            let left = self.ivars().times.get();
            self.ivars().times.set(left.saturating_sub(1));
            if left == 0 { std::ptr::null() } else { &raw const **self }
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self, _: &NSEvent) {
            self.ivars().has_got.set(true);
        }
    }
);

#[derive(Default)]
struct Vanishes {
    times: Cell<usize>,
    has_got: Cell<bool>,
}

/// AppKit is asked before a step, and again when the event comes out of the queue.
fn what_has_changed_on_the_way_is_seen() {
    let view = Vanishing::alloc(main_thread()).set_ivars(Vanishes::default());
    // SAFETY: the initializer of `NSView`.
    let view: Retained<Vanishing> =
        unsafe { msg_send![super(view), initWithFrame: rect(200.0, 80.0)] };
    let (ui, _, host) = form(&view);
    view.ivars().has_got.set(false);
    // Once for the movement to the place, and once for the press.
    view.ivars().times.set(2);
    let why = refusal(&ui, host, &click(20.0, 30.0));
    assert!(
        why.contains("something else has come to this place"),
        "{why}"
    );
    assert!(!view.ivars().has_got.get());
    view.ivars().times.set(100);
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    assert!(view.ivars().has_got.get());
}

/// Something in the application runs the loop and leaves the events where they are.
fn a_press_that_comes_too_late_reaches_nobody() {
    let view = Recorder::new();
    view.ivars().takes_first_click.set(true);
    let (ui, _, host) = form(&view);
    view.take();
    let way = ui.app.input(host, &click(20.0, 30.0)).unwrap();
    let before = implementations();
    // Until the press comes, the first click is for that view alone.
    let other = Recorder::new();
    while way.result().is_none() {
        assert!(!other.acceptsFirstMouse(None));
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
        // SAFETY: a constant of the system.
        let mode = unsafe { NSDefaultRunLoopMode };
        NSRunLoop::mainRunLoop().runMode_beforeDate(mode, &soon);
    }
    assert_eq!(implementations(), before);
    let why = way.result().unwrap().unwrap_err().to_string();
    assert!(why.contains("AppKit has not handed the event on"), "{why}");
    ui.wait_for_the_mouse();
    ui.pass();
    assert_eq!(view.take(), [""; 0]);
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    assert_eq!(view.take().len(), 2);
}

/// Two actions are two clicks, also for a widget that counts them by their times.
fn two_presses_are_no_double_click() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    let times = Rc::new(RefCell::new(Vec::new()));
    let own = Rc::clone(&times);
    view.on(move |_, line| {
        if line.starts_with("down") {
            own.borrow_mut()
                .push(platform().currentEvent().unwrap().timestamp());
        }
    });
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    let between = |times: &[f64]| times[1] - times[0];
    assert!(between(&times.take()) >= NSEvent::doubleClickInterval());
    let twice = press(20.0, 30.0, PointerButton::Primary, "", true);
    give(&ui, host, &twice).unwrap();
    assert!(between(&times.take()) < NSEvent::doubleClickInterval());
}

/// The window is one of a program around the tree, which gives its bar what nobody takes.
fn in_a_window_of_a_program_keys_with_command_are_refused() {
    use crate::embedded::{Around, page, wait_for};
    let _layout = Layout::new(&GERMAN);
    let page = page();
    let around = Around::new();
    let host = page.node(page.column, WidgetKind::NativeHost, "");
    let px = |pixels| nativane_core::Length::px(pixels).unwrap();
    page.app.set(host, PropertyId::Width, px(200.0)).unwrap();
    page.app.set(host, PropertyId::Height, px(80.0)).unwrap();
    let view = Recorder::new();
    attach(&page.app, host, &view).unwrap();
    around.put(&page);
    around.show();
    page.settle();
    around.window.makeFirstResponder(Some(&view));
    view.take();
    let result = |input: &HostInput| {
        let way = page.app.input(host, input).unwrap();
        wait_for("the input is given", || way.result().is_some());
        way.result().unwrap()
    };
    for key in ["Ctrl+b", "F5"] {
        let refused = result(&keys(&[key]));
        if key == "F5" {
            refused.unwrap();
        } else {
            let why = refused.unwrap_err().to_string();
            assert!(why.contains("menu bar"), "{key}: {why}");
        }
    }
    result(&keys(&["a"])).unwrap();
    assert_eq!(view.take().len(), 4);
    wait_for("a press arrives", || {
        result(&click(20.0, 30.0)).is_ok() && !view.take().is_empty()
    });
}

// ------------------------------------------------------- what goes wrong -----

/// Does something once when the loop goes on: after what was looked at before it fell asleep,
/// and before what it does then.
fn when_the_loop_goes_on(act: impl FnOnce() + 'static) {
    use objc2_core_foundation::{CFRunLoop, CFRunLoopActivity, CFRunLoopObserver};
    let act = Cell::new(Some(act));
    let block = RcBlock::new(move |_: *mut CFRunLoopObserver, _: CFRunLoopActivity| {
        if let Some(act) = act.take() {
            act();
        }
    });
    let when = CFRunLoopActivity::AfterWaiting.0;
    // SAFETY: the block takes these arguments, and is called on this thread, where the loop is.
    unsafe {
        let observer = CFRunLoopObserver::with_handler(None, when, false, 0, Some(&block));
        let modes = objc2_core_foundation::kCFRunLoopCommonModes;
        CFRunLoop::main()
            .unwrap()
            .add_observer(observer.as_deref(), modes);
    }
}

/// Between two keys of a text the loop goes round, and the widget may use that.
fn a_key_is_looked_at_when_the_window_gets_it() {
    let view = Recorder::new();
    let secret = NSSecureTextField::initWithFrame(
        NSSecureTextField::alloc(main_thread()),
        rect(100.0, 24.0),
    );
    view.addSubview(&secret);
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    // How often the focus has still to move, which each key asks for as it goes up.
    let left = Rc::new(Cell::new(0));
    for moves_late in [false, true] {
        native.makeFirstResponder(Some(&view));
        view.take();
        let to = secret.clone();
        let own = Rc::clone(&left);
        view.on(move |view, line| {
            if line.starts_with("key up") {
                let (window, to) = (view.window().unwrap(), to.clone());
                let left = Rc::clone(&own);
                left.set(left.get() + 1);
                let act = move || {
                    left.set(left.get() - 1);
                    assert!(window.makeFirstResponder(Some(&to)));
                };
                if moves_late {
                    when_the_loop_goes_on(act);
                } else {
                    let act = Cell::new(Some(act));
                    let block = RcBlock::new(move |_: NonNull<objc2_foundation::NSTimer>| {
                        act.take().unwrap()();
                    });
                    // SAFETY: the block takes a timer, and is called on this thread.
                    unsafe {
                        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                            0.0, false, &block,
                        );
                    }
                }
            }
        });
        let result = give(&ui, host, &HostInput::Text("ab".into()));
        assert_eq!(secret.stringValue().to_string(), "");
        // The timer may come after the second key.
        if moves_late || result.is_err() {
            let why = result.unwrap_err().to_string();
            assert!(why.starts_with("after 1 of 2 keys: "), "{why}");
            assert!(why.contains("password"), "{why}");
        }
        // A timer that is late would move the focus in what comes next.
        ui.wait_for("the focus has moved", || left.get() == 0);
    }
    // In the middle of a key: by its Shift.
    native.makeFirstResponder(Some(&view));
    let to = secret.clone();
    view.on(move |view, line| {
        if line.starts_with("flags 56") {
            view.window().unwrap().makeFirstResponder(Some(&to));
        }
    });
    let why = refusal(&ui, host, &keys(&["Shift+Left"]));
    assert!(why.contains("password"), "{why}");
}

/// The second press waits until it is no double click.
fn nothing_is_pressed_when_the_person_begins_meanwhile() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    let person = Person::new();
    person.holds(0, NONE);
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    let since = std::time::Instant::now();
    view.take();
    let way = ui.app.input(host, &click(20.0, 30.0)).unwrap();
    let half = NSEvent::doubleClickInterval() / 2.0;
    ui.wait_for("the middle of the wait", || {
        since.elapsed().as_secs_f64() > half
    });
    assert_eq!(way.result(), None);
    person.holds(1, NONE);
    ui.wait_for("the answer", || way.result().is_some());
    let result = way.result().unwrap();
    assert_eq!(view.take(), [""; 0]);
    let why = result.unwrap_err().to_string();
    assert!(why.contains("holds a button"), "{why}");

    // Between the look at the person and the press.
    person.holds(0, NONE);
    let armed = Rc::new(Cell::new(true));
    view.track(NSTrackingAreaOptions::empty());
    view.on(move |_, line| {
        if line.starts_with("entered") && armed.replace(false) {
            when_the_loop_goes_on(|| BUTTONS.store(1, Ordering::Relaxed));
        }
    });
    let why = refusal(&ui, host, &click(20.0, 30.0));
    assert!(why.contains("holds a button"), "{why}");
    assert!(!view.take().iter().any(|line| line.starts_with("down")));
    person.holds(0, NONE);
}

/// Something for a mode of the loop: none wakes in one that nothing is in, for AppKit neither.
fn timer_in(mode: &NSString) -> Retained<objc2_foundation::NSTimer> {
    use objc2_foundation::NSTimer;
    let block = RcBlock::new(|_: NonNull<NSTimer>| {});
    // SAFETY: the block takes a timer. That and the loop are of this thread.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(60.0, false, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, mode);
        timer
    }
}

/// A loop of a control from the press to the release.
#[derive(Clone, Copy)]
struct Follows {
    kinds: NSEventMask,
    mode: &'static str,
    /// Asks again and again, and never lets the loop sleep.
    polls: bool,
}

impl Follows {
    fn run(self, view: &Recorder) {
        let mode = NSString::from_str(self.mode);
        let end = NSDate::dateWithTimeIntervalSinceNow(6.0);
        let timer = timer_in(&mode);
        self.follow(view, &mode, &end);
        timer.invalidate();
    }

    fn follow(self, view: &Recorder, mode: &NSString, end: &NSDate) {
        let until = match self.polls {
            true => NSDate::distantPast(),
            false => end.retain(),
        };
        while end.timeIntervalSinceNow() > 0.0 {
            let event = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
                self.kinds,
                Some(&until),
                mode,
                true,
            );
            match event {
                Some(event) if event.r#type() == NSEventType::LeftMouseUp => {
                    return view.note("up", &event);
                }
                Some(event) => view.note("dragged", &event),
                None => {}
            }
        }
        view.add("nothing in six seconds".into());
    }
}

/// None of these loops is like those of AppKit, which sleep in a mode of their own and take
/// all that the pointer does.
fn a_control_with_an_unusual_loop_gets_the_release() {
    const TRACKING: &str = "NSEventTrackingRunLoopMode";
    const USUAL: &str = "kCFRunLoopDefaultMode";
    const OWN: &str = "AModeOfTheWidget";
    let all = NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp;
    let release = NSEventMask::LeftMouseUp;
    let mut wrong = Vec::new();
    for (kinds, mode, polls) in [
        (all, TRACKING, true),
        (all, USUAL, true),
        (all, OWN, true),
        (all, USUAL, false),
        (all, OWN, false),
        (release, TRACKING, false),
        (release, TRACKING, true),
        (release, OWN, false),
    ] {
        let view = Recorder::new();
        let (ui, _, host) = form(&view);
        view.take();
        let follows = Follows { kinds, mode, polls };
        view.on(move |view, line| {
            if line.starts_with("down") {
                follows.run(view);
            }
        });
        let result = give(
            &ui,
            host,
            &drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]),
        );
        ui.pass();
        let mut expected = vec!["down 10,10 0 x1", "up 60,20 0 x1"];
        if kinds == all {
            expected.splice(1..1, ["dragged 50,10 0", "dragged 60,20 0"]);
        }
        let seen = view.take();
        if result != Ok(()) || seen != expected {
            wrong.push(format!(
                "drag {mode} {polls} {kinds:?}: {result:?} {seen:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Without any loop: it only asks whether the button is still down.
fn a_control_that_asks_for_the_button_goes_on() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.take();
    view.on(move |view, line| {
        if line.starts_with("down") {
            let end = NSDate::dateWithTimeIntervalSinceNow(10.0);
            while NSEvent::pressedMouseButtons() != 0 {
                if end.timeIntervalSinceNow() < 0.0 {
                    return view.add("still down after ten seconds".into());
                }
                std::thread::yield_now();
            }
        }
    });
    give(&ui, host, &click(10.0, 10.0)).unwrap();
    assert_eq!(view.take(), ["down 10,10 0 x1", "up 10,10 0 x1"]);
}

/// The agent repeats what has failed, and that comes too late as well.
fn all_presses_that_come_too_late_reach_nobody() {
    let view = Recorder::new();
    view.ivars().takes_first_click.set(true);
    let (ui, _, host) = form(&view);
    view.take();
    for input in [click(20.0, 30.0), drag(&[(20.0, 30.0), (50.0, 30.0)])] {
        let way = ui.app.input(host, &input).unwrap();
        while way.result().is_none() {
            let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
            // SAFETY: a constant of the system.
            let mode = unsafe { NSDefaultRunLoopMode };
            NSRunLoop::mainRunLoop().runMode_beforeDate(mode, &soon);
        }
        let why = way.result().unwrap().unwrap_err().to_string();
        assert!(why.contains("AppKit has not handed the event on"), "{why}");
    }
    ui.wait_for_the_mouse();
    ui.pass();
    assert_eq!(view.take(), [""; 0]);
    give(&ui, host, &click(20.0, 30.0)).unwrap();
    assert_eq!(view.take().len(), 2);
}

/// What the widget puts in the place of `pressedMouseButtons`. It asks the one before.
static WRAPPED: std::sync::Mutex<Option<Imp>> = std::sync::Mutex::new(None);
static ASKED: AtomicUsize = AtomicUsize::new(0);

extern "C-unwind" fn wrapping(class: *const AnyClass, name: Sel) -> usize {
    type Pressed = extern "C-unwind" fn(*const AnyClass, Sel) -> usize;
    let own = WRAPPED.lock().unwrap().unwrap();
    // One that calls itself would end the process.
    if ASKED.fetch_add(1, Ordering::Relaxed) > 1000 {
        return usize::MAX;
    }
    // SAFETY: what had the place of this function, with its signature.
    unsafe { std::mem::transmute::<Imp, Pressed>(own)(class, name) }
}

/// Two that replace the same method: each has to leave alone what the other has put there.
fn a_widget_may_replace_the_methods_too() {
    let events = NSEvent::class().metaclass();
    let method = events.instance_method(sel!(pressedMouseButtons)).unwrap();
    let real = method.implementation();
    let put = |new: Imp| {
        // SAFETY: both functions that are put there have the signature of the method.
        unsafe { method.set_implementation(new) }
    };
    // SAFETY: only the type of the pointer changes.
    let wrapping = unsafe { std::mem::transmute::<*const (), Imp>(wrapping as *const ()) };
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    let wrap = move |_: &Recorder, line: &str| {
        if line.starts_with("down") {
            WRAPPED.lock().unwrap().replace(put(wrapping));
        }
    };
    let click = click(20.0, 30.0);
    let give = || {
        let way = ui.app.input(host, &click).unwrap();
        ui.wait_for("the input is given", || way.result().is_some());
        way.result().unwrap().unwrap();
    };

    // One that stays is still there, and comes through to AppKit.
    view.on(wrap);
    give();
    let stays = method.implementation();
    ASKED.store(0, Ordering::Relaxed);
    let buttons = NSEvent::pressedMouseButtons();
    let asked = ASKED.load(Ordering::Relaxed);
    // And so it does after others.
    let held = Rc::new(Cell::new(0));
    let own = Rc::clone(&held);
    view.on(move |_, line| {
        if line.starts_with("down") {
            own.set(NSEvent::pressedMouseButtons());
        }
    });
    give();
    give();
    ASKED.store(0, Ordering::Relaxed);
    let later = (
        NSEvent::pressedMouseButtons(),
        ASKED.load(Ordering::Relaxed),
    );
    let after = method.implementation();

    // It puts back what it has found, which is that of the press.
    let found = WRAPPED.lock().unwrap().unwrap();
    put(found);
    let left = std::thread::Builder::new()
        .spawn(NSEvent::pressedMouseButtons)
        .unwrap()
        .join()
        .unwrap();
    // The next press leaves nothing of it.
    view.on(|_, _| {});
    give();
    let end = method.implementation();
    put(real);
    assert_eq!(stays as usize, wrapping as usize, "what was to stay");
    assert_eq!((buttons, asked), (0, 1));
    assert_eq!(held.get(), 1);
    assert_eq!(later, (0, 1));
    assert_eq!(after as usize, wrapping as usize, "what was to stay, later");
    assert_eq!(left, 0);
    assert_eq!(end as usize, real as usize, "what AppKit had");
}

/// The person has opened it, by the menu bar or with a click of their own.
fn a_menu_of_the_person_stays_open() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    ui.native(window).makeFirstResponder(Some(&view));
    let menu = NSMenu::new(main_thread());
    let chosen = Target::new();
    menu.addItem(&item("Something", "", &chosen));
    view.take();
    let has_closed = Rc::new(Cell::new(false));
    let (own, closed, over) = (menu.clone(), Rc::clone(&has_closed), view.clone());
    let is_open = Rc::new(Cell::new(false));
    let opens = Rc::clone(&is_open);
    when_the_loop_goes_on(move || {
        opens.set(true);
        own.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::ZERO, Some(&over));
        closed.set(true);
    });
    let inputs = [click(20.0, 30.0), keys(&["Escape"]), keys(&["a"])];
    let (mut all, mut was_open) = (Vec::new(), false);
    ui.wait_for("the answers", || {
        if all.is_empty() && is_open.get() {
            all.extend(
                inputs
                    .iter()
                    .map(|input| ui.app.input(host, input).unwrap()),
            );
        }
        let is_answered = all.last().is_some_and(|last| last.result().is_some());
        // This ends the loop, and that of the menu with it.
        was_open |= is_answered && !has_closed.get();
        is_answered
    });
    menu.cancelTrackingWithoutAnimation();
    ui.wait_for("the menu closes", || has_closed.get());
    for way in &all {
        let why = way.result().unwrap();
        let why = why.map_or_else(|error| error.to_string(), |()| "given".into());
        assert!(why.contains("a menu is open"), "{why}");
        assert!(!why.contains("Escape"), "{why}");
    }
    assert!(was_open);
    assert_eq!(view.take(), [""; 0]);
}

/// Nobody knows who has opened it, so it may be the person.
fn a_popover_that_was_open_before_stays_open() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    native.makeFirstResponder(Some(&view));
    let (popover, field) = popover(&view);
    ui.pass();
    field.window().unwrap().makeFirstResponder(Some(&field));
    for input in [click(20.0, 30.0), keys(&["Escape"]), keys(&["a"])] {
        let why = refusal(&ui, host, &input);
        assert!(why.contains("a popover is open"), "{why}");
        assert!(!why.contains("Escape"), "{why}");
    }
    assert!(popover.isShown());
    popover.close();
}

/// A menu follows the pointer as well, and may choose an item at the release.
fn a_drag_ends_at_a_menu() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    let menu = NSMenu::new(main_thread());
    let chosen = Target::new();
    for name in ["One", "Two", "Three"] {
        menu.addItem(&item(name, "", &chosen));
    }
    view.take();
    let (own, has_closed) = (menu.clone(), Rc::new(Cell::new(false)));
    let closed = Rc::clone(&has_closed);
    view.on(move |view, line| {
        if line.starts_with("down") {
            own.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::ZERO, Some(view));
            closed.set(true);
        }
    });
    let places = [
        (5.0, 5.0),
        (20.0, 15.0),
        (20.0, 35.0),
        (20.0, 38.0),
        (20.0, 40.0),
    ];
    let way = ui.app.input(host, &drag(&places)).unwrap();
    ui.wait_for("the answer", || way.result().is_some());
    menu.cancelTrackingWithoutAnimation();
    ui.wait_for("the menu closes", || has_closed.get());
    let result = way.result().unwrap();
    assert_eq!(chosen.ivars().get(), 0);
    let why = result.unwrap_err().to_string();
    assert!(why.starts_with("after 1 of 5 places: "), "{why}");
    assert!(why.contains("a menu is open"), "{why}");
}

/// What the person presses meanwhile is theirs.
fn a_key_is_given_without_those_of_the_person() {
    let view = Recorder::new();
    // The Menus get what the view leaves.
    view.ivars().passes_keys.set(true);
    let (ui, window, host) = form(&view);
    let menu = ui.text(WidgetKind::Menu, "Edit");
    let bold = ui.text(WidgetKind::MenuItem, "Bold");
    ui.set(bold, PropertyId::Shortcut, "Ctrl+D");
    ui.app.append(menu, bold).unwrap();
    ui.app.append(window, menu).unwrap();
    ui.listen(bold, EventKind::Click);
    ui.settle();
    let native = ui.native(window);
    native.makeFirstResponder(Some(&view));
    view.take();
    let own = native.clone();
    view.on(move |_, line| {
        if line.starts_with("key \"") {
            // As a loop in `keyDown:` has it.
            let letter = crate::support::Key("d", 2);
            let [down, up] = crate::support::key_events(own.windowNumber(), COMMAND, letter, false);
            own.sendEvent(&down);
            own.sendEvent(&up);
        }
    });
    give(&ui, host, &keys(&["Left"])).unwrap();
    ui.settle();
    assert!(ui.has_event(EventKind::Click));
}

/// An event of the person's in this window.
fn of_person(window: &NSWindow, kind: NSEventType, place: NSPoint) -> Retained<NSEvent> {
    let time = NSProcessInfo::processInfo().systemUptime();
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind, place, NONE, time, window.windowNumber(), None, 1, 1, 1.0,
    )
    .unwrap()
}

/// What the person presses beside the widget, which is narrower than the window.
fn add_beside(window: &NSWindow) -> (Retained<Recorder>, NSPoint) {
    let beside = Recorder::new();
    beside.ivars().takes_first_click.set(true);
    beside.setFrame(NSRect::new(
        NSPoint::new(125.0, 4.0),
        NSSize::new(20.0, 20.0),
    ));
    window.contentView().unwrap().addSubview(&beside);
    let place = beside.convertPoint_toView(NSPoint::new(10.0, 10.0), None);
    (beside, place)
}

/// Hands all events on until this is so, as a control may that waits for its own release.
fn hand_on_until(mut is_over: impl FnMut() -> bool) {
    let end = NSDate::dateWithTimeIntervalSinceNow(6.0);
    while !is_over() && end.timeIntervalSinceNow() > 0.0 {
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
        // SAFETY: a constant of AppKit.
        let mode = unsafe { nativane_appkit::objc2_app_kit::NSEventTrackingRunLoopMode };
        let event = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&soon),
            mode,
            true,
        );
        if let Some(event) = event {
            platform().sendEvent(&event);
        }
    }
}

const LEFT: (NSEventType, NSEventType) = (NSEventType::LeftMouseDown, NSEventType::LeftMouseUp);
const RIGHT: (NSEventType, NSEventType) = (NSEventType::RightMouseDown, NSEventType::RightMouseUp);

/// A control of the person's own follows their pointer, and takes any release for its end.
fn the_release_does_not_end_what_the_person_drags() {
    for in_the_same_window in [false, true] {
        for is_in_its_handler in [false, true] {
            while_the_person_presses(in_the_same_window, is_in_its_handler);
        }
    }
}

/// If the widget is still in the handler of its press, that may wait for the release in the
/// queue.
fn while_the_person_presses(in_the_same_window: bool, is_in_its_handler: bool) {
    let case = format!("the same window: {in_the_same_window}, in it: {is_in_its_handler}");
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = match in_the_same_window {
        true => ui.native(window),
        false => plain_window(),
    };
    let (beside, theirs) = add_beside(&native);
    native.orderBack(None);
    let person = Person::new();
    person.holds(0, NONE);
    // AppKit drops a click in a window that has just been shown.
    ui.wait_for("a click arrives", || {
        for kind in [LEFT.0, LEFT.1] {
            platform().postEvent_atStart(&of_person(&native, kind, theirs), false);
        }
        !beside.ivars().lines.borrow().is_empty()
    });
    ui.wait_for_the_mouse();
    ui.pass();
    beside.take();
    view.take();
    let before = implementations();
    let all: Rc<RefCell<Vec<String>>> = Rc::default();
    let follows = Follows {
        kinds: NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp,
        mode: "NSEventTrackingRunLoopMode",
        polls: false,
    };
    let (noted, is_over) = (Rc::clone(&all), Rc::new(Cell::new(false)));
    let ends = Rc::clone(&is_over);
    beside.on(move |beside, line| {
        noted.borrow_mut().push(format!("theirs {line}"));
        if line.starts_with("down") {
            follows.run(beside);
            // This is not called in the middle of itself.
            let end = beside.ivars().lines.borrow().last().cloned();
            let end = format!("theirs {}", end.unwrap());
            noted.borrow_mut().push(end);
            ends.set(true);
        }
    });
    let (noted, other) = (Rc::clone(&all), native.clone());
    view.on(move |_, line| {
        noted.borrow_mut().push(format!("ours {line}"));
        if line.starts_with("down") {
            BUTTONS.store(1, Ordering::Relaxed);
            platform().postEvent_atStart(&of_person(&other, LEFT.0, theirs), false);
            if is_in_its_handler {
                let is_over = Rc::clone(&is_over);
                hand_on_until(move || is_over.get());
            }
        }
    });
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
    let way = ui.app.input(host, &way).unwrap();
    let begun = || beside.ivars().lines.borrow().len();
    let mut rounds = 0;
    ui.wait_for("the person has let go", || {
        rounds += usize::from(begun() > 0);
        match rounds {
            // Theirs is a real drag, which nothing here keeps from AppKit.
            50 => {
                assert_eq!(implementations(), before, "{case}");
                // macOS says so before the program has the event.
                BUTTONS.store(0, Ordering::Relaxed);
            }
            100 => {
                assert_eq!(begun(), 1, "{case}: {:?}", beside.ivars().lines.borrow());
                platform().postEvent_atStart(&of_person(&native, LEFT.1, theirs), false);
            }
            _ => {}
        }
        rounds > 100 && way.result().is_some()
    });
    let why = way.result().unwrap().unwrap_err().to_string();
    assert!(why.starts_with("after 1 of 3 places: "), "{case}: {why}");
    let is_withheld = in_the_same_window && is_in_its_handler;
    assert_eq!(why.contains("look pressed"), is_withheld, "{case}: {why}");
    ui.wait_for_the_mouse();
    ui.pass();
    let (down, up) = ("down 10,10 0 x1", "up 10,10 0 x1");
    let [ours, theirs] = ["ours", "theirs"].map(|who| {
        let of = |line: &str| format!("{who} {line}");
        (of(down), of(up))
    });
    let expected = match (is_in_its_handler, in_the_same_window) {
        (false, _) => vec![ours.0, ours.1, theirs.0, theirs.1],
        (true, false) => vec![ours.0, theirs.0, theirs.1, ours.1],
        (true, true) => vec![ours.0, theirs.0, theirs.1],
    };
    assert_eq!(all.take(), expected, "{case}");
    native.orderOut(None);
}

/// Does something once when a button is held here, before the widget has the press.
fn before_the_press(act: Box<dyn FnOnce()>) {
    when_the_loop_goes_on(move || match NSEvent::pressedMouseButtons() {
        0 => before_the_press(act),
        _ => act(),
    });
}

/// Ours comes last, so AppKit gives the release to the widget.
fn a_click_of_the_person_before_ours_takes_nothing() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    let (beside, theirs) = add_beside(&native);
    view.take();
    before_the_press(Box::new(move || {
        for kind in [LEFT.1, LEFT.0] {
            platform().postEvent_atStart(&of_person(&native, kind, theirs), true);
        }
    }));
    let way = drag(&[(10.0, 10.0), (50.0, 10.0)]);
    give(&ui, host, &way).unwrap();
    assert_eq!(beside.take(), ["down 10,10 0 x1", "up 10,10 0 x1"]);
    let all = ["down 10,10 0 x1", "dragged 50,10 0", "up 50,10 0 x1"];
    assert_eq!(view.take(), all);
}

/// AppKit knows one pressed view in a window for each button, and the last one gets the
/// release. So only a press with the same button takes it from the widget.
fn the_release_is_withheld_where_it_would_go_elsewhere() {
    for (kinds, is_withheld) in [(LEFT, true), (RIGHT, false)] {
        let view = Recorder::new();
        let (ui, window, host) = form(&view);
        let native = ui.native(window);
        let (beside, theirs) = add_beside(&native);
        view.take();
        let (own, pressed) = (native.clone(), beside.clone());
        view.on(move |_, line| {
            if line.starts_with("down") {
                for kind in [kinds.0, kinds.1] {
                    platform().postEvent_atStart(&of_person(&own, kind, theirs), false);
                }
                // The widget is still in the handler of its press.
                hand_on_until(|| pressed.ivars().lines.borrow().len() > 1);
            }
        });
        let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
        let why = refusal(&ui, host, &way);
        assert!(why.starts_with("after 1 of 3 places: "), "{why}");
        assert!(why.contains("has pressed a button"), "{why}");
        assert_eq!(why.contains("look pressed"), is_withheld, "{why}");
        ui.wait_for_the_mouse();
        ui.pass();
        assert_eq!(beside.take().len(), 2);
        let all = ["down 10,10 0 x1", "up 10,10 0 x1"];
        assert_eq!(view.take(), all[..if is_withheld { 1 } else { 2 }]);
    }
}

/// Runs a loop that fetches no events, as an animation does that is waited for.
fn animate_until(mut is_over: impl FnMut() -> bool) {
    // SAFETY: a constant of AppKit.
    let mode = unsafe { nativane_appkit::objc2_app_kit::NSEventTrackingRunLoopMode };
    let end = NSDate::dateWithTimeIntervalSinceNow(6.0);
    while !is_over() && end.timeIntervalSinceNow() > 0.0 {
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
        NSRunLoop::mainRunLoop().runMode_beforeDate(mode, &soon);
    }
}

/// The steps of the drag wait in the queue before the release.
fn steps_arrive_after_a_handler_that_fetches_nothing() {
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.take();
    view.on(|_, line| {
        if line.starts_with("down") {
            animate_until(|| NSEvent::pressedMouseButtons() == 0);
        }
    });
    give(&ui, host, &way).unwrap();
    let all = [
        "down 10,10 0 x1",
        "dragged 50,10 0",
        "dragged 60,20 0",
        "up 60,20 0 x1",
    ];
    assert_eq!(view.take(), all);

    // One that is not waited for: what has not arrived is not said to be, and never comes.
    let given: Rc<RefCell<Option<nativane_core::Inputting>>> = Rc::default();
    let own = Rc::clone(&given);
    view.on(move |_, line| {
        if line.starts_with("down") {
            animate_until(|| own.borrow().as_ref().unwrap().result().is_some());
        }
    });
    given.replace(Some(ui.app.input(host, &way).unwrap()));
    let result = || given.borrow().as_ref().unwrap().result();
    ui.wait_for("the answer", || result().is_some());
    let why = result().unwrap().unwrap_err().to_string();
    assert!(why.starts_with("after 1 of 3 places: "), "{why}");
    ui.wait_for_the_mouse();
    ui.pass();
    assert_eq!(view.take(), ["down 10,10 0 x1", "up 60,20 0 x1"]);

    // What is no longer allowed when it comes.
    let poster = ui.app.poster();
    view.on(move |_, line| {
        if line.starts_with("down") {
            animate_until(|| NSEvent::pressedMouseButtons() == 0);
            HELD.store(SHIFT.0, Ordering::Relaxed);
        } else if line.starts_with("up") {
            poster.post(|_| HELD.store(0, Ordering::Relaxed)).unwrap();
        }
    });
    let person = Person::new();
    person.holds(0, NONE);
    let why = refusal(&ui, host, &way);
    person.holds(0, NONE);
    assert!(why.starts_with("after 1 of 3 places: "), "{why}");
    assert!(why.contains("holds a key"), "{why}");
    assert_eq!(view.take(), ["down 10,10 0 x1", "up 60,20 0 x1"]);
}

/// Nothing takes the real pointer, also if the button is already up in the eyes of the program.
fn what_follows_late_drags_nothing_out() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.take();
    view.on(|view, line| {
        if line.starts_with("down") {
            animate_until(|| NSEvent::pressedMouseButtons() == 0);
        } else if line.starts_with("dragged") {
            let event = platform().currentEvent().unwrap();
            view.window().unwrap().performWindowDragWithEvent(&event);
        }
    });
    let why = refusal(&ui, host, &drag(&[(10.0, 10.0), (50.0, 10.0)]));
    assert!(why.contains("begun to move its window"), "{why}");
    let all = ["down 10,10 0 x1", "dragged 50,10 0", "up 50,10 0 x1"];
    assert_eq!(view.take(), all);
}

/// The agent would repeat it, and the widget have it twice.
fn a_key_that_comes_too_late_reaches_nobody() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    ui.native(window).makeFirstResponder(Some(&view));
    view.take();
    let way: Rc<RefCell<Option<nativane_core::Inputting>>> = Rc::default();
    let own = Rc::clone(&way);
    view.on(move |_, line| {
        if line.starts_with("key up") {
            // In a mode in which nothing else goes on.
            let mode = NSString::from_str("AModeOfTheWidget");
            let timer = timer_in(&mode);
            let end = NSDate::dateWithTimeIntervalSinceNow(6.0);
            let is_answered = || own.borrow().as_ref().unwrap().result().is_some();
            while !is_answered() && end.timeIntervalSinceNow() > 0.0 {
                let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
                NSRunLoop::mainRunLoop().runMode_beforeDate(&mode, &soon);
            }
            timer.invalidate();
        }
    });
    way.replace(Some(
        ui.app.input(host, &HostInput::Text("ab".into())).unwrap(),
    ));
    ui.wait_for("the answer", || {
        way.borrow().as_ref().unwrap().result().is_some()
    });
    let result = way.borrow().as_ref().unwrap().result().unwrap();
    let why = result.unwrap_err().to_string();
    assert!(why.starts_with("after 1 of 2 keys: "), "{why}");
    ui.pass();
    assert_eq!(view.take().len(), 2);
}

/// AppKit gives the rest of a drag to the view that was pressed last in the window, so the widget
/// gets the release before that.
fn a_drag_ends_when_the_person_clicks() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    let native = ui.native(window);
    let (beside, theirs) = add_beside(&native);
    view.take();
    view.on(move |_, line| {
        if line.starts_with("down") {
            for kind in [LEFT.0, LEFT.1] {
                platform().postEvent_atStart(&of_person(&native, kind, theirs), false);
            }
        }
    });
    let way = drag(&[(10.0, 10.0), (50.0, 10.0), (60.0, 20.0)]);
    let why = refusal(&ui, host, &way);
    assert!(why.starts_with("after 1 of 3 places: "), "{why}");
    assert!(why.contains("has pressed a button"), "{why}");
    ui.pass();
    assert_eq!(beside.take(), ["down 10,10 0 x1", "up 10,10 0 x1"]);
    assert_eq!(view.take(), ["down 10,10 0 x1", "up 10,10 0 x1"]);
}
