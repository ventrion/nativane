//! What a screen reader gets of the canvas with UI Automation: a group with a radio button for
//! each part, or a picture where there are no parts.
//!
//! The calls of UI Automation may come on any thread. So what they read is behind a lock, and
//! what they want is a message to the window. Windows adds what it knows of the window itself.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, IAccessible, IRawElementProviderFragment,
    IRawElementProviderFragment_Impl, IRawElementProviderFragmentRoot,
    IRawElementProviderFragmentRoot_Impl, IRawElementProviderSimple,
    IRawElementProviderSimple_Impl, ISelectionItemProvider, ISelectionItemProvider_Impl,
    NavigateDirection, NavigateDirection_FirstChild, NavigateDirection_LastChild,
    NavigateDirection_NextSibling, NavigateDirection_Parent, NavigateDirection_PreviousSibling,
    ProviderOptions, ProviderOptions_ServerSideProvider, ProviderOptions_UseComThreading,
    StructureChangeType_ChildrenInvalidated, UIA_AutomationFocusChangedEventId,
    UIA_ControlTypePropertyId, UIA_E_ELEMENTNOTAVAILABLE, UIA_E_ELEMENTNOTENABLED,
    UIA_E_INVALIDOPERATION, UIA_GroupControlTypeId, UIA_HasKeyboardFocusPropertyId,
    UIA_ImageControlTypeId, UIA_IsContentElementPropertyId, UIA_IsControlElementPropertyId,
    UIA_IsEnabledPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_NamePropertyId, UIA_PATTERN_ID,
    UIA_PROPERTY_ID, UIA_PositionInSetPropertyId, UIA_RadioButtonControlTypeId,
    UIA_SelectionItem_ElementSelectedEventId, UIA_SelectionItemPatternId, UIA_SizeOfSetPropertyId,
    UiaAppendRuntimeId, UiaClientsAreListening, UiaHostProviderFromHwnd, UiaRaiseAutomationEvent,
    UiaRaiseAutomationPropertyChangedEvent, UiaRaiseStructureChangedEvent, UiaRect,
    UiaReturnRawElementProvider, UiaRootObjectId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{GA_PARENT, GetAncestor, OBJID_CLIENT};
use windows::core::{BOOL, Error, HRESULT, IUnknown, Interface, Result};
use windows_core::implement;

use super::{CHOOSE, FOCUS, on_screen, send};
use crate::library::Part;

#[derive(Default)]
pub struct Reader(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// The window, as a number, since a handle belongs to no thread.
    window: isize,
    scale: f64,
    parts: Vec<Known>,
    /// The numbers of the chosen part and of the one with the focus.
    chosen: Option<i32>,
    focus: Option<i32>,
    /// The last number that a part has got.
    last: i32,
    /// What screen readers have not been told of yet.
    untold: Untold,
}

/// A part. While a drawing after the other has its name, it has the same number.
struct Known {
    id: i32,
    name: String,
    text: String,
    frame: [f64; 4],
}

#[derive(Default)]
struct Untold {
    parts: bool,
    chosen: bool,
    focus: bool,
    enabled: bool,
}

/// What is behind a lock is always whole.
fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    fn window(&self) -> HWND {
        HWND(self.window as *mut _)
    }

    fn is_enabled(&self) -> bool {
        // SAFETY: takes a handle, valid or not.
        unsafe { IsWindowEnabled(self.window()) }.as_bool()
    }
}

impl Reader {
    pub fn set_window(&self, window: HWND) {
        let mut state = lock(&self.0);
        (state.window, state.scale) = (window.0 as isize, 1.0);
    }

    pub fn set_scale(&self, scale: f64) {
        lock(&self.0).scale = scale;
    }

