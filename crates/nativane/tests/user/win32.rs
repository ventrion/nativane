//! A screen reader on Windows, which asks the program with UI Automation.
#![allow(unsafe_code)]

use nativane::win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use nativane::win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationRangeValuePattern,
    UIA_RangeValuePatternId, UIA_SliderControlTypeId,
};
use nativane::win32::windows::core::Interface;

use super::Heard;

/// It needs nothing for that.
pub const LISTENS: [(&str, &str); 0] = [];

/// The control, if it has this name.
fn find(process: u32, name: &str) -> Option<IUIAutomationElement> {
    // SAFETY: the handle is that of a window or of none, which is an error, and the
    // interfaces stay on this thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let control = automation.ElementFromHandle(super::control(process)).ok()?;
        let found = control.CurrentName().ok()?;
        (String::from_utf16_lossy(&found) == name).then_some(control)
    }
}

fn range(control: &IUIAutomationElement) -> IUIAutomationRangeValuePattern {
    // SAFETY: asks for an interface that sliders have.
    let pattern = unsafe { control.GetCurrentPattern(UIA_RangeValuePatternId) };
    pattern.unwrap().cast().unwrap()
}

pub fn hears(process: u32, name: &str) -> Option<Heard> {
    let Some(control) = find(process, name) else {
        return Some(Heard {
            is_slider: false,
            value: f64::NAN,
            is_enabled: false,
        });
    };
    // SAFETY: asks for numbers.
    unsafe {
        Some(Heard {
            is_slider: control.CurrentControlType().unwrap() == UIA_SliderControlTypeId,
            value: range(&control).CurrentValue().unwrap(),
            is_enabled: control.CurrentIsEnabled().unwrap().as_bool(),
        })
    }
}

/// Has the program take this value, as a screen reader sets it.
pub fn says(process: u32, name: &str, value: f64) -> bool {
    let control = find(process, name).unwrap();
    // SAFETY: takes a number.
    unsafe { range(&control).SetValue(value).unwrap() };
    true
}
