//! What UI Automation is told by the backend itself, of a control that Windows
//! describes wrongly: a trackbar has whole positions, and a Slider numbers.
//!
//! A provider answers the calls of UI Automation, which may come on any thread. It
//! has no way to the backend but a message to its control, and knows only what the
//! backend has put there for it. Windows adds the rest, such as the place on the
//! screen, the focus and whether the control is enabled.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use windows::Win32::Foundation::{E_INVALIDARG, HWND, LPARAM, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IRangeValueProvider, IRangeValueProvider_Impl, IRawElementProviderSimple,
    IRawElementProviderSimple_Impl, OrientationType_Horizontal, ProviderOptions,
    ProviderOptions_ServerSideProvider, ProviderOptions_UseComThreading, UIA_ControlTypePropertyId,
    UIA_E_ELEMENTNOTAVAILABLE, UIA_E_ELEMENTNOTENABLED, UIA_FullDescriptionPropertyId,
    UIA_ImageControlTypeId, UIA_IsContentElementPropertyId, UIA_IsControlElementPropertyId,
    UIA_IsKeyboardFocusablePropertyId, UIA_NamePropertyId, UIA_OrientationPropertyId,
    UIA_PATTERN_ID, UIA_PROPERTY_ID, UIA_RangeValueMaximumPropertyId,
    UIA_RangeValueMinimumPropertyId, UIA_RangeValuePatternId, UIA_RangeValueValuePropertyId,
    UIA_SliderControlTypeId, UiaClientsAreListening, UiaHostProviderFromHwnd,
    UiaRaiseAutomationPropertyChangedEvent, UiaReturnRawElementProvider, UiaRootObjectId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{RegisterWindowMessageW, SendMessageW};
use windows::core::{BOOL, Error, HRESULT, IUnknown, Result, w};
use windows_core::{IUnknownImpl, implement};

/// The numbers of a Slider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Numbers {
    pub value: f64,
    pub minimum: f64,
    pub maximum: f64,
    /// What an arrow moves by, and what a page.
    pub arrow: f64,
    pub page: f64,
}

/// A Slider, for UI Automation. Its provider ends with it.
#[derive(Debug)]
pub(crate) struct Slider(Arc<State>);

#[derive(Debug)]
struct State {
    /// The control. A number, as a handle belongs to no thread.
    control: isize,
    numbers: Mutex<Numbers>,
    /// The name and the description.
    texts: Mutex<(String, String)>,
    /// What a tool wants the value to be, until the backend has taken it.
    wanted: Mutex<Option<f64>>,
}

/// What is behind a lock is always whole.
fn lock<T>(place: &Mutex<T>) -> MutexGuard<'_, T> {
    place.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The message that has a trackbar take the value that a tool wants.
pub(super) fn choose_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: the name is static.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Nativane.Choose")) })
}

/// Whether `WM_GETOBJECT` with this is a question of UI Automation.
pub(super) fn is_asked(lparam: LPARAM) -> bool {
    // Only the lower half counts, by the documentation.
    lparam.0 as i32 == UiaRootObjectId
}

/// Has UI Automation let go of a control that goes.
pub(super) fn forget(control: HWND) {
    // SAFETY: takes a handle and no provider, which is the way to say this.
    unsafe { UiaReturnRawElementProvider(control, WPARAM(0), LPARAM(0), None) };
}

impl Slider {
    pub fn new(control: HWND, numbers: Numbers) -> Slider {
        Slider(Arc::new(State {
            control: control.0 as isize,
            numbers: Mutex::new(numbers),
            texts: Mutex::default(),
            wanted: Mutex::default(),
        }))
    }

    pub fn set_texts(&self, name: &str, description: &str) {
        *lock(&self.0.texts) = (name.to_owned(), description.to_owned());
    }

    pub fn numbers(&self) -> Numbers {
        *lock(&self.0.numbers)
    }

    /// Takes new numbers, and returns what tells UI Automation of them. That may
    /// ask back, so it is not to be called while the backend holds anything.
    pub fn set(&self, new: Numbers) -> impl FnOnce() + use<> {
        let old = std::mem::replace(&mut *lock(&self.0.numbers), new);
        let provider = self.provider();
        move || {
            // SAFETY: takes nothing.
            if !unsafe { UiaClientsAreListening() }.as_bool() {
                return;
            }
            for (property, old, new) in [
                (UIA_RangeValueMinimumPropertyId, old.minimum, new.minimum),
                (UIA_RangeValueMaximumPropertyId, old.maximum, new.maximum),
                (UIA_RangeValueValuePropertyId, old.value, new.value),
            ] {
                #[allow(clippy::float_cmp)]
                if old != new {
                    let (old, new) = (VARIANT::from(old), VARIANT::from(new));
                    // SAFETY: all live until the call returns.
                    let _ = unsafe {
                        UiaRaiseAutomationPropertyChangedEvent(&provider, property, &old, &new)
                    };
                }
            }
        }
    }

    /// The value that a tool wants, once.
    pub fn take_wanted(&self) -> Option<f64> {
        lock(&self.0.wanted).take()
    }

    pub fn provider(&self) -> IRawElementProviderSimple {
        SliderProvider(Arc::downgrade(&self.0)).into()
    }
}

/// The answer to a control's `WM_GETOBJECT`, see [`is_asked`]. It is not to be called
/// while the backend holds anything.
pub(super) fn answer(
    provider: &IRawElementProviderSimple,
    control: HWND,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    // SAFETY: with what the control was sent.
    unsafe { UiaReturnRawElementProvider(control, wparam, lparam, provider).0 }
}