    /// Takes what there is now, and returns whether [`tell`](Self::tell) has something to say.
    pub fn take(
        &self,
        parts: &[Part],
        chosen: Option<usize>,
        focus: Option<usize>,
        are_others: bool,
    ) -> bool {
        let mut guard = lock(&self.0);
        let state = &mut *guard;
        if are_others {
            let before = std::mem::take(&mut state.parts);
            let ids: std::collections::HashMap<_, _> = before
                .into_iter()
                .map(|part| (part.name, part.id))
                .collect();
            for part in parts {
                let id = ids.get(&part.name).copied().unwrap_or_else(|| {
                    state.last += 1;
                    state.last
                });
                state.parts.push(Known {
                    id,
                    name: part.name.clone(),
                    text: String::new(),
                    frame: [0.0; 4],
                });
            }
            state.untold.parts = true;
        }
        for (known, part) in state.parts.iter_mut().zip(parts) {
            if known.text != part.text {
                part.text.clone_into(&mut known.text);
            }
            known.frame = [part.x, part.y, part.width, part.height];
        }
        let id = |place: Option<usize>| Some(state.parts.get(place?)?.id);
        let (chosen, focus) = (id(chosen), id(focus));
        state.untold.chosen |= chosen != state.chosen && chosen.is_some();
        state.untold.focus |= focus != state.focus && focus.is_some();
        (state.chosen, state.focus) = (chosen, focus);
        let untold = &state.untold;
        untold.parts || untold.chosen || untold.focus
    }

    pub fn enabled_changed(&self) {
        lock(&self.0).untold.enabled = true;
    }

    pub fn name_of(&self, id: i32) -> Option<String> {
        let state = lock(&self.0);
        let part = state.parts.iter().find(|part| part.id == id);
        part.map(|part| part.name.clone())
    }

    fn root(&self) -> IRawElementProviderSimple {
        Root(Arc::downgrade(&self.0)).into()
    }

    /// Tells of what has changed. It may be asked back at once.
    pub fn tell(&self) {
        let (untold, chosen, focus, ids, is_enabled) = {
            let mut state = lock(&self.0);
            let ids: Vec<i32> = state.parts.iter().map(|part| part.id).collect();
            let untold = std::mem::take(&mut state.untold);
            (untold, state.chosen, state.focus, ids, state.is_enabled())
        };
        // SAFETY: takes nothing.
        if !unsafe { UiaClientsAreListening() }.as_bool() {
            return;
        }
        let part =
            |id: i32| -> IRawElementProviderSimple { Place(Arc::downgrade(&self.0), id).into() };
        // SAFETY: the calls take providers and values that live until they return.
        unsafe {
            if untold.parts {
                let (what, none) = (StructureChangeType_ChildrenInvalidated, &mut 0);
                let _ = UiaRaiseStructureChangedEvent(&self.root(), what, none, 0);
            }
            if untold.enabled {
                let now = VARIANT::from(is_enabled);
                let before = VARIANT::from(!is_enabled);
                for id in ids {
                    let property = UIA_IsEnabledPropertyId;
                    let _ =
                        UiaRaiseAutomationPropertyChangedEvent(&part(id), property, &before, &now);
                }
            }
            if let Some(id) = chosen.filter(|_| untold.chosen) {
                let event = UIA_SelectionItem_ElementSelectedEventId;
                let _ = UiaRaiseAutomationEvent(&part(id), event);
            }
            if let Some(id) = focus.filter(|_| untold.focus) {
                let _ = UiaRaiseAutomationEvent(&part(id), UIA_AutomationFocusChangedEventId);
            }
        }
    }

    /// The answer to `WM_GETOBJECT`, if it is a question of UI Automation.
    pub fn answer(&self, wparam: WPARAM, lparam: LPARAM) -> Option<isize> {
        // Only the lower half counts, by the documentation.
        if lparam.0 as i32 != UiaRootObjectId {
            return None;
        }
        let window = lock(&self.0).window();
        // SAFETY: with what the window was sent.
        Some(unsafe { UiaReturnRawElementProvider(window, wparam, lparam, &self.root()) }.0)
    }

    /// Has UI Automation let go of the window, which goes.
    pub fn end(&self) {
        let window = lock(&self.0).window();
        // SAFETY: takes a handle and no provider, which is the way to say this.
        unsafe { UiaReturnRawElementProvider(window, WPARAM(0), LPARAM(0), None) };
    }
}

