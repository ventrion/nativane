//! What screen readers are told as a name or a description changes. Windows says
//! nothing of an annotation itself.

use std::cell::RefCell;

use nativane_core::{PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::HWND;
use nativane_win32::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use nativane_win32::windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use nativane_win32::windows::Win32::UI::Accessibility::{
    HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::PCWSTR;

use crate::support::Ui;

const NAME: u32 = wm::EVENT_OBJECT_NAMECHANGE;
const DESCRIPTION: u32 = wm::EVENT_OBJECT_DESCRIPTIONCHANGE;

thread_local! {
    /// The window, the event and the child of what is heard.
    static HEARD: RefCell<Vec<(isize, u32, i32)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn heard(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object == wm::OBJID_CLIENT.0 {
        HEARD.with_borrow_mut(|all| all.push((window.0 as isize, event, child)));
    }
}

/// Hears the events of this thread, as they are raised, until it goes.
struct Ears(HWINEVENTHOOK);

impl Ears {
    fn new() -> Ears {
        HEARD.take();
        // SAFETY: the function stays, and is called on this thread alone.
        let hook = unsafe {
            let module = GetModuleHandleW(PCWSTR::null()).unwrap();
            SetWinEventHook(
                NAME,
                DESCRIPTION,
                Some(module),
                Some(heard),
                GetCurrentProcessId(),
                GetCurrentThreadId(),
                wm::WINEVENT_INCONTEXT,
            )
        };
        assert!(!hook.is_invalid());
        Ears(hook)
    }

    /// The events and children of a window since the last time.
    #[track_caller]
    fn of(&self, ui: &Ui, window: HWND) -> Vec<(u32, i32)> {
        ui.settle();
        let all = HEARD.take().into_iter();
        all.filter(|heard| heard.0 == window.0 as isize)
            .map(|heard| (heard.1, heard.2))
            .collect()
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        // SAFETY: the hook of `new`, on the same thread.
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

#[test]
fn a_screen_reader_is_told_once_of_each_new_name_and_description() {
    let ui = Ui::new();
    let ears = Ears::new();
    let field = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::AccessibleDescription, "Who you are".into())],
    );
    ui.window(&[field]);
    ui.settle();
    let control = ui.handle(field);
    let told = ears.of(&ui, control);
    assert!(!told.contains(&(DESCRIPTION, 0)), "{told:?}");

    ui.set(field, PropertyId::AccessibleDescription, "Too short");
    assert_eq!(ears.of(&ui, control), [(DESCRIPTION, 0)]);
    ui.set(field, PropertyId::AccessibleDescription, "Too short");
    assert_eq!(ears.of(&ui, control), []);
    ui.set(field, PropertyId::AccessibleLabel, "Name");
    assert_eq!(ears.of(&ui, control), [(NAME, 0)]);
    ui.set(field, PropertyId::AccessibleDescription, "");
    assert_eq!(ears.of(&ui, control), [(DESCRIPTION, 0)]);
    ui.set(field, PropertyId::AccessibleLabel, "");
    assert_eq!(ears.of(&ui, control), [(NAME, 0)]);
}

/// The backend says all tabs again as one of them changes.
#[test]
fn a_screen_reader_is_told_only_of_the_tab_that_has_changed() {
    let ui = Ui::new();
    let tabs = ui.node(WidgetKind::Tabs, &[]);
    let pages = ["First", "Second"].map(|title| {
        let page = ui.node(
            WidgetKind::Tab,
            &[
                (PropertyId::Text, title.into()),
                (PropertyId::AccessibleDescription, "Not seen".into()),
            ],
        );
        ui.app.append(tabs, page).unwrap();
        page
    });
    ui.window(&[tabs]);
    ui.settle();
    let control = ui.handle(tabs);
    let ears = Ears::new();
    ui.set(pages[1], PropertyId::AccessibleDescription, "Seen");
    assert_eq!(ears.of(&ui, control), [(DESCRIPTION, 2)]);
}
