//! A screen reader, with UI Automation from another process than that of the program.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationEventHandler,
    IUIAutomationEventHandler_Impl, IUIAutomationFocusChangedEventHandler,
    IUIAutomationFocusChangedEventHandler_Impl, IUIAutomationSelectionItemPattern,
    TreeScope_Children, TreeScope_Descendants, TreeScope_Subtree, UIA_CONTROLTYPE_ID,
    UIA_ClassNamePropertyId, UIA_EVENT_ID, UIA_GroupControlTypeId, UIA_ImageControlTypeId,
    UIA_PositionInSetPropertyId, UIA_RadioButtonControlTypeId,
    UIA_SelectionItem_ElementSelectedEventId, UIA_SelectionItemPatternId, UIA_SizeOfSetPropertyId,
};
use windows::core::{Ref, Result};
use windows_core::implement;

use super::{Heard, window_of};

fn automation() -> IUIAutomation {
    // SAFETY: take constants. The first says no if the thread has done it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
    }
}

/// The canvas of a program, by the class of its window.
fn canvas(own: &IUIAutomation, process: u32) -> Option<IUIAutomationElement> {
    let class = VARIANT::from("NativaneCanvas");
    // SAFETY: the calls take what lives until they return.
    unsafe {
        let window = own.ElementFromHandle(window_of(process)?).ok()?;
        let is_canvas = own.CreatePropertyCondition(UIA_ClassNamePropertyId, &class);
        window
            .FindFirst(TreeScope_Descendants, &is_canvas.ok()?)
            .ok()
    }
}

/// The parts, as far as they have the canvas of this name around them.
fn parts(own: &IUIAutomation, process: u32, name: &str) -> Vec<IUIAutomationElement> {
    // SAFETY: as above.
    let found = unsafe {
        canvas(own, process)
            .filter(|canvas| canvas.CurrentName().is_ok_and(|found| found == *name))
            .and_then(|canvas| {
                let all = own.ControlViewCondition().ok()?;
                let all = canvas.FindAll(TreeScope_Children, &all).ok()?;
                let count = all.Length().ok()?;
                (0..count).map(|at| all.GetElement(at).ok()).collect()
            })
    };
    found.unwrap_or_default()
}

fn role(of: &IUIAutomationElement) -> Result<String> {
    // SAFETY: takes nothing.
    let kind: UIA_CONTROLTYPE_ID = unsafe { of.CurrentControlType() }?;
    #[allow(non_upper_case_globals)]
    Ok(match kind {
        UIA_GroupControlTypeId => "radio group".into(),
        UIA_RadioButtonControlTypeId => "radio".into(),
        UIA_ImageControlTypeId => "image".into(),
        other => format!("{}", other.0),
    })
}

fn choice(of: &IUIAutomationElement) -> Result<IUIAutomationSelectionItemPattern> {
    // SAFETY: the interface is that of the pattern.
    unsafe { of.GetCurrentPatternAs(UIA_SelectionItemPatternId) }
}

fn heard(part: &IUIAutomationElement) -> Result<Heard> {
    // SAFETY: the calls take nothing.
    unsafe {
        let frame = part.CurrentBoundingRectangle()?;
        Ok(Heard {
            name: String::try_from(&part.CurrentName()?).unwrap(),
            role: role(part)?,
            is_chosen: choice(part)?.CurrentIsSelected()?.as_bool(),
            is_enabled: part.CurrentIsEnabled()?.as_bool(),
            size: [frame.right - frame.left, frame.bottom - frame.top],
        })
    }
}

pub fn parts_of(process: u32, canvas: &str) -> Vec<Heard> {
    let parts = parts(&automation(), process, canvas);
    let all: Result<_> = parts.iter().map(heard).collect();
    all.unwrap_or_default()
}

pub fn choose(process: u32, canvas: &str, place: usize) {
    let parts = parts(&automation(), process, canvas);
    // SAFETY: takes nothing.
    unsafe { choice(&parts[place]).unwrap().Select() }.unwrap();
}