/// An error of UI Automation, whose numbers are not those of `HRESULT`.
fn refused(code: u32) -> Error {
    Error::from_hresult(HRESULT(code as i32))
}

/// None, which is no failure.
fn none<T>() -> Result<T> {
    Err(Error::empty())
}

type Shared = Weak<Mutex<State>>;

fn state_of(state: &Shared) -> Result<Arc<Mutex<State>>> {
    let state = state.upgrade();
    state.ok_or_else(|| refused(UIA_E_ELEMENTNOTAVAILABLE))
}

/// The name for people is that of the widget around the canvas, as an application names the
/// node and not the widget in it.
fn name_around(window: HWND) -> Option<String> {
    let mut found = std::ptr::null_mut();
    // SAFETY: the calls take a handle, valid or not. The first writes an interface of the type
    // that it is asked for, which is ours to let go.
    unsafe {
        let around = GetAncestor(window, GA_PARENT);
        let what = OBJID_CLIENT.0 as u32;
        AccessibleObjectFromWindow(around, what, &IAccessible::IID, &mut found).ok()?;
        let around = IAccessible::from_raw(found);
        let name = around.get_accName(&VARIANT::from(0_i32)).ok()?;
        String::try_from(&name).ok().filter(|name| !name.is_empty())
    }
}

const OPTIONS: ProviderOptions =
    ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);

/// The canvas.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
struct Root(Shared);

/// The part with this number.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    ISelectionItemProvider
)]
struct Place(Shared, i32);

