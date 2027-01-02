//! What a screen reader is told of a control beyond its text.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Write;
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CAccPropServices, FullDescription_Property_GUID, HeadingLevel_None, HeadingLevel_Property_GUID,
    IAccPropServices, IsDialog_Property_GUID, PROPID_ACC_DESCRIPTION, PROPID_ACC_NAME,
    PROPID_ACC_ROLE, PROPID_ACC_STATE, PROPID_ACC_VALUE, PositionInSet_Property_GUID,
    ROLE_SYSTEM_BORDER, ROLE_SYSTEM_DIALOG, ROLE_SYSTEM_GRAPHIC, ROLE_SYSTEM_GROUPING,
    ROLE_SYSTEM_LIST, ROLE_SYSTEM_PROPERTYPAGE, ROLE_SYSTEM_ROW, SizeOfSet_Property_GUID,
};
use windows::Win32::UI::Accessibility::{
    ControlType_Property_GUID, IRawElementProviderSimple, NotifyWinEvent, UIA_ListItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    self as wm, CHILDID_SELF, EVENT_OBJECT_DESCRIPTIONCHANGE, EVENT_OBJECT_NAMECHANGE,
    EVENT_OBJECT_VALUECHANGE, OBJID_CLIENT, OBJID_WINDOW,
};
use windows::core::{Error, GUID, PCWSTR, Result, w};

use super::automation::{self, Image, Numbers, Slider};
use super::{MenuHandle, wide};

/// Windows names a control by its text. This gives it another name, or a
/// description, with Dynamic Annotation, which UI Automation reads too.
pub(crate) struct Names {
    services: Option<IAccPropServices>,
    /// The Sliders by their handles, for UI Automation.
    sliders: RefCell<HashMap<isize, Slider>>,
    /// The Images, in the same way.
    images: RefCell<HashMap<isize, Image>>,
    /// The names and descriptions that are annotated, by the window and what is in it.
    /// One of which neither is has no entry.
    said: RefCell<HashMap<(isize, u32), Texts>>,
    /// Whether it has been said that a name was not taken.
    has_told: Cell<bool>,
    /// The last, as it ends what the services need.
    _com: Com,
}

/// A name and a description.
type Texts = (String, String);

/// Says that something of a control, or of what is in it, has changed. Windows says so
/// itself when the text of a window changes, but not when an annotation does.
fn notify(window: HWND, event: u32, child: u32) {
    // SAFETY: takes a handle, valid or not, and numbers.
    unsafe { NotifyWinEvent(event, window, OBJID_CLIENT.0, child as i32) };
}

/// The state of a control that is disabled, for which the crate has no name.
const UNAVAILABLE: i32 = 1;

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

/// Services for this thread, which has COM.
fn services() -> Result<IAccPropServices> {
    // SAFETY: the class is that of the interface.
    unsafe { CoCreateInstance(&CAccPropServices, None, CLSCTX_INPROC_SERVER) }
}

/// To be called before the entry of a menu gets a name. Windows keeps these names with a
/// hidden window, which belongs to the thread that has named the first entry in the process.
/// When that thread ends, the names of all menus are gone, and new ones can be taken without an
/// error and lost (ADR 0017). So a thread that stays for as long as the process names the first
/// one. The annotations of windows are kept with each window, and need none of this.
fn keep_names_of_menus() -> Result<()> {
    static IS_KEPT: Mutex<bool> = Mutex::new(false);
    let mut is_kept = IS_KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if *is_kept {
        return Ok(());
    }
    let (tell, told) = channel();
    let keep = move || {
        // SAFETY: takes a constant. The thread never ends, so nothing goes with this.
        let named = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .and_then(|()| name_first());
        let is_named = named.is_ok();
        let _ = tell.send(named);
        if is_named {
            stay();
        }
    };
    std::thread::Builder::new()
        .name("nativane-menu-names".into())
        .spawn(keep)?;
    told.recv().unwrap_or_else(|_| Err(E_FAIL.into()))?;
    *is_kept = true;
    Ok(())
}

