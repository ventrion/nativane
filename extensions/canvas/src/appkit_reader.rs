//! What a screen reader gets of the canvas of macOS: an element for each part, which has the
//! name of it and asks the view for the rest.

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibilityElement, NSAccessibilityFocusedUIElementChangedNotification,
    NSAccessibilityImageRole, NSAccessibilityLayoutChangedNotification,
    NSAccessibilityNotificationName, NSAccessibilityRadioButtonRole, NSAccessibilityRadioGroupRole,
    NSAccessibilityRole, NSAccessibilitySelectedChildrenChangedNotification,
    NSAccessibilityValueChangedNotification,
};
use objc2_foundation::{NSNumber, NSRect, NSString};

use super::{CanvasView, frame_of, paint};
use crate::library::Part;

pub struct Inner {
    /// The view may be gone, as a screen reader holds the element.
    view: Weak<CanvasView>,
    name: String,
}

define_class!(
    /// A part.
    // SAFETY: `NSAccessibilityElement` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSAccessibilityElement)]
    #[thread_kind = MainThreadOnly]
    #[name = "NativaneCanvasPart"]
    #[ivars = Inner]
    pub struct Element;

    impl Element {
        #[unsafe(method_id(accessibilityRole))]
        fn role(&self) -> Option<Retained<NSAccessibilityRole>> {
            // SAFETY: a constant of the system.
            Some(unsafe { NSAccessibilityRadioButtonRole }.into())
        }

        #[unsafe(method_id(accessibilityLabel))]
        fn label(&self) -> Option<Retained<NSString>> {
            self.part().map(|part| NSString::from_str(&part.text))
        }

        /// 1 for the chosen one, as with every radio button.
        #[unsafe(method_id(accessibilityValue))]
        fn value(&self) -> Option<Retained<AnyObject>> {
            Some(NSNumber::new_isize(self.has(CanvasView::chosen).into()).into())
        }

        #[unsafe(method(isAccessibilitySelected))]
        fn is_chosen(&self) -> bool {
            self.has(CanvasView::chosen)
        }

        #[unsafe(method(isAccessibilityEnabled))]
        fn is_enabled(&self) -> bool {
            self.view().is_some_and(|view| view.is_enabled())
        }

        #[unsafe(method(isAccessibilityFocused))]
        fn is_focused(&self) -> bool {
            self.has(|view| view.has_focus().then(|| view.ivars().focus.get()))
        }

        #[unsafe(method(setAccessibilityFocused:))]
        fn set_focused(&self, is_focused: bool) {
            if let Some(view) = self.view().filter(|_| is_focused) {
                view.focus_for_reader(&self.ivars().name);
            }
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            let view = self.view();
            view.is_some_and(|view| view.choose_for_reader(&self.ivars().name))
        }

        /// Where it is on the screen.
        #[unsafe(method(accessibilityFrame))]
        fn frame(&self) -> NSRect {
            let place = || {
                let (view, part) = (self.view()?, self.part()?);
                let place = view.convertRect_toView(paint::rect(frame_of(&part)), None);
                Some(view.window()?.convertRectToScreen(place))
            };
            place().unwrap_or(NSRect::ZERO)
        }

        #[unsafe(method_id(accessibilityParent))]
        fn parent(&self) -> Option<Retained<AnyObject>> {
            self.view().map(Into::into)
        }
    }
);

impl Element {
    pub fn new(view: &CanvasView, name: &str) -> Retained<Element> {
        let inner = Inner {
            view: Weak::new(view),
            name: name.to_owned(),
        };
        let this = Element::alloc(view.mtm()).set_ivars(inner);
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }

    pub fn name(&self) -> String {
        self.ivars().name.clone()
    }

    fn view(&self) -> Option<Retained<CanvasView>> {
        self.ivars().view.load()
    }

    fn part(&self) -> Option<Part> {
        self.view()?.part(&self.ivars().name)
    }

    /// Whether the place that the view says is that of this part.
    fn has(&self, place: impl FnOnce(&CanvasView) -> Option<usize>) -> bool {
        let view = self.view();
        view.is_some_and(|view| {
            place(&view).is_some_and(|place| view.place_of(&self.ivars().name) == Some(place))
        })
    }
}

/// Without parts it is a picture.
pub fn role(is_picture: bool) -> Retained<NSAccessibilityRole> {
    // SAFETY: constants of the system.
    let (picture, group) = unsafe { (NSAccessibilityImageRole, NSAccessibilityRadioGroupRole) };
    if is_picture { picture } else { group }.into()
}

fn tell(view: &CanvasView, element: &AnyObject, what: &NSAccessibilityNotificationName) {
    // SAFETY: the view has this method, which takes a notification and who it is about.
    let () = unsafe { msg_send![view, nativanePost: what, from: element] };
}

/// Another part is chosen, or none.
pub fn tell_choice(view: &CanvasView, element: Option<Retained<Element>>) {
    if let Some(element) = element {
        // SAFETY: a constant of the system.
        let what = unsafe { NSAccessibilityValueChangedNotification };
        tell(view, &element, what);
    }
    // SAFETY: as above.
    let children = unsafe { NSAccessibilitySelectedChildrenChangedNotification };
    tell(view, view, children);
}

pub fn tell_focus(view: &CanvasView, element: &Element) {
    // SAFETY: a constant of the system.
    let focus = unsafe { NSAccessibilityFocusedUIElementChangedNotification };
    tell(view, element, focus);
}

/// There are other parts.
pub fn tell_others(view: &CanvasView) {
    // SAFETY: a constant of the system.
    tell(view, view, unsafe {
        NSAccessibilityLayoutChangedNotification
    });
}
