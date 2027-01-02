//! Section 7 of the architecture document: the pointer and keys of a user for the widget in a
//! NativeHost, made within the process.

use std::cell::RefCell;

use nativane_appkit::attach;
use nativane_appkit::objc2_app_kit::{
    NSEvent, NSSecureTextField, NSSlider, NSTextField, NSTrackingArea, NSTrackingAreaOptions,
    NSView,
};
use nativane_core::{
    ActionError, Application, HostInput, KeyPress, Modifiers, NodeId, Place, PointerButton,
    PropertyId, WidgetKind,
};
use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::support::{Ui, main_thread, platform};

crate::tests![
    a_widget_hears_what_the_pointer_does,
    a_widget_hears_keys,
    a_slider_is_dragged,
    a_text_field_is_typed_into_and_one_for_a_password_is_not,
    hover_comes_and_goes_and_is_refused_where_movements_are_wanted,
];

define_class!(
    /// Writes down what it gets.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Vec<String>>]
    struct Recorder;

    impl Recorder {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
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
        #[unsafe(method(keyDown:))]
        fn key(&self, event: &NSEvent) {
            let text = event.characters().map(|text| text.to_string());
            let held = event.modifierFlags().0 >> 16;
            let line = format!("key {:?} {} {held:x}", text.unwrap_or_default(), event.keyCode());
            self.ivars().borrow_mut().push(line);
        }
    }
);

impl Recorder {
    fn new() -> Retained<Recorder> {
        let this = Recorder::alloc(main_thread()).set_ivars(RefCell::default());
        // SAFETY: the initializer of `NSView`.
        unsafe { msg_send![super(this), initWithFrame: rect(120.0, 80.0)] }
    }

    fn note(&self, what: &str, event: &NSEvent) {
        let place = self.convertPoint_fromView(event.locationInWindow(), None);
        let count = match what {
            "down" | "up" => format!(" x{}", event.clickCount()),
            _ => String::new(),
        };
        let held = event.modifierFlags().0 >> 16;
        let line = format!("{what} {},{} {held:x}{count}", place.x, place.y);
        self.ivars().borrow_mut().push(line);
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

#[track_caller]
fn give(ui: &Ui, host: NodeId, input: &HostInput) -> Result<(), ActionError> {
    let app: &Application = &ui.app;
    let way = app.input(host, input)?;
    ui.wait_for("the input is given", || way.result().is_some());
    way.result().unwrap()
}

fn a_widget_hears_what_the_pointer_does() {
    let view = Recorder::new();
    let (ui, window, host) = form(&view);
    view.ivars().take();
    let before = NSEvent::mouseLocation();
    give(
        &ui,
        host,
        &press(20.0, 30.0, PointerButton::Primary, "", false),
    )
    .unwrap();
    assert_eq!(view.ivars().take(), ["down 20,30 0 x1", "up 20,30 0 x1"]);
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
    assert_eq!(view.ivars().take(), double);
    give(
        &ui,
        host,
        &press(20.0, 30.0, PointerButton::Secondary, "", false),
    )
    .unwrap();
    assert_eq!(
        view.ivars().take(),
        ["right down 20,30 0", "right up 20,30 0"]
    );
    let drag = HostInput::Drag {
        places: vec![at(10.0, 10.0), at(50.0, 20.0), at(300.0, 20.0)],
        button: PointerButton::Primary,
        with: Modifiers::default(),
    };
    give(&ui, host, &drag).unwrap();
    let dragged = [
        "down 10,10 0 x1",
        "dragged 50,20 0",
        "dragged 300,20 0",
        "up 300,20 0 x1",
    ];
    assert_eq!(view.ivars().take(), dragged);
    let place = at(20.0, 30.0);
    give(&ui, host, &HostInput::Wheel { place, notches: 2 }).unwrap();
    assert_eq!(
        view.ivars().take(),
        ["wheel -1 20,30 0", "wheel -1 20,30 0"]
    );
    assert_eq!(NSEvent::mouseLocation(), before);
    assert_eq!(NSEvent::pressedMouseButtons(), 0);
    assert!(!platform().isActive() && !ui.native(window).isKeyWindow());
}

fn a_widget_hears_keys() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    let window = view.window().unwrap();
    window.makeFirstResponder(None);
    view.ivars().take();
    let elsewhere = give(&ui, host, &keys(&["a"])).unwrap_err();
    assert!(elsewhere.to_string().contains("focus"), "{elsewhere}");
    window.makeFirstResponder(Some(&view));
    give(&ui, host, &keys(&["a", "A", "Shift+End", "Ctrl+b"])).unwrap();
    let seen = view.ivars().take();
    println!("{seen:?}");
    assert_eq!(seen.len(), 4);
    assert!(seen[0].starts_with("key \"a\"") && seen[1].starts_with("key \"A\""));
    for refused in ["Ctrl+c", "Ctrl+Shift+v", "Ctrl+x"] {
        assert!(matches!(
            give(&ui, host, &keys(&[refused])),
            Err(ActionError::NotPossible(_))
        ));
    }
    let emoji = give(&ui, host, &HostInput::Text("a\u{1f600}".into())).unwrap_err();
    assert!(emoji.to_string().contains("no key"), "{emoji}");
    assert!(view.ivars().take().is_empty());
}

fn a_slider_is_dragged() {
    let slider = NSSlider::initWithFrame(NSSlider::alloc(main_thread()), rect(200.0, 30.0));
    slider.setMaxValue(100.0);
    let (ui, _, host) = form(&slider);
    let middle = ui.observe(host).frame.height / 2.0;
    let drag = HostInput::Drag {
        places: vec![at(20.0, middle), at(60.0, middle), at(150.0, middle)],
        button: PointerButton::Primary,
        with: Modifiers::default(),
    };
    give(&ui, host, &drag).unwrap();
    let value = slider.doubleValue();
    assert!((60.0..90.0).contains(&value), "{value}");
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
}

fn hover_comes_and_goes_and_is_refused_where_movements_are_wanted() {
    let view = Recorder::new();
    let (ui, _, host) = form(&view);
    view.track(NSTrackingAreaOptions::empty());
    view.ivars().take();
    give(&ui, host, &HostInput::Hover(at(20.0, 30.0))).unwrap();
    assert_eq!(view.ivars().take(), ["entered 20,30 0"]);
    give(&ui, host, &HostInput::Hover(at(90.0, 30.0))).unwrap();
    assert_eq!(view.ivars().take(), ["exited 90,30 0"]);
    view.track(NSTrackingAreaOptions::MouseMoved);
    let refused = give(&ui, host, &HostInput::Hover(at(20.0, 30.0))).unwrap_err();
    assert!(refused.to_string().contains("mouseMoved"), "{refused}");
    assert!(view.ivars().take().is_empty());
}
