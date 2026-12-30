//! The stars of the guide "A control of your own" on macOS: what VoiceOver gets of them, and
//! what they do with the mouse and the keys. A process cannot try that with another one
//! there, as `examples.rs` does elsewhere, so this is a program of its own.
#![allow(unsafe_code, clippy::unwrap_used)]

#[cfg(all(target_os = "macos", feature = "appkit"))]
#[path = "../../../docs/guides/own-control/stars_appkit.rs"]
mod stars;

#[cfg(all(target_os = "macos", feature = "appkit"))]
fn main() -> Result<(), nativane::RunError> {
    use nativane::App;
    use nativane::appkit::objc2_app_kit::{NSApplication, NSEvent, NSView};
    use nativane::appkit::objc2_foundation::{NSNumber, NSPoint, NSString};
    use nativane::appkit::{objc2, objc2_app_kit};
    use objc2::MainThreadMarker;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSEventModifierFlags, NSEventType};

    fn find(view: &NSView) -> Option<Retained<NSView>> {
        let inside = view.subviews();
        inside.iter().find_map(|view| match view.class().name() {
            name if name == c"OwnStars" => Some(view),
            _ => find(&view),
        })
    }

    fn check(view: &NSView, value: impl Fn() -> u32) {
        // SAFETY: the methods of `NSAccessibility`, with their types.
        let number = || unsafe {
            let number: Retained<NSNumber> = msg_send![view, accessibilityValue];
            number.as_u32()
        };
        let text = |text: Option<Retained<NSString>>| text.unwrap().to_string();
        // SAFETY: as above.
        unsafe {
            assert!(msg_send![view, isAccessibilityElement]);
            assert_eq!(text(msg_send![view, accessibilityLabel]), "Rating");
            assert_eq!(text(msg_send![view, accessibilityRole]), "AXSlider");
            assert_eq!(
                text(msg_send![view, accessibilityValueDescription]),
                "3 of 5"
            );
            assert_eq!(number(), 3);
            assert!(msg_send![view, isAccessibilityEnabled]);
            assert!(msg_send![view, accessibilityPerformIncrement]);
            assert_eq!((number(), value()), (4, 4));
            assert!(msg_send![view, accessibilityPerformDecrement]);
            assert_eq!((number(), value()), (3, 3));
        }

        let number = view.window().unwrap().windowNumber();
        let (none, left) = (NSEventModifierFlags::empty(), NSEventType::LeftMouseDown);
        let key = |code: u16, text: &str| {
            let (kind, text) = (NSEventType::KeyDown, NSString::from_str(text));
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, NSPoint::ZERO, none, 0.0, number, None, &text, &text, false, code,
            );
            view.keyDown(&event.unwrap());
        };
        for (code, text, expected) in [
            (124, "", 4),
            (126, "", 5),
            (124, "", 5),
            (123, "", 4),
            (125, "", 3),
            (115, "", 0),
            (119, "", 5),
            (18, "1", 1),
            (22, "6", 1),
            (20, "3", 3),
        ] {
            key(code, text);
            assert_eq!(value(), expected, "after key {code} {text:?}");
        }
        let place = view.convertPoint_toView(NSPoint::new(100.0, 12.0), None);
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            left, place, none, 0.0, number, None, 0, 1, 1.0,
        );
        view.mouseDown(&event.unwrap());
        assert_eq!(value(), 4);
    }

    // Behind the windows of others, for whoever works at this Mac.
    // SAFETY: there is no other thread yet.
    unsafe { std::env::set_var("NATIVANE_BACKGROUND", "1") };
    let is_checked = std::rc::Rc::new(std::cell::Cell::new(false));
    let checked = is_checked.clone();
    App::new("dev.nativane.OwnControl")
        .on_error(|error| panic!("{error}"))
        .run(move |ui| {
            let rating = ui.state(3);
            let is_locked = ui.state(false);
            let stars = stars::Stars::new("Rating", move |value| rating.set(value));
            let host = ui.native_host();
            stars.put_into(host);
            let shown = stars.clone();
            host.follow(rating, move |value| shown.show(*value))
                .follow(is_locked, move |is_locked| stars.enable(!is_locked));
            ui.window().child(host);
            let view = || {
                let main = MainThreadMarker::new().unwrap();
                let windows = NSApplication::sharedApplication(main).windows();
                let mut contents = windows.iter().filter_map(|window| window.contentView());
                contents.find_map(|content| find(&content)).unwrap()
            };
            // Each step sends the next, so that a turn is between them, in which the view gets
            // to its place and follows the states. The first may come before the interface.
            let next = std::rc::Rc::new(std::cell::OnceCell::new());
            let steps = next.clone();
            let sender = ui.sender(move |step: u32| {
                let go_on = |step| {
                    let sender: Option<&nativane::Sender<u32>> = steps.get();
                    assert!(sender.unwrap().send(step).is_ok());
                };
                match step {
                    0 => go_on(1),
                    1 => {
                        check(&view(), || rating.get());
                        is_locked.set(true);
                        go_on(2);
                    }
                    _ => {
                        // SAFETY: a method of `NSAccessibility`, with its type.
                        assert!(!unsafe { msg_send![&view(), isAccessibilityEnabled] });
                        checked.set(true);
                        ui.quit();
                    }
                }
            });
            assert!(sender.send(0).is_ok());
            assert!(next.set(sender).is_ok());
        })?;
    assert!(is_checked.get());
    Ok(())
}

#[cfg(not(all(target_os = "macos", feature = "appkit")))]
fn main() {}
