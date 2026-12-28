//! What a screen reader is told of a control beyond its text.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Accessibility::NotifyWinEvent;
use windows::Win32::UI::Accessibility::{
    CAccPropServices, FullDescription_Property_GUID, IAccPropServices, PROPID_ACC_DESCRIPTION,
    PROPID_ACC_NAME, PROPID_ACC_VALUE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_VALUECHANGE, OBJID_CLIENT, OBJID_WINDOW,
};
use windows::core::{GUID, PCWSTR};

use super::wide;

/// Windows names a control by its text. This gives it another name, or a
/// description, with Dynamic Annotation, which UI Automation reads too.
pub(crate) struct Names {
    services: Option<IAccPropServices>,
    /// The last, as it ends what the services need.
    _com: Com,
}

/// COM on this thread, for as long as this lives.
struct Com(bool);

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: goes with the successful call in `Names::new`, on the same
            // thread, as nothing that has this can go to another.
            unsafe { CoUninitialize() };
        }
    }
}

impl Names {
    /// Without the services, controls have the names that Windows gives them.
    pub fn new() -> Names {
        // SAFETY: takes a constant. It fails if the application has started COM in
        // another way on this thread, with which the services work as well.
        let com = Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok());
        // SAFETY: the class is that of the interface.
        let services =
            unsafe { CoCreateInstance(&CAccPropServices, None, CLSCTX_INPROC_SERVER) }.ok();
        Names {
            services,
            _com: com,
        }
    }

    /// Sets the name and the description. An empty one is that of Windows.
    pub fn set(&self, window: HWND, name: &str, description: &str) {
        self.set_one(window, &[PROPID_ACC_NAME], name);
        let description_properties = [PROPID_ACC_DESCRIPTION, FullDescription_Property_GUID];
        self.set_one(window, &description_properties, description);
    }

    /// Sets the value that is read out, which of a trackbar is its position,
    /// and says that it has changed.
    pub fn set_value(&self, window: HWND, value: &str) {
        self.set_one(window, &[PROPID_ACC_VALUE], value);
        // SAFETY: takes a handle, valid or not, and numbers.
        unsafe {
            NotifyWinEvent(
                EVENT_OBJECT_VALUECHANGE,
                window,
                OBJID_CLIENT.0,
                CHILDID_SELF as i32,
            );
        }
    }

    fn set_one(&self, window: HWND, properties: &[GUID], text: &str) {
        let Some(services) = &self.services else {
            return;
        };
        let text = (!text.is_empty()).then(|| wide(text));
        // A Window is asked for as the one, a control as the other.
        for object in [OBJID_CLIENT, OBJID_WINDOW] {
            let object = object.0 as u32;
            // SAFETY: the text ends with a zero and lives until the call returns.
            // Windows refuses a handle that is none.
            unsafe {
                match &text {
                    Some(text) => {
                        for property in properties {
                            let text = PCWSTR(text.as_ptr());
                            let _ = services.SetHwndPropStr(
                                window,
                                object,
                                CHILDID_SELF,
                                *property,
                                text,
                            );
                        }
                    }
                    None => {
                        let _ = services.ClearHwndProps(window, object, CHILDID_SELF, properties);
                    }
                }
            }
        }
    }
}
