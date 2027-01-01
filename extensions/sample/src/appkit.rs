//! The controls of macOS: a button, a label and another button in a stack.

// To define a class of Objective-C, and to have a button call it, is `unsafe`.
#![allow(unsafe_code)]

use std::cell::OnceCell;
use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSButton, NSStackView, NSTextAlignment, NSTextField, NSView};
use objc2_foundation::{NSArray, NSObject, NSString};

use crate::library::Error;

pub type Widget = Retained<NSView>;

pub struct View {
    all: Retained<NSStackView>,
    buttons: [Retained<NSButton>; 2],
    number: Retained<NSTextField>,
    /// The buttons do not keep it.
    target: Retained<Target>,
}

define_class!(
    // SAFETY: a subclass of NSObject has no rules to keep, and it has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = OnceCell<Box<dyn Fn(f64)>>]
    struct Target;

    impl Target {
        // SAFETY: the signature is that of an action, whose sender is a button here or nil.
        #[unsafe(method(step:))]
        fn step(&self, button: Option<&NSButton>) {
            if let Some(step) = self.ivars().get() {
                step(button.map_or(0.0, |button| button.tag() as f64));
            }
        }
    }
);

impl View {
    pub fn new() -> Result<View, Error> {
        let main = MainThreadMarker::new()
            .ok_or_else(|| Error::Platform("views are for the main thread only".into()))?;
        let target = Target::alloc(main).set_ivars(OnceCell::new());
        // SAFETY: `init` of NSObject takes nothing.
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        let buttons = [("Less", -1), ("More", 1)].map(|(title, by)| {
            let title = NSString::from_str(title);
            // SAFETY: the target has this action.
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &title,
                    Some(&target),
                    Some(sel!(step:)),
                    main,
                )
            };
            button.setTag(by);
            button
        });
        let number = NSTextField::labelWithString(&NSString::new(), main);
        number.setAlignment(NSTextAlignment::Center);
        // So that it does not change its size with each number.
        let width = number.widthAnchor().constraintEqualToConstant(40.0);
        width.setActive(true);
        let views: [&NSView; 3] = [&buttons[0], &number, &buttons[1]];
        let all = NSStackView::stackViewWithViews(&NSArray::from_slice(&views), main);
        all.setSpacing(6.0);
        Ok(View {
            all,
            buttons,
            number,
            target,
        })
    }

    /// What a click on a button calls.
    pub fn connect(&self, step: impl Fn(f64) + 'static) {
        self.target.ivars().get_or_init(|| Box::new(step));
    }

    /// Calls that with 0 from the loop.
    pub fn later(&self) {
        let nobody = None::<&AnyObject>;
        // SAFETY: the target has this method, which takes nil too.
        let () = unsafe {
            msg_send![&*self.target, performSelector: sel!(step:), withObject: nobody, afterDelay: 0.0]
        };
    }

    pub fn widget(&self) -> Widget {
        Retained::into_super(self.all.clone())
    }

    pub fn address(&self) -> *mut c_void {
        Retained::as_ptr(&self.all).cast_mut().cast()
    }

    pub fn show(&self, number: &str) {
        self.number.setStringValue(&NSString::from_str(number));
    }

    /// Where the buttons are: x, y, width and height. AppKit counts from the bottom.
    pub fn frames(&self) -> [[f64; 4]; 2] {
        let height = self.all.bounds().size.height;
        self.buttons.each_ref().map(|button| {
            // Without the space for the shadow.
            let frame = button.alignmentRectForFrame(button.frame());
            let (place, size) = (frame.origin, frame.size);
            [
                place.x,
                height - place.y - size.height,
                size.width,
                size.height,
            ]
        })
    }

    pub fn click(&self, button: usize) {
        // SAFETY: nil is a sender that an action has to expect.
        unsafe { self.buttons[button].performClick(None) };
    }
}