/// Names the entry of a menu that nobody sees, and that stays.
fn name_first() -> Result<()> {
    let services = services()?;
    // SAFETY: the texts are static. The menu is not destroyed.
    unsafe {
        let menu = wm::CreatePopupMenu()?;
        wm::AppendMenuW(menu, wm::MF_STRING, 1, w!("Nativane"))?;
        services.SetHmenuPropStr(menu, 1, PROPID_ACC_NAME, w!("Nativane"))
    }
}

/// Hands out the messages of this thread, for the window of the names, without an end.
fn stay() {
    let mut message = wm::MSG::default();
    // SAFETY: the message is there for the call to write into, and then as Windows gave it.
    unsafe {
        while wm::GetMessageW(&mut message, None, 0, 0).0 > 0 {
            wm::DispatchMessageW(&message);
        }
    }
}

impl Names {
    /// Without the services, controls have the names that Windows gives them.
    pub fn new() -> Names {
        // SAFETY: takes a constant. It fails if the application has started COM in
        // another way on this thread, with which the services work as well.
        let com = Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok());
        let services = services();
        let error = services.as_ref().err().cloned();
        let names = Names {
            services: services.ok(),
            sliders: RefCell::default(),
            images: RefCell::default(),
            said: RefCell::default(),
            has_told: Cell::new(false),
            _com: com,
        };
        if let Some(error) = error {
            names.tell(&error);
        }
        names
    }

    /// Says once that screen readers are not told everything. The application works without
    /// it, so this is no error of a turn, which would end it.
    fn tell(&self, error: &Error) {
        if !self.has_told.replace(true) {
            // Not `eprintln!`, which panics if stderr is broken.
            let _ = writeln!(
                std::io::stderr(),
                "nativane-win32: Windows does not take a name or a description for screen \
                 readers: {error}"
            );
        }
    }

    /// The same for an annotation of a window, which somebody else may have destroyed.
    fn check(&self, window: HWND, result: Result<()>) {
        if let Err(error) = result {
            // SAFETY: takes a handle, valid or not.
            if unsafe { wm::IsWindow(Some(window)) }.as_bool() {
                self.tell(&error);
            }
        }
    }

    /// Sets the name and the description. An empty one is that of Windows. Tells screen
    /// readers of the one that is not what it was.
    pub fn set(&self, window: HWND, name: &str, description: &str) {
        let before = self.set_new(window, name, description);
        tell_changes(window, CHILDID_SELF, &before, name, description);
        // Their providers answer UI Automation, which the events above do not reach.
        let provider = self.provider(window);
        if let Some(provider) = provider {
            automation::tell_texts(&provider, &before, (name, description));
        }
    }

    /// The same for a control that is being made or goes, of which nothing is to be
    /// told. Returns what the texts were.
    pub fn set_new(&self, window: HWND, name: &str, description: &str) -> Texts {
        self.set_one(window, &[PROPID_ACC_NAME], name);
        let description_properties = [PROPID_ACC_DESCRIPTION, FullDescription_Property_GUID];
        self.set_one(window, &description_properties, description);
        if let Some(slider) = self.sliders.borrow().get(&(window.0 as isize)) {
            slider.set_texts(name, description);
        }
        if let Some(image) = self.images.borrow().get(&(window.0 as isize)) {
            image.set_texts(name, description);
        }
        self.remember(window, CHILDID_SELF, name, description)
    }

    fn remember(&self, window: HWND, child: u32, name: &str, description: &str) -> Texts {
        let key = (window.0 as isize, child);
        let mut said = self.said.borrow_mut();
        if name.is_empty() && description.is_empty() {
            said.remove(&key)
        } else {
            said.insert(key, (name.to_owned(), description.to_owned()))
        }
        .unwrap_or_default()
    }

    /// The provider of a control that answers UI Automation itself.
    fn provider(&self, window: HWND) -> Option<IRawElementProviderSimple> {
        let number = window.0 as isize;
        let image = self.images.borrow().get(&number).map(Image::provider);
        image.or_else(|| self.sliders.borrow().get(&number).map(Slider::provider))
    }

    /// Sets the numbers of a Slider, of which a trackbar only knows its
    /// positions, and says that they have changed.
    pub fn set_numbers(&self, window: HWND, numbers: Numbers) {
        let tell = {
            let mut sliders = self.sliders.borrow_mut();
            match sliders.entry(window.0 as isize) {
                Entry::Occupied(slider) if slider.get().numbers() == numbers => return,
                Entry::Occupied(slider) => Some(slider.get().set(numbers)),
                Entry::Vacant(place) => {
                    place.insert(Slider::new(window, numbers));
                    None
                }
            }
        };
        if let Some(tell) = tell {
            tell();
        }
        // For the tools that do not use UI Automation.
        self.set_one(window, &[PROPID_ACC_VALUE], &numbers.value.to_string());
        notify(window, EVENT_OBJECT_VALUECHANGE, CHILDID_SELF);
    }

    /// The value that a tool wants a Slider to have, once.
    pub fn take_wanted(&self, window: HWND) -> Option<f64> {
        let sliders = self.sliders.borrow();
        sliders.get(&(window.0 as isize))?.take_wanted()
    }

    /// Answers UI Automation for a control. `None` leaves that to Windows.
    pub fn answer(&self, window: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<isize> {
        let provider = self.provider(window)?;
        Some(automation::answer(&provider, window, wparam, lparam))
    }

    /// Says that a window is a picture, which has no name yet.
    pub fn set_picture(&self, window: HWND) {
        let mut images = self.images.borrow_mut();
        images.insert(window.0 as isize, Image::new(window));
        // For the tools that do not use UI Automation.
        self.set_number(window, PROPID_ACC_ROLE, ROLE_SYSTEM_GRAPHIC as i32);
    }

    /// Says that a window is that of a Dialog or a Message, of which Windows cannot know,
    /// as its class is not that of its own dialogs. A screen reader then reads the texts
    /// in it as it comes up.
    pub fn set_dialog(&self, window: HWND) {
        self.set_number(window, PROPID_ACC_ROLE, ROLE_SYSTEM_DIALOG as i32);
        // For the tools that use UI Automation, which has no such type of control.
        self.set_flag(window, IsDialog_Property_GUID);
    }

    /// Says that a window is a group, of which Windows cannot know.
    pub fn set_group(&self, window: HWND) {
        // The number of the role is small.
        self.set_number(window, PROPID_ACC_ROLE, ROLE_SYSTEM_GROUPING as i32);
    }

    /// Says that a group is disabled, or that it is not. The window stays as it is, as a
    /// ScrollView in it scrolls also then.
    pub fn set_disabled(&self, group: HWND, is_disabled: bool) {
        if is_disabled {
            self.set_number(group, PROPID_ACC_STATE, UNAVAILABLE);
        } else {
            self.clear(group, &[PROPID_ACC_STATE]);
        }
    }

    /// Takes back all that was said of a group.
    pub fn forget_group(&self, group: HWND) {
        self.set_new(group, "", "");
        self.clear(group, &[PROPID_ACC_ROLE, PROPID_ACC_STATE]);
    }

    /// Says that a window is a list, and an item in one, the one at this place of so many.
    pub fn set_list(&self, window: HWND) {
        self.set_number(window, PROPID_ACC_ROLE, ROLE_SYSTEM_LIST as i32);
    }

    /// Says that a window is that around a row of a List, its place and the number of all.
    ///
    /// NVDA says nothing of a list item as the focus comes into it, so for MSAA it is a
    /// row, whose name is the place. For UI Automation it stays an item of the list.
    pub fn set_item(&self, window: HWND, place: usize, count: usize) {
        self.set_number(window, PROPID_ACC_ROLE, ROLE_SYSTEM_ROW as i32);
        let item = UIA_ListItemControlTypeId.0;
        self.set_number(window, ControlType_Property_GUID, item);
        self.set_client(window, PROPID_ACC_NAME, &place_of(place, count));
        self.set_place(window, place, count);
    }

    /// Says where a List is: the place of the first row in view and the number of all, as
    /// its value, which a screen reader says as it changes while the List has the keyboard.
    pub fn set_rows_in_view(&self, list: HWND, first: usize, count: usize) {
        if count == 0 {
            self.clear(list, &[PROPID_ACC_VALUE]);
        } else {
            let value = place_of(first + 1, count);
            self.set_client(list, PROPID_ACC_VALUE, &value);
        }
        notify(list, EVENT_OBJECT_VALUECHANGE, CHILDID_SELF);
    }

    /// Sets a text of what is in a window, and not of the window around that, which a
    /// screen reader would say as well.
    fn set_client(&self, window: HWND, property: GUID, text: &str) {
        let Some(services) = &self.services else {
            return;
        };
        let (object, text) = (OBJID_CLIENT.0 as u32, wide(text));
        let text = PCWSTR(text.as_ptr());
        // SAFETY: the text ends with a zero and lives until the call returns. Windows
        // refuses a handle that is none.
        let result =
            unsafe { services.SetHwndPropStr(window, object, CHILDID_SELF, property, text) };
        self.check(window, result);
    }

    /// Says that a Label is a heading of this level, or that it is none.
    pub fn set_heading_level(&self, label: HWND, level: Option<u8>) {
        match level {
            Some(level) => {
                let level = HeadingLevel_None.0 + i32::from(level);
                self.set_number(label, HeadingLevel_Property_GUID, level);
            }
            None => self.set_one(label, &[HeadingLevel_Property_GUID], ""),
        }
    }

    /// Says that a window is only a line around another one.
    pub fn set_border(&self, window: HWND) {
        self.set_number(window, PROPID_ACC_ROLE, ROLE_SYSTEM_BORDER as i32);
    }

    /// Sets which one of how many a button of a group is, counted from 1.
    pub fn set_place(&self, button: HWND, place: usize, count: usize) {
        let number = |number: usize| i32::try_from(number).unwrap_or(i32::MAX);
        self.set_number(button, PositionInSet_Property_GUID, number(place));
        self.set_number(button, SizeOfSet_Property_GUID, number(count));
    }

    /// Takes back what [`Names::set_group`], [`Names::set_place`] and those for a List have
    /// said.
    pub fn forget_in_group(&self, window: HWND) {
        let all = [
            PROPID_ACC_NAME,
            PROPID_ACC_ROLE,
            ControlType_Property_GUID,
            PositionInSet_Property_GUID,
            SizeOfSet_Property_GUID,
        ];
        self.clear(window, &all);
    }

    fn clear(&self, window: HWND, properties: &[GUID]) {
        if let Some(services) = &self.services {
            let object = OBJID_CLIENT.0 as u32;
            // SAFETY: Windows refuses a handle that is none.
            let _ = unsafe { services.ClearHwndProps(window, object, CHILDID_SELF, properties) };
        }
    }

    fn set_number(&self, window: HWND, property: GUID, number: i32) {
        self.set_number_of(window, CHILDID_SELF, property, number);
    }

    fn set_number_of(&self, window: HWND, child: u32, property: GUID, number: i32) {
        let Some(services) = &self.services else {
            return;
        };
        let (object, value) = (OBJID_CLIENT.0 as u32, VARIANT::from(number));
        // SAFETY: the value lives until the call returns. Windows refuses a handle
        // that is none.
        let result = unsafe { services.SetHwndProp(window, object, child, property, &value) };
        self.check(window, result);
    }

    fn set_flag(&self, window: HWND, property: GUID) {
        let Some(services) = &self.services else {
            return;
        };
        let (object, value) = (OBJID_CLIENT.0 as u32, VARIANT::from(true));
        // SAFETY: the value lives until the call returns. Windows refuses a handle
        // that is none.
        let result =
            unsafe { services.SetHwndProp(window, object, CHILDID_SELF, property, &value) };
        self.check(window, result);
    }

    /// Takes everything back, which Windows wants before a control goes.
    pub fn forget(&self, window: HWND) {
        self.set_new(window, "", "");
        self.set_heading_level(window, None);
        self.clear(window, &[PROPID_ACC_ROLE, IsDialog_Property_GUID]);
        let slider = self.sliders.borrow_mut().remove(&(window.0 as isize));
        if slider.is_some() {
            self.set_one(window, &[PROPID_ACC_VALUE], "");
        }
        if self
            .images
            .borrow_mut()
            .remove(&(window.0 as isize))
            .is_some()
        {
            self.forget_in_group(window);
        }
    }

    /// The same for the heading at this place in the header of a Table.
    pub fn set_heading(&self, header: HWND, place: usize, name: &str, description: &str) {
        // Windows counts what is in a control from 1.
        let child = place as u32 + 1;
        let before = self.set_new_heading(header, place, name, description);
        tell_changes(header, child, &before, name, description);
    }

    /// Takes back what [`Names::set_heading`] has said, as the heading goes.
    pub fn forget_heading(&self, header: HWND, place: usize) {
        self.set_new_heading(header, place, "", "");
    }

    fn set_new_heading(&self, header: HWND, place: usize, name: &str, description: &str) -> Texts {
        let child = place as u32 + 1;
        self.set_child(header, child, &[PROPID_ACC_NAME], name);
        let properties = [PROPID_ACC_DESCRIPTION, FullDescription_Property_GUID];
        self.set_child(header, child, &properties, description);
        self.remember(header, child, name, description)
    }

    /// The same for a tab, and which one of how many it is.
    pub fn set_tab(&self, tabs: HWND, place: usize, name: &str, description: &str, count: usize) {
        self.set_heading(tabs, place, name, description);
        let child = place as u32 + 1;
        let number = |number: usize| i32::try_from(number).unwrap_or(i32::MAX);
        self.set_number_of(tabs, child, PositionInSet_Property_GUID, number(place + 1));
        self.set_number_of(tabs, child, SizeOfSet_Property_GUID, number(count));
    }

    /// Takes back what [`Names::set_tab`] has said of the tab at this place.
    pub fn forget_tab(&self, tabs: HWND, place: usize) {
        self.forget_heading(tabs, place);
        if let Some(services) = &self.services {
            let all = [PositionInSet_Property_GUID, SizeOfSet_Property_GUID];
            let object = OBJID_CLIENT.0 as u32;
            // SAFETY: Windows refuses a handle that is none.
            let _ = unsafe { services.ClearHwndProps(tabs, object, place as u32 + 1, &all) };
        }
    }

    /// Says that a window is the page of a tab.
    pub fn set_page(&self, window: HWND) {
        self.set_number(window, PROPID_ACC_ROLE, ROLE_SYSTEM_PROPERTYPAGE as i32);
    }

    /// The same for the entry at this place in a menu.
    pub fn set_entry(&self, menu: MenuHandle, place: usize, name: &str, description: &str) {
        let Some(services) = &self.services else {
            return;
        };
        if (!name.is_empty() || !description.is_empty())
            && let Err(error) = keep_names_of_menus()
        {
            self.tell(&error);
        }
        let child = place as u32 + 1;
        // All at once, and also before another text: for each annotation that is written over, or
        // left beside one that is taken back, an atom of the session stays until the user logs
        // out. One with a description leaves an atom all the same, as it has several.
        let all = [
            PROPID_ACC_NAME,
            PROPID_ACC_DESCRIPTION,
            FullDescription_Property_GUID,
        ];
        // SAFETY: Windows refuses a handle that is none, and to take back what was not set.
        let _ = unsafe { services.ClearHmenuProps(menu, child, &all) };
        for (property, text) in [
            (PROPID_ACC_NAME, name),
            (PROPID_ACC_DESCRIPTION, description),
            (FullDescription_Property_GUID, description),
        ] {
            if text.is_empty() {
                continue;
            }
            let wide = wide(text);
            // SAFETY: the text ends with a zero and lives until the call returns.
            let result =
                unsafe { services.SetHmenuPropStr(menu, child, property, PCWSTR(wide.as_ptr())) };
            if let Err(error) = result {
                self.tell(&error);
            }
        }
    }

    fn set_one(&self, window: HWND, properties: &[GUID], text: &str) {
        self.set_child(window, CHILDID_SELF, properties, text);
    }

    fn set_child(&self, window: HWND, child: u32, properties: &[GUID], text: &str) {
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
                            let result =
                                services.SetHwndPropStr(window, object, child, *property, text);
                            self.check(window, result);
                        }
                    }
                    None => {
                        let _ = services.ClearHwndProps(window, object, child, properties);
                    }
                }
            }
        }
    }
}

/// Says which of the name and the description is not what it was.
fn tell_changes(window: HWND, child: u32, before: &Texts, name: &str, description: &str) {
    if before.0 != name {
        notify(window, EVENT_OBJECT_NAMECHANGE, child);
    }
    if before.1 != description {
        notify(window, EVENT_OBJECT_DESCRIPTIONCHANGE, child);
    }
}

/// A place, counted from 1, and the number of all, without words of any language.
fn place_of(place: usize, count: usize) -> String {
    format!("{place} / {count}")
}