/// The role and the name of the canvas and of all in it.
pub fn inside(process: u32, name: &str) -> Vec<(String, String)> {
    let own = automation();
    let mut all: Vec<_> = canvas(&own, process).into_iter().collect();
    all.extend(parts(&own, process, name));
    let words = |of: &IUIAutomationElement| {
        // SAFETY: takes nothing.
        let name = unsafe { of.CurrentName() }?;
        Ok((role(of)?, String::try_from(&name).unwrap()))
    };
    let all: Result<_> = all.iter().map(words).collect();
    all.unwrap_or_default()
}

/// The place of each part among the others, and how many there are.
pub fn places(process: u32, canvas: &str) -> Vec<[i32; 2]> {
    let number = |of: &IUIAutomationElement, what| {
        // SAFETY: takes a number.
        let number = unsafe { of.GetCurrentPropertyValue(what) }.unwrap();
        i32::try_from(&number).unwrap()
    };
    let what = [UIA_PositionInSetPropertyId, UIA_SizeOfSetPropertyId];
    let parts = parts(&automation(), process, canvas);
    parts
        .iter()
        .map(|part| what.map(|what| number(part, what)))
        .collect()
}

/// The name of what has the focus.
pub fn focused() -> String {
    // SAFETY: takes nothing.
    let name = unsafe {
        automation()
            .GetFocusedElement()
            .and_then(|of| of.CurrentName())
    };
    name.ok()
        .and_then(|name| String::try_from(&name).ok())
        .unwrap_or_default()
}

pub fn give_focus(process: u32, canvas: &str, place: usize) {
    let parts = parts(&automation(), process, canvas);
    // SAFETY: takes nothing.
    unsafe { parts[place].SetFocus() }.unwrap();
}

type Words = Arc<Mutex<Vec<String>>>;

/// Hears of each choice and each focus in a program, as long as it lives.
pub struct Listener {
    own: IUIAutomation,
    words: Words,
}

#[implement(IUIAutomationEventHandler, IUIAutomationFocusChangedEventHandler)]
struct Ear(Words);

impl Ear {
    fn hear(&self, what: &str, of: Ref<IUIAutomationElement>) -> Result<()> {
        // SAFETY: takes nothing.
        let name = unsafe { of.ok()?.CurrentName() }?;
        let name = String::try_from(&name).unwrap_or_default();
        self.0.lock().unwrap().push(format!("{what} {name}"));
        Ok(())
    }
}

impl IUIAutomationEventHandler_Impl for Ear_Impl {
    fn HandleAutomationEvent(&self, of: Ref<IUIAutomationElement>, _: UIA_EVENT_ID) -> Result<()> {
        self.hear("chosen", of)
    }
}

impl IUIAutomationFocusChangedEventHandler_Impl for Ear_Impl {
    fn HandleFocusChangedEvent(&self, of: Ref<IUIAutomationElement>) -> Result<()> {
        self.hear("focus", of)
    }
}

impl Listener {
    pub fn at(process: u32) -> Listener {
        let (own, words) = (automation(), Words::default());
        let chosen: IUIAutomationEventHandler = Ear(Arc::clone(&words)).into();
        let focus: IUIAutomationFocusChangedEventHandler = Ear(Arc::clone(&words)).into();
        // SAFETY: the calls take what lives until they return.
        unsafe {
            let window = own.ElementFromHandle(window_of(process).unwrap()).unwrap();
            let event = UIA_SelectionItem_ElementSelectedEventId;
            own.AddAutomationEventHandler(event, &window, TreeScope_Subtree, None, &chosen)
                .unwrap();
            own.AddFocusChangedEventHandler(None, &focus).unwrap();
        }
        Listener { own, words }
    }

    /// Waits until it has heard this.
    #[track_caller]
    pub fn hears(&self, word: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !self.words.lock().unwrap().iter().any(|one| one == word) {
            let all = self.words.lock().unwrap().clone();
            assert!(Instant::now() < deadline, "not {word}, but {all:?}");
            std::thread::yield_now();
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: takes nothing.
        let _ = unsafe { self.own.RemoveAllEventHandlers() };
    }
}