fn place(state: &Shared, id: i32) -> IRawElementProviderFragment {
    Place(state.clone(), id).into()
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let state = state_of(&self.0)?;
        let (window, has_parts) = {
            let state = lock(&state);
            (state.window(), !state.parts.is_empty())
        };
        #[allow(non_upper_case_globals)]
        Ok(match property {
            UIA_ControlTypePropertyId if has_parts => VARIANT::from(UIA_GroupControlTypeId.0),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_ImageControlTypeId.0),
            UIA_NamePropertyId => {
                name_around(window).map_or_else(VARIANT::default, |name| VARIANT::from(&*name))
            }
            // A part has it.
            UIA_IsKeyboardFocusablePropertyId | UIA_HasKeyboardFocusPropertyId => {
                VARIANT::from(false)
            }
            // A picture without a name is decoration, which screen readers pass over.
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => {
                VARIANT::from(has_parts || name_around(window).is_some())
            }
            // Windows answers the others, or they have their default.
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let window = lock(&*state_of(&self.0)?).window();
        // SAFETY: takes a handle, valid or not.
        unsafe { UiaHostProviderFromHwnd(window) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let state = state_of(&self.0)?;
        let state = lock(&state);
        #[allow(non_upper_case_globals)]
        let part = match to {
            NavigateDirection_FirstChild => state.parts.first(),
            NavigateDirection_LastChild => state.parts.last(),
            // Windows knows what is around and beside it.
            _ => None,
        };
        part.map_or_else(none, |part| Ok(place(&self.0, part.id)))
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // That of the window.
        Ok(std::ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        // As above.
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(self.0.clone()).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let state = state_of(&self.0)?;
        let state = lock(&state);
        let mut at = POINT {
            x: x as i32,
            y: y as i32,
        };
        // SAFETY: writes into `at`, and takes a handle, valid or not.
        let _ = unsafe { ScreenToClient(state.window(), &mut at) };
        let [x, y] = [at.x, at.y].map(|pixels| f64::from(pixels) / state.scale);
        let is_there = |part: &&Known| {
            let [left, top, width, height] = part.frame;
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        };
        let part = state.parts.iter().rev().find(is_there);
        // None is the canvas itself.
        part.map_or_else(none, |part| Ok(place(&self.0, part.id)))
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let focus = lock(&*state_of(&self.0)?).focus;
        focus.map_or_else(none, |id| Ok(place(&self.0, id)))
    }
}

impl Place_Impl {
    /// What is so for the part, with its place among the others, while there is one.
    fn read<T>(&self, read: impl FnOnce(&State, usize, &Known) -> T) -> Result<T> {
        let state = state_of(&self.0)?;
        let state = lock(&state);
        let mut parts = state.parts.iter().enumerate();
        let part = parts.find(|(_, part)| part.id == self.1);
        let (at, part) = part.ok_or_else(|| refused(UIA_E_ELEMENTNOTAVAILABLE))?;
        Ok(read(&state, at, part))
    }

    /// Has the window do something with the part.
    fn ask(&self, what: u32) -> Result<()> {
        let (window, is_enabled) = self.read(|state, _, _| (state.window, state.is_enabled()))?;
        if !is_enabled {
            return Err(refused(UIA_E_ELEMENTNOTENABLED));
        }
        // Nothing is held, as the window asks for it.
        match send(HWND(window as *mut _), what, self.1 as usize, 0).0 {
            1 => Ok(()),
            _ => Err(refused(UIA_E_ELEMENTNOTAVAILABLE)),
        }
    }
}

impl IRawElementProviderSimple_Impl for Place_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_SelectionItemPatternId {
            return Ok(ISelectionItemProvider::from(Place(self.0.clone(), self.1)).into());
        }
        none()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let number = |number: usize| VARIANT::from(i32::try_from(number).unwrap_or(i32::MAX));
        #[allow(non_upper_case_globals)]
        self.read(|state, at, part| match property {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_RadioButtonControlTypeId.0),
            UIA_NamePropertyId => VARIANT::from(&*part.text),
            UIA_PositionInSetPropertyId => number(at + 1),
            UIA_SizeOfSetPropertyId => number(state.parts.len()),
            UIA_IsEnabledPropertyId => VARIANT::from(state.is_enabled()),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(state.focus == Some(part.id)),
            UIA_IsKeyboardFocusablePropertyId
            | UIA_IsControlElementPropertyId
            | UIA_IsContentElementPropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for Place_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if to == NavigateDirection_Parent {
            return Ok(Root(self.0.clone()).into());
        }
        let beside = self.read(|state, at, _| {
            #[allow(non_upper_case_globals)]
            let at = match to {
                NavigateDirection_NextSibling => at.checked_add(1),
                NavigateDirection_PreviousSibling => at.checked_sub(1),
                _ => None,
            };
            Some(state.parts.get(at?)?.id)
        })?;
        beside.map_or_else(none, |id| Ok(place(&self.0, id)))
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // Within the window, whose own number goes before.
        let id = [UiaAppendRuntimeId as i32, self.1];
        // SAFETY: the list has room for two numbers, which the calls copy. Whoever asks frees
        // it.
        unsafe {
            let list = SafeArrayCreateVector(VT_I4, 0, 2);
            for (at, number) in (0_i32..).zip(&id) {
                SafeArrayPutElement(list, &at, (&raw const *number).cast())?;
            }
            Ok(list)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.read(|state, _, part| {
            let origin = on_screen(state.window(), 0, 0);
            let [left, top, width, height] = part.frame.map(|length| length * state.scale);
            UiaRect {
                left: f64::from(origin.x) + left,
                top: f64::from(origin.y) + top,
                width,
                height,
            }
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        self.ask(FOCUS)
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(self.0.clone()).into())
    }
}

impl ISelectionItemProvider_Impl for Place_Impl {
    fn Select(&self) -> Result<()> {
        self.ask(CHOOSE)
    }

    fn AddToSelection(&self) -> Result<()> {
        // There is one at most.
        match self.read(|state, _, _| state.chosen.is_none())? {
            true => self.ask(CHOOSE),
            false => Err(refused(UIA_E_INVALIDOPERATION)),
        }
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(refused(UIA_E_INVALIDOPERATION))
    }

    fn IsSelected(&self) -> Result<BOOL> {
        self.read(|state, _, part| (state.chosen == Some(part.id)).into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        // As with the radio buttons of Windows.
        none()
    }
}