/// Tells UI Automation which of the name and the description of a control is not
/// what it was. That may ask back.
pub(super) fn tell_texts(
    provider: &IRawElementProviderSimple,
    before: &(String, String),
    now: (&str, &str),
) {
    // SAFETY: takes nothing.
    if !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    for (property, old, new) in [
        (UIA_NamePropertyId, &before.0, now.0),
        (UIA_FullDescriptionPropertyId, &before.1, now.1),
    ] {
        if old != new {
            let (old, new) = (text(old), text(new));
            // SAFETY: all live until the call returns.
            let _ =
                unsafe { UiaRaiseAutomationPropertyChangedEvent(provider, property, &old, &new) };
        }
    }
}

/// An Image, for UI Automation. Its provider ends with it.
#[derive(Debug)]
pub(crate) struct Image(Arc<Drawn>);

/// What is drawn by the backend, and nothing for Windows.
#[derive(Debug)]
struct Drawn {
    control: isize,
    /// The name and the description.
    texts: Mutex<(String, String)>,
}

impl Image {
    pub fn new(control: HWND) -> Image {
        Image(Arc::new(Drawn {
            control: control.0 as isize,
            texts: Mutex::default(),
        }))
    }

    pub fn set_texts(&self, name: &str, description: &str) {
        *lock(&self.0.texts) = (name.to_owned(), description.to_owned());
    }

    pub fn provider(&self) -> IRawElementProviderSimple {
        ImageProvider(Arc::downgrade(&self.0)).into()
    }
}

#[implement(IRawElementProviderSimple)]
struct ImageProvider(Weak<Drawn>);

impl ImageProvider {
    fn image(&self) -> Result<Arc<Drawn>> {
        let image = self.0.upgrade();
        image.ok_or_else(|| refused(UIA_E_ELEMENTNOTAVAILABLE))
    }
}

/// A text for UI Automation, which has none for an empty one.
fn text(text: &str) -> VARIANT {
    if text.is_empty() {
        VARIANT::default()
    } else {
        VARIANT::from(text)
    }
}

impl IRawElementProviderSimple_Impl for ImageProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        // None, which is no failure.
        Err(Error::empty())
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let image = self.image()?;
        let (name, description) = &*lock(&image.texts);
        #[allow(non_upper_case_globals)]
        Ok(match property {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_ImageControlTypeId.0),
            UIA_NamePropertyId => text(name),
            UIA_FullDescriptionPropertyId => text(description),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(false),
            // Without a name it is decoration, which screen readers pass over.
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => {
                VARIANT::from(!name.is_empty())
            }
            // Windows answers the others, or they have their default.
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let control = HWND(self.image()?.control as *mut _);
        // SAFETY: takes a handle, valid or not.
        unsafe { UiaHostProviderFromHwnd(control) }
    }
}

#[implement(IRawElementProviderSimple, IRangeValueProvider)]
struct SliderProvider(Weak<State>);

/// An error of UI Automation, whose numbers are not those of `HRESULT`.
fn refused(code: u32) -> Error {
    Error::from_hresult(HRESULT(code as i32))
}

impl SliderProvider {
    fn state(&self) -> Result<Arc<State>> {
        let state = self.0.upgrade();
        state.ok_or_else(|| refused(UIA_E_ELEMENTNOTAVAILABLE))
    }

    fn numbers(&self) -> Result<Numbers> {
        Ok(*lock(&self.state()?.numbers))
    }
}

impl State {
    fn control(&self) -> HWND {
        HWND(self.control as *mut _)
    }
}

impl IRawElementProviderSimple_Impl for SliderProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        // On the thread of the control where that is one for COM.
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_RangeValuePatternId {
            Ok(self.to_interface::<IRangeValueProvider>().into())
        } else {
            // None, which is no failure.
            Err(Error::empty())
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let state = self.state()?;
        #[allow(non_upper_case_globals)]
        Ok(match property {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_SliderControlTypeId.0),
            UIA_NamePropertyId => text(&lock(&state.texts).0),
            UIA_FullDescriptionPropertyId => text(&lock(&state.texts).1),
            UIA_OrientationPropertyId => VARIANT::from(OrientationType_Horizontal.0),
            UIA_IsKeyboardFocusablePropertyId
            | UIA_IsControlElementPropertyId
            | UIA_IsContentElementPropertyId => VARIANT::from(true),
            // Windows answers the others, or they have their default.
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: takes a handle, valid or not.
        unsafe { UiaHostProviderFromHwnd(self.state()?.control()) }
    }
}

impl IRangeValueProvider_Impl for SliderProvider_Impl {
    fn SetValue(&self, value: f64) -> Result<()> {
        let state = self.state()?;
        // SAFETY: takes a handle, valid or not.
        if !unsafe { IsWindowEnabled(state.control()) }.as_bool() {
            return Err(refused(UIA_E_ELEMENTNOTENABLED));
        }
        *lock(&state.wanted) = Some(value);
        // SAFETY: the message has no pointers.
        let answer = unsafe { SendMessageW(state.control(), choose_message(), None, None) };
        if answer.0 == 0 {
            return Err(E_INVALIDARG.into());
        }
        Ok(())
    }

    fn Value(&self) -> Result<f64> {
        Ok(self.numbers()?.value)
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        // SAFETY: takes a handle, valid or not.
        let is_enabled = unsafe { IsWindowEnabled(self.state()?.control()) };
        Ok(BOOL::from(!is_enabled.as_bool()))
    }

    fn Maximum(&self) -> Result<f64> {
        Ok(self.numbers()?.maximum)
    }

    fn Minimum(&self) -> Result<f64> {
        Ok(self.numbers()?.minimum)
    }

    fn LargeChange(&self) -> Result<f64> {
        Ok(self.numbers()?.page)
    }

    fn SmallChange(&self) -> Result<f64> {
        Ok(self.numbers()?.arrow)
    }
}
