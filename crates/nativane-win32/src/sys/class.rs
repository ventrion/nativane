//! The classes of the backend's own windows, and what arrives in them.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use nativane_core::{ScrollAxis, SliderMove};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW, GetModuleHandleW,
};
use windows::Win32::System::SystemServices::{SS_LEFT, SS_LEFTNOWORDWRAP, SS_NOPREFIX};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, DRAWITEMSTRUCT,
    LVS_OWNERDATA, LVS_REPORT, LVS_SHOWSELALWAYS, LVS_SINGLESEL, MEASUREITEMSTRUCT, NM_CUSTOMDRAW,
    NMCUSTOMDRAW, NMHDR, ODT_MENU, PROGRESS_CLASSW, TBCD_CHANNEL, TBCD_THUMB, TBS_BOTH,
    TBS_FIXEDLENGTH, TBS_HORZ, TBS_NOTICKS, TRACKBAR_CLASSW, WC_LISTVIEWW, WC_TABCONTROLW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, VK_RETURN, VK_SPACE};
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SUBCLASSPROC, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{Error, PCWSTR, Result, w};

use super::table::{self, HeaderPart, Notice};
use super::{
    Area, CheckState, EntryState, MenuHandle, Styles, TabWay, Taken, Way, area, automation, edit,
    is_themed, menu, radio, range, select, tabs, view, wide,
};

/// Those of a Message: as a Dialog, but its size is not the user's.
const MESSAGE_STYLES: (wm::WINDOW_STYLE, wm::WINDOW_EX_STYLE) = (
    wm::WINDOW_STYLE(DIALOG_STYLES.0.0 & !wm::WS_THICKFRAME.0),
    DIALOG_STYLES.1,
);

/// The styles of a window: a frame to resize it with, a title bar and its
/// buttons. It does not draw where its controls are.
const WINDOW_STYLES: (wm::WINDOW_STYLE, wm::WINDOW_EX_STYLE) = (
    wm::WINDOW_STYLE(wm::WS_OVERLAPPEDWINDOW.0 | wm::WS_CLIPCHILDREN.0),
    wm::WINDOW_EX_STYLE(0),
);

/// Those of a Dialog: only the button that closes it, and no icon.
const DIALOG_STYLES: (wm::WINDOW_STYLE, wm::WINDOW_EX_STYLE) = (
    wm::WINDOW_STYLE(
        wm::WS_POPUP.0
            | wm::WS_CAPTION.0
            | wm::WS_SYSMENU.0
            | wm::WS_THICKFRAME.0
            | wm::WS_CLIPCHILDREN.0,
    ),
    wm::WS_EX_DLGMODALFRAME,
);

/// The bits of the style of a Label that say what kind of `STATIC` it is.
pub(super) const LABEL_KIND: u32 = 0x1f;

/// How a Label breaks its lines.
pub(super) fn label_kind(wraps: bool) -> u32 {
    if wraps {
        SS_LEFT.0
    } else {
        SS_LEFTNOWORDWRAP.0
    }
}

/// What an input method is about to do with what the user has typed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Composition {
    #[default]
    None,
    /// It shows that beside the text, which gets it at the end.
    Beside,
    /// The text has it already, as with the syllables of Korean, and the control
    /// knows which letter it is.
    Within,
}

/// What tells a window of the backend something.
pub(crate) enum Message<'a> {
    /// The content area has another size.
    Sized,
    /// Somebody asks for a place or a size, which may still be changed.
    Placing(&'a mut wm::WINDOWPOS),
    /// The user drags the border: the frame that the window is to get. `true` if
    /// the left, and the top, border moves.
    Dragging([bool; 2], &'a mut RECT),
    /// How small and large the user can make the window.
    Limits(&'a mut wm::MINMAXINFO),
    /// The window has another scale, and is to go to a place that suits it.
    Rescaled(u32, Area),
    /// How large the window wants to be with another scale.
    Rescaling(u32, &'a mut SIZE),
    CloseRequested,
    /// Windows is about to show the window again that it has hidden with its owner.
    Reappearing,
    /// Another window gets the keyboard.
    Deactivating,
    /// The window is the one with the keyboard now, or once the user comes back.
    Activated,
    /// The window itself has got the focus, and not a control in it.
    Focused,
    /// A control tells something.
    Notified(HWND, u32),
    /// The user has chosen the item of a menu with this number.
    Command(u32),
    /// A menu is about to open.
    MenuOpens(MenuHandle),
    /// How large this entry of a menu is.
    MeasureEntry(u32, &'a mut MEASUREITEMSTRUCT),
    /// This entry of a menu is to be drawn, here.
    DrawEntry(u32, HDC, Area, EntryState),
    /// Windows has drawn the frame of the window, and its menu bar.
    FrameDrawn,
    /// The loop of Windows for the menus of the window begins, or it is over.
    MenuLoop(bool),
    /// A key has gone down in this loop. 1 keeps it from the menu.
    KeyInMenu(&'a Taken),
    /// The user has moved the thumb of a trackbar.
    Scrolled(HWND),
    /// The user asks for a context menu, at a place on the screen or with the keyboard.
    MenuAsked(Option<(i32, i32)>),
    /// Whether a right click beside the rows of a Table leaves the selection.
    KeepsRows,
    /// The user scrolls with the bar of a ScrollView.
    Bar(ScrollAxis, Way),
    /// The user turns the wheel over a ScrollView, or something in it that does
    /// nothing with that: along which axis, and how many steps of the wheel
    /// forwards, or back if it is negative.
    Wheel(ScrollAxis, f64),
    /// The focus goes from the window itself to another one, if there is one.
    Unfocused(HWND),
    /// A key of a Slider was pressed, which is the backend's to carry out.
    Step(SliderMove),
    /// Somebody asks a window or a control what it is, as screen readers do.
    LookedAt,
    /// UI Automation asks a Slider or an Image for what answers it, with these two.
    Asked(WPARAM, LPARAM),
    /// A tool wants a Slider to have another value.
    Chosen,
    /// A tool has selected an option in the list of a Select.
    Selected,
    /// A trackbar asks whether its thumb, or else its channel, is to be drawn, and
    /// where.
    DrawPart(HWND, HDC, Area, SliderPart, CheckState),
    /// The list view of a Table asks or tells something.
    Table(HWND, Notice<'a>),
    /// The user has given a column of a Table this width in physical pixels.
    Widened(usize, i32),
    /// Whether the heading of this column of a Table reacts to a click. 1 is yes.
    IsClickable(usize),
    /// A part of the header of a Table is to be drawn, here.
    DrawHeader(HDC, Area, HeaderPart),
    /// The user has chosen another tab in the control of Tabs.
    PageChosen(HWND),
    /// Whether the user cannot choose this tab. 1 is no.
    IsTabClosed(usize),
    /// A key was pressed in the row of tabs.
    TabKey(TabWay),
    /// Whether the control of Tabs is drawn here, whole. 1 is yes.
    IsDrawnHere,
    /// It is to be drawn, or only what Windows does not draw.
    DrawTabs(HDC),
    /// The buttons that scroll the tabs are to be drawn.
    DrawTabArrows(HWND, HDC),
    /// The background is to be drawn.
    Erase(HDC),
    /// A control asks for the colours of its text and background.
    Colors(HDC, HWND),
    /// The same for the list of a Select.
    ListColors(HDC),
    /// A Checkbox or a Toggle is to be drawn. It does so itself if there is no
    /// answer.
    DrawCheck(HWND, HDC, Area, CheckState),
    /// A TextInput or a TextArea has drawn its text, or a disabled Select its option, here.
    DrawnInput(HDC),
    /// A TextArea has drawn its border.
    BorderDrawn,
    /// Enter was pressed in a TextInput or a Table.
    Entered,
    /// What an input method does in a TextInput or a TextArea.
    Composing(Composition),
    /// A Separator, an Image, or a Label for which [`draw_when_disabled`] was called, is to
    /// be drawn, here.
    Draw(HDC, Area),
    /// The content of a NativeHost is destroyed.
    Gone,
    /// The window is about to be destroyed. What is in it is still there.
    Ending,
    /// The window has another place or size, or what it is in another scale.
    Placed,
    /// The user has changed a setting of Windows.
    Settings,
    /// The look of the controls or the colours have changed.
    Theme,
    /// From [`post`].
    Posted(u32),
    Timer,
}

/// What a window is told that is shown because its owner is.
const SHOWN_WITH_OWNER: isize = wm::SW_PARENTOPENING.0 as isize;

/// The first number for a message of an application.
pub(super) const POSTED: u32 = wm::WM_APP;

thread_local! {
    /// A panic that is on its way around Windows.
    static PANIC: RefCell<Option<Box<dyn Any + Send>>> = const { RefCell::new(None) };
}

/// The panic that has happened while a window was told something. Windows calls
/// the window, and a panic must not go through it.
pub(crate) fn take_panic() -> Option<Box<dyn Any + Send>> {
    PANIC.try_with(RefCell::take).ok().flatten()
}

/// Tells the backend something, and keeps a panic from going any further.
pub(super) fn tell(window: HWND, message: Message) -> Option<isize> {
    let work = AssertUnwindSafe(|| crate::window::handle(window, message));
    catch_unwind(work).unwrap_or_else(|panic| {
        if !crate::event_loop::is_running() && crate::backend::is_guest_here() {
            // No loop of ours would ever go on with it, and the application would be left
            // in the middle of something. Rust ends the process where it meets Windows.
            std::panic::resume_unwind(panic);
        }
        // Without the variable, the thread is ending.
        let _ = PANIC.try_with(|place| {
            place.borrow_mut().get_or_insert(panic);
        });
        Modal::current().into_iter().for_each(Modal::cancel);
        None
    })
}

/// To be called with each message of a window or a control that a screen reader may come to
/// first.
pub(super) fn note_look(window: HWND, message: u32) {
    if message == wm::WM_GETOBJECT {
        tell(window, Message::LookedAt);
    }
}

/// Has the backend draw a Label while it is disabled. Windows gives such a text a
/// white edge, which cannot be read on a dark background.
pub(crate) fn draw_when_disabled(label: HWND) {
    // SAFETY: the procedure is a function of this module. It takes itself out when
    // the label goes. To put it there twice changes nothing.
    let _ = unsafe { SetWindowSubclass(label, Some(label_procedure), 1, 0) };
}

unsafe extern "system" fn label_procedure(
    label: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: the calls get what this function was called with. The painting is
    // ended where it has begun.
    unsafe {
        let is_own = || !IsWindowEnabled(label).as_bool();
        let draw = |context| {
            let mut area = RECT::default();
            let _ = wm::GetClientRect(label, &mut area);
            tell(label, Message::Draw(context, area.into()));
            LRESULT(0)
        };
        match message {
            wm::WM_PAINT if is_own() => {
                let mut paint = PAINTSTRUCT::default();
                let answer = draw(BeginPaint(label, &mut paint));
                let _ = EndPaint(label, &paint);
                return answer;
            }
            wm::WM_PRINTCLIENT if is_own() => return draw(HDC(wparam.0 as *mut _)),
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(label, Some(label_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(label, message, wparam, lparam)
    }
}

/// The etched styles of a `STATIC` draw with colours that do not fit a dark
/// background, and outside of what it can be asked to draw. So the backend draws
/// the line of a Separator, and all else in it.
unsafe extern "system" fn separator_procedure(
    separator: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: the calls get what this function was called with. The painting is
    // ended where it has begun.
    unsafe {
        let draw = |context| {
            let mut area = RECT::default();
            let _ = wm::GetClientRect(separator, &mut area);
            tell(separator, Message::Draw(context, area.into()));
            LRESULT(0)
        };
        match message {
            wm::WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let answer = draw(BeginPaint(separator, &mut paint));
                let _ = EndPaint(separator, &paint);
                return answer;
            }
            wm::WM_PRINTCLIENT => return draw(HDC(wparam.0 as *mut _)),
            wm::WM_ERASEBKGND => return LRESULT(1),
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(separator, Some(separator_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(separator, message, wparam, lparam)
    }
}

/// The picture of an Image is drawn like the line of a Separator. UI Automation is told
/// what it is, as Windows knows of none.
unsafe extern "system" fn image_procedure(
    image: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    match message {
        wm::WM_GETOBJECT if automation::is_asked(lparam) => {
            if let Some(answer) = tell(image, Message::Asked(wparam, lparam)) {
                return LRESULT(answer);
            }
        }
        wm::WM_DESTROY => automation::forget(image),
        // SAFETY: takes out what `create_shown` has put there.
        wm::WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(image, Some(image_procedure), id);
        },
        _ => {}
    }
    // SAFETY: with what this function was called with.
    unsafe { separator_procedure(image, message, wparam, lparam, id, data) }
}

thread_local! {
    static IS_MARKING: Cell<bool> = const { Cell::new(false) };
}

/// Gives a push button the mark of the one that Enter presses, or takes it away.
pub(crate) fn mark_as_default(button: HWND, is_default: bool) {
    let kind = if is_default {
        wm::BS_DEFPUSHBUTTON
    } else {
        wm::BS_PUSHBUTTON
    };
    let (kind, is_drawn) = (WPARAM(kind as usize), LPARAM(1));
    let before = IS_MARKING.replace(true);
    // SAFETY: the message has no pointers. It changes nothing else of the style.
    unsafe { wm::SendMessageW(button, wm::BM_SETSTYLE, Some(kind), Some(is_drawn)) };
    IS_MARKING.set(before);
}

/// Windows takes the second of two fast clicks for a double click. A button with
/// `BS_NOTIFY`, which it needs to tell of the focus, only reports that one, and no
/// click follows. So it is a click like any other.
///
/// Space presses a button when it is let go. One that was held already when the
/// button got the focus was meant for another, and does not press this one.
///
/// Which button is marked as the default is the backend's to say, see
/// [`mark_as_default`]. Windows takes the mark from every button but the one that Tab
/// leads to.
pub(super) unsafe extern "system" fn button_procedure(
    button: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    const SPACE: usize = VK_SPACE.0 as usize;
    note_look(button, message);
    let message = match message {
        wm::WM_LBUTTONDBLCLK => wm::WM_LBUTTONDOWN,
        _ => message,
    };
    // SAFETY: the calls get what this function was called with.
    unsafe {
        match message {
            wm::WM_KEYDOWN if wparam.0 == SPACE && lparam.0 & (1 << 30) != 0 => {
                return LRESULT(0);
            }
            wm::BM_SETSTYLE if !IS_MARKING.get() => return LRESULT(0),
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(button, Some(button_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(button, message, wparam, lparam)
    }
}

/// A text field with more lines takes every key, also Tab, which would then not leave
/// it. One that nobody writes in needs only the arrows.
unsafe extern "system" fn long_text_procedure(
    text: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: the calls get what this function was called with.
    unsafe {
        match message {
            wm::WM_GETDLGCODE => return LRESULT(wm::DLGC_WANTARROWS as isize),
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(text, Some(long_text_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(text, message, wparam, lparam)
    }
}

/// A Toggle where Windows has no theme for it, as in a contrast theme: the button
/// does not ask then how it is to be drawn, but paints itself, so all of its
/// painting is done here.
unsafe extern "system" fn toggle_procedure(
    button: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    note_look(button, message);
    // What a button shows at once, without waiting to be asked to paint.
    let changes_look = matches!(
        message,
        wm::BM_SETCHECK
            | wm::BM_SETSTATE
            | wm::WM_SETFOCUS
            | wm::WM_KILLFOCUS
            | wm::WM_ENABLE
            | wm::WM_SETTEXT
            | wm::WM_UPDATEUISTATE
            | wm::WM_LBUTTONDOWN
            | wm::WM_LBUTTONDBLCLK
            | wm::WM_LBUTTONUP
            | wm::WM_MOUSEMOVE
            | wm::WM_KEYDOWN
            | wm::WM_KEYUP
            | wm::WM_CAPTURECHANGED
    );
    let paints = matches!(
        message,
        wm::WM_PAINT | wm::WM_PRINTCLIENT | wm::WM_ERASEBKGND
    );
    // SAFETY: the calls get what this function was called with. The painting is
    // ended where it has begun.
    unsafe {
        if message == wm::WM_NCDESTROY {
            let _ = RemoveWindowSubclass(button, Some(toggle_procedure), id);
        }
        if !(paints || changes_look) || is_themed(button) {
            return button_procedure(button, message, wparam, lparam, id, data);
        }
        let draw = |context| {
            let mut area = RECT::default();
            let _ = wm::GetClientRect(button, &mut area);
            tell(button, Message::Draw(context, area.into()));
            LRESULT(0)
        };
        match message {
            wm::WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let answer = draw(BeginPaint(button, &mut paint));
                let _ = EndPaint(button, &paint);
                answer
            }
            wm::WM_PRINTCLIENT => draw(HDC(wparam.0 as *mut _)),
            wm::WM_ERASEBKGND => LRESULT(1),
            _ => {
                let answer = button_procedure(button, message, wparam, lparam, id, data);
                // The button has painted a check box over the switch. It may be
                // gone by now, which Windows refuses.
                let _ = InvalidateRect(Some(button), None, false);
                answer
            }
        }
    }
}

/// The answer to [`Message::DrawCheck`] of who has drawn it.
pub(crate) const DRAWN: isize = CDRF_SKIPDEFAULT as isize;

/// The answer of who wants to be asked for each part of a trackbar.
pub(crate) const ASK_FOR_PARTS: isize = CDRF_NOTIFYITEMDRAW as isize;

/// What a trackbar is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SliderPart {
    Channel,
    Thumb,
}

/// What a text control of one line does not do by itself: Enter, for which it only
/// beeps, Ctrl and Backspace, for which it puts in a strange character, and a paste
/// with line breaks.
unsafe extern "system" fn edit_procedure(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    const ENTER: usize = VK_RETURN.0 as usize;
    const LINE_FEED: usize = 0x0a;
    /// What Ctrl and Backspace make.
    const DELETE: usize = 0x7f;
    note_look(control, message);
    // SAFETY: the calls get what this function was called with.
    let default = || unsafe { DefSubclassProc(control, message, wparam, lparam) };
    match message {
        // In a dialog, Enter is for the default button unless somebody wants it.
        wm::WM_GETDLGCODE if wparam.0 == ENTER => {
            return LRESULT(default().0 | wm::DLGC_WANTMESSAGE as isize);
        }
        wm::WM_KEYDOWN if wparam.0 == ENTER => {
            let is_repeated = lparam.0 & (1 << 30) != 0;
            if !is_repeated {
                tell(control, Message::Entered);
            }
            return LRESULT(0);
        }
        wm::WM_CHAR if [ENTER, LINE_FEED].contains(&wparam.0) => return LRESULT(0),
        wm::WM_CHAR if wparam.0 == DELETE => {
            edit::delete_word(control);
            return LRESULT(0);
        }
        wm::WM_PASTE if edit::paste_as_one_line(control) => return LRESULT(0),
        // SAFETY: takes out what `create_control` has put there.
        wm::WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(control, Some(edit_procedure), id);
        },
        _ => {
            if let Some(answer) = edit::text_message(control, message, wparam, lparam, default) {
                return answer;
            }
        }
    }
    default()
}

pub(super) unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    note_look(window, message);
    // SAFETY: Windows has called this function, or somebody who sends the same as it
    // does, with these four.
    let message_read = unsafe { read(message, wparam, lparam) };
    if let Some(Message::MenuLoop(is_open)) = message_read {
        menu::watch_menu(is_open.then_some(window));
    }
    if matches!(message, wm::WM_NCPAINT | wm::WM_NCACTIVATE) {
        // SAFETY: with what this function was called with.
        let answer = unsafe { wm::DefWindowProcW(window, message, wparam, lparam) };
        tell(window, Message::FrameDrawn);
        return answer;
    }
    match message_read.and_then(|message| tell(window, message)) {
        Some(answer) => LRESULT(answer),
        // SAFETY: with what this function was called with.
        None => unsafe {
            let default = || wm::DefWindowProcW(window, message, wparam, lparam);
            match message {
                wm::WM_PRINT => view::print_in_region(window, HDC(wparam.0 as *mut _), default),
                _ => default(),
            }
        },
    }
}

/// Whether a `WM_NOTIFY` asks how to draw a button or a trackbar. A control of the
/// application may use the same code, with less behind the header.
///
/// # Safety
///
/// `lparam` is that of a `WM_NOTIFY`.
unsafe fn is_drawn_in_parts(lparam: LPARAM) -> bool {
    // SAFETY: by the contract of this function, there is a header.
    let Some(header) = (unsafe { (lparam.0 as *const NMHDR).as_ref() }) else {
        return false;
    };
    let is_of = |name: &str| super::class_name(header.hwndFrom).eq_ignore_ascii_case(name);
    header.code == NM_CUSTOMDRAW && (is_of("Button") || is_of("msctls_trackbar32"))
}

/// What a message says.
///
/// # Safety
///
/// The arguments are those of a window procedure, so that what the message
/// says is a pointer is one that is valid until the procedure returns.
unsafe fn read<'a>(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Message<'a>> {
    let low = wparam.0 as u32 & 0xffff;
    let high = (wparam.0 as u32) >> 16;
    let context = HDC(wparam.0 as *mut _);
    // SAFETY: by the contract of this function. Nobody else uses what the
    // pointers point to until the procedure returns.
    unsafe {
        Some(match message {
            wm::WM_SIZE => Message::Sized,
            wm::WM_WINDOWPOSCHANGED | wm::WM_DPICHANGED_AFTERPARENT => Message::Placed,
            wm::WM_DESTROY => Message::Ending,
            wm::WM_WINDOWPOSCHANGING => {
                Message::Placing((lparam.0 as *mut wm::WINDOWPOS).as_mut()?)
            }
            wm::WM_SIZING => {
                let left = [wm::WMSZ_LEFT, wm::WMSZ_TOPLEFT, wm::WMSZ_BOTTOMLEFT];
                let top = [wm::WMSZ_TOP, wm::WMSZ_TOPLEFT, wm::WMSZ_TOPRIGHT];
                let moves = [left.contains(&low), top.contains(&low)];
                Message::Dragging(moves, (lparam.0 as *mut RECT).as_mut()?)
            }
            wm::WM_GETMINMAXINFO => Message::Limits((lparam.0 as *mut wm::MINMAXINFO).as_mut()?),
            wm::WM_DPICHANGED => {
                Message::Rescaled(low, (*(lparam.0 as *const RECT).as_ref()?).into())
            }
            wm::WM_GETDPISCALEDSIZE => Message::Rescaling(low, (lparam.0 as *mut SIZE).as_mut()?),
            wm::WM_CLOSE => Message::CloseRequested,
            wm::WM_SHOWWINDOW if wparam.0 != 0 && lparam.0 == SHOWN_WITH_OWNER => {
                Message::Reappearing
            }
            wm::WM_ACTIVATE if low == wm::WA_INACTIVE => Message::Deactivating,
            wm::WM_ACTIVATE => Message::Activated,
            wm::WM_SETFOCUS => Message::Focused,
            wm::WM_KILLFOCUS => Message::Unfocused(HWND(wparam.0 as *mut _)),
            wm::WM_COMMAND if lparam.0 != 0 => Message::Notified(HWND(lparam.0 as *mut _), high),
            wm::WM_COMMAND if high == 0 => Message::Command(low),
            // Not the menu of its icon.
            wm::WM_INITMENUPOPUP if lparam.0 as u32 >> 16 == 0 => {
                Message::MenuOpens(wm::HMENU(wparam.0 as *mut _))
            }
            wm::WM_MEASUREITEM => {
                let asked = (lparam.0 as *mut MEASUREITEMSTRUCT).as_mut()?;
                if asked.CtlType != ODT_MENU {
                    return None;
                }
                Message::MeasureEntry(asked.itemID, asked)
            }
            wm::WM_DRAWITEM => {
                let asked = (lparam.0 as *const DRAWITEMSTRUCT).as_ref()?;
                let (id, context, area, state) = menu::entry_to_draw(asked)?;
                Message::DrawEntry(id, context, area, state)
            }
            wm::WM_CONTEXTMENU => Message::MenuAsked(menu::place_asked(lparam)),
            wm::WM_ENTERMENULOOP => Message::MenuLoop(true),
            wm::WM_EXITMENULOOP => Message::MenuLoop(false),
            wm::WM_HSCROLL if lparam.0 != 0 => Message::Scrolled(HWND(lparam.0 as *mut _)),
            wm::WM_HSCROLL => Message::Bar(ScrollAxis::Horizontal, Way::of_bar(low)?),
            wm::WM_VSCROLL if lparam.0 == 0 => {
                Message::Bar(ScrollAxis::Vertical, Way::of_bar(low)?)
            }
            wm::WM_MOUSEWHEEL | wm::WM_MOUSEHWHEEL => {
                let (axis, steps) = view::wheel(message, low, high)?;
                Message::Wheel(axis, steps)
            }
            wm::WM_ERASEBKGND => Message::Erase(context),
            wm::WM_CTLCOLORSTATIC | wm::WM_CTLCOLORBTN | wm::WM_CTLCOLOREDIT => {
                Message::Colors(context, HWND(lparam.0 as *mut _))
            }
            wm::WM_CTLCOLORLISTBOX => Message::ListColors(context),
            wm::WM_NOTIFY => {
                // No `if let` guards: they need a Rust that is newer than the one promised.
                if let Some(notice) = table::notice(lparam) {
                    return Some(notice);
                }
                if let Some(tabs) = tabs::chosen_in(lparam) {
                    return Some(Message::PageChosen(tabs));
                }
                if !is_drawn_in_parts(lparam) {
                    return None;
                }
                let draw = (lparam.0 as *const NMCUSTOMDRAW).as_ref()?;
                let state = CheckState::of(draw.uItemState);
                let (control, context) = (draw.hdr.hwndFrom, draw.hdc);
                let area = draw.rc.into();
                let part = match draw.dwItemSpec as u32 {
                    TBCD_CHANNEL => Some(SliderPart::Channel),
                    TBCD_THUMB => Some(SliderPart::Thumb),
                    _ => None,
                };
                match (draw.dwDrawStage, part) {
                    (CDDS_PREPAINT, _) => Message::DrawCheck(control, context, area, state),
                    (CDDS_ITEMPREPAINT, Some(part)) => {
                        Message::DrawPart(control, context, area, part, state)
                    }
                    _ => return None,
                }
            }
            wm::WM_SETTINGCHANGE => Message::Settings,
            wm::WM_THEMECHANGED | wm::WM_SYSCOLORCHANGE => Message::Theme,
            wm::WM_TIMER => Message::Timer,
            POSTED.. if message < POSTED + 16 => Message::Posted(message - POSTED),
            _ => return None,
        })
    }
}

/// The classes of the backend's own windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Class {
    Window,
    Dialog,
    Message,
    /// The content area of an embedded Window, which has no frame.
    Embedded,
    /// The window that nobody sees: see [`hub`](crate::backend::Shared::hub).
    Hub,
}

impl Class {
    pub(super) fn styles(self) -> (wm::WINDOW_STYLE, wm::WINDOW_EX_STYLE) {
        match self {
            Class::Window => WINDOW_STYLES,
            Class::Dialog => DIALOG_STYLES,
            Class::Message => MESSAGE_STYLES,
            Class::Embedded => (wm::WS_CHILD, wm::WS_EX_CONTROLPARENT),
            Class::Hub => (wm::WS_POPUP, wm::WS_EX_TOOLWINDOW),
        }
    }
}

/// The module that this code is in, which may be a library.
pub(super) fn module() -> HINSTANCE {
    let mut module = Default::default();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let address = PCWSTR(procedure as *const () as *const u16);
    // SAFETY: the address is one of this module, as the flag says, and the
    // module stays as long as its code runs.
    let _ = unsafe { GetModuleHandleExW(flags, address, &mut module) };
    module.into()
}

pub(super) const CLASS: PCWSTR = w!("Nativane.Window");
/// What the program around an embedded Window gets.
pub(super) const SHELL_CLASS: PCWSTR = w!("Nativane.EmbeddedWindow");
pub(super) const HOST_CLASS: PCWSTR = w!("Nativane.Host");
const VIEW_CLASS: PCWSTR = w!("Nativane.ScrollView");
const GROUP_CLASS: PCWSTR = w!("Nativane.RadioGroup");
const LIST_CLASS: PCWSTR = w!("Nativane.List");
const ITEM_CLASS: PCWSTR = w!("Nativane.ListRow");
const RING_CLASS: PCWSTR = w!("Nativane.ListFocus");
const PAGE_CLASS: PCWSTR = w!("Nativane.Page");
const CONTAINER_CLASS: PCWSTR = w!("Nativane.Group");
pub(super) const RELAY_CLASS: PCWSTR = w!("Nativane.Relay");

/// A window that no user sees, between a dialog of another thread and its owner, see
/// [`super::files`].
pub(super) const FILES_CLASS: PCWSTR = w!("Nativane.Files");

/// Registers the classes of the windows, once per process.
pub(super) fn register() -> Result<()> {
    static RESULT: OnceLock<Result<()>> = OnceLock::new();
    let register = || {
        // SAFETY: `class` says how large it is, its name is static, and the
        // procedures are functions of this module.
        unsafe {
            let mut class = wm::WNDCLASSEXW {
                cbSize: size_of::<wm::WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: module(),
                hCursor: wm::LoadCursorW(None, wm::IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            if wm::RegisterClassExW(&class) == 0 {
                return Err(Error::from_thread());
            }
            let views = [VIEW_CLASS, LIST_CLASS, ITEM_CLASS, RING_CLASS];
            let others =
                views
                    .into_iter()
                    .chain([GROUP_CLASS, PAGE_CLASS, CONTAINER_CLASS, SHELL_CLASS]);
            for name in others {
                class.lpszClassName = name;
                if wm::RegisterClassExW(&class) == 0 {
                    return Err(Error::from_thread());
                }
            }
            class.lpfnWndProc = Some(super::host::procedure);
            class.lpszClassName = HOST_CLASS;
            if wm::RegisterClassExW(&class) == 0 {
                return Err(Error::from_thread());
            }
            class.lpfnWndProc = Some(super::host::relay_procedure);
            class.lpszClassName = RELAY_CLASS;
            if wm::RegisterClassExW(&class) == 0 {
                return Err(Error::from_thread());
            }
            class.lpfnWndProc = Some(super::files::procedure);
            class.lpszClassName = FILES_CLASS;
            if wm::RegisterClassExW(&class) == 0 {
                return Err(Error::from_thread());
            }
            Ok(())
        }
    };
    RESULT.get_or_init(register).clone()
}

/// Makes a window that is not shown yet. It is told nothing before the backend
/// knows it.
pub(crate) fn create_window(class: Class) -> Result<HWND> {
    register()?;
    let (style, extended) = class.styles();
    let place = wm::CW_USEDEFAULT;
    let (x, size) = match class {
        Class::Window => (place, place),
        Class::Dialog | Class::Message | Class::Embedded | Class::Hub => (0, 0),
    };
    // SAFETY: the class is registered, and its name and the title are static.
    let window = unsafe {
        wm::CreateWindowExW(
            extended,
            CLASS,
            w!(""),
            style,
            x,
            x,
            size,
            size,
            None,
            None,
            Some(module()),
            None,
        )
    }?;
    // Shows the focus from the start only if the user has started the
    // application with the keyboard, as in a dialog.
    let cues = wm::UIS_INITIALIZE as usize;
    // SAFETY: the message has no pointers.
    unsafe { wm::SendMessageW(window, wm::WM_CHANGEUISTATE, Some(WPARAM(cues)), None) };
    Ok(window)
}

/// Makes a window of a class over another one, which may be of another thread, in the middle
/// of it. It is never shown.
pub(super) fn create_window_over(class: PCWSTR, owner: HWND) -> Result<HWND> {
    register()?;
    let (x, y) = super::place_over(owner, (0, 0));
    // SAFETY: the class is registered, and its name and the title are static.
    unsafe {
        wm::CreateWindowExW(
            Default::default(),
            class,
            w!(""),
            wm::WS_POPUP,
            x,
            y,
            0,
            0,
            Some(owner),
            None,
            Some(module()),
            None,
        )
    }
}

/// What a control is for Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sort {
    Label {
        wraps: bool,
    },
    Button,
    Checkbox,
    /// A check box that is drawn here, whole.
    Toggle,
    TextInput,
    TextArea {
        wraps: bool,
    },
    /// A text that scrolls, and that nobody can change.
    LongText,
    Select,
    Separator,
    /// A trackbar.
    Slider,
    ProgressBar,
    /// A text without a text, which the backend draws. The mouse goes through it.
    Image,
    /// A list view that asks for the texts of its rows.
    Table,
    /// The tab control of Tabs.
    Tabs,
    /// The window around a page of them.
    Page,
    /// The window around the content of a NativeHost.
    Host,
    /// The window around what a ScrollView scrolls. [`view::set_axis`] gives it its
    /// bar.
    View,
    /// The window around the buttons of a RadioGroup.
    Group,
    /// One of those buttons.
    Radio,
    /// The window of a List, which has the rows in it.
    List,
    /// The window around a row.
    Item,
    /// The line of the focus over the rows. The mouse goes through it, as it is disabled.
    Ring,
    /// The window of a container with a name.
    Container,
}

impl Sort {
    /// The class and its styles.
    fn class(self) -> (PCWSTR, u32, wm::WINDOW_EX_STYLE) {
        let none = wm::WINDOW_EX_STYLE(0);
        let button = |kind: i32| (kind | wm::BS_NOTIFY) as u32 | wm::WS_TABSTOP.0;
        match self {
            Sort::Label { wraps } => (w!("Static"), label_kind(wraps) | SS_NOPREFIX.0, none),
            Sort::Button => (w!("Button"), button(wm::BS_PUSHBUTTON), none),
            Sort::Checkbox | Sort::Toggle => (w!("Button"), button(wm::BS_AUTOCHECKBOX), none),
            Sort::TextInput => {
                let style = (wm::ES_LEFT | wm::ES_AUTOHSCROLL) as u32 | wm::WS_TABSTOP.0;
                (w!("Edit"), style, wm::WS_EX_CLIENTEDGE)
            }
            Sort::TextArea { wraps } => {
                let style = (wm::ES_MULTILINE | wm::ES_WANTRETURN | wm::ES_AUTOVSCROLL) as u32;
                let style = style | wm::WS_VSCROLL.0 | wm::WS_TABSTOP.0;
                // It breaks the lines where it cannot scroll sideways.
                let sideways = wm::ES_AUTOHSCROLL as u32 | wm::WS_HSCROLL.0;
                let style = style | if wraps { 0 } else { sideways };
                (w!("Edit"), style, wm::WS_EX_CLIENTEDGE)
            }
            Sort::LongText => {
                let style = (wm::ES_MULTILINE | wm::ES_READONLY | wm::ES_AUTOVSCROLL) as u32;
                let style = style | wm::WS_VSCROLL.0 | wm::WS_TABSTOP.0;
                (w!("Edit"), style, none)
            }
            Sort::Select => {
                // With a scroll bar in the list, if it is long.
                let style = (wm::CBS_DROPDOWNLIST | wm::CBS_HASSTRINGS) as u32;
                let style = style | wm::WS_VSCROLL.0 | wm::WS_TABSTOP.0;
                (w!("ComboBox"), style, none)
            }
            Sort::Separator => (w!("Static"), 0, none),
            // With ticks on both sides the thumb is in the middle, and there
            // are none.
            Sort::Slider => {
                // Its background is that which it asks the window for, as a label
                // does: with `TBS_TRANSPARENTBKGND` a picture of it is empty.
                let style = TBS_HORZ | TBS_NOTICKS | TBS_BOTH | TBS_FIXEDLENGTH;
                (TRACKBAR_CLASSW, style | wm::WS_TABSTOP.0, none)
            }
            Sort::ProgressBar => (PROGRESS_CLASSW, 0, none),
            Sort::Image => (w!("Static"), 0, none),
            // Without a border, like the list in the window of a folder. What is
            // selected is shown also without the focus.
            Sort::Table => {
                let style = LVS_REPORT | LVS_OWNERDATA | LVS_SHOWSELALWAYS | LVS_SINGLESEL;
                (WC_LISTVIEWW, style | wm::WS_TABSTOP.0, none)
            }
            Sort::Tabs => (
                WC_TABCONTROLW,
                wm::WS_CLIPCHILDREN.0 | wm::WS_TABSTOP.0,
                none,
            ),
            Sort::Page => (PAGE_CLASS, wm::WS_CLIPCHILDREN.0, wm::WS_EX_CONTROLPARENT),
            // The flag has Tab go into it.
            Sort::Host => (HOST_CLASS, wm::WS_CLIPCHILDREN.0, wm::WS_EX_CONTROLPARENT),
            Sort::View => (VIEW_CLASS, wm::WS_CLIPCHILDREN.0, wm::WS_EX_CONTROLPARENT),
            Sort::List => {
                let style = wm::WS_CLIPCHILDREN.0 | wm::WS_VSCROLL.0;
                (LIST_CLASS, style, wm::WS_EX_CONTROLPARENT)
            }
            Sort::Item => (ITEM_CLASS, wm::WS_CLIPCHILDREN.0, wm::WS_EX_CONTROLPARENT),
            Sort::Ring => (RING_CLASS, wm::WS_DISABLED.0, none),
            Sort::Container => {
                let style = wm::WS_CLIPCHILDREN.0;
                (CONTAINER_CLASS, style, wm::WS_EX_CONTROLPARENT)
            }
            // The flag has Tab go into it.
            Sort::Group => (GROUP_CLASS, wm::WS_CLIPCHILDREN.0, wm::WS_EX_CONTROLPARENT),
            // Only one of a group gets `WS_TABSTOP`. It is shown from the start, as
            // its group is what is shown and hidden.
            Sort::Radio => {
                let style = (wm::BS_RADIOBUTTON | wm::BS_NOTIFY) as u32 | wm::WS_VISIBLE.0;
                (w!("Button"), style, none)
            }
        }
    }

    /// What it does differently than Windows has it.
    fn procedure(self) -> SUBCLASSPROC {
        match self {
            Sort::Label { .. } | Sort::Host | Sort::View | Sort::Group => None,
            Sort::List | Sort::Item | Sort::Ring | Sort::Page | Sort::Container => None,
            Sort::Tabs => Some(tabs::tabs_procedure),
            Sort::Radio => Some(radio::radio_procedure),
            Sort::Button | Sort::Checkbox => Some(button_procedure),
            Sort::Toggle => Some(toggle_procedure),
            Sort::Separator => Some(separator_procedure),
            Sort::Slider => Some(range::slider_procedure),
            Sort::ProgressBar => None,
            Sort::Image => Some(image_procedure),
            Sort::Table => Some(table::table_procedure),
            Sort::TextInput => Some(edit_procedure),
            Sort::TextArea { .. } => Some(area::area_procedure),
            Sort::LongText => Some(long_text_procedure),
            Sort::Select => Some(select::select_procedure),
        }
    }
}

/// Makes a control without a text. Windows refuses to make some with a long one,
/// which [`set_text`](super::set_text) can give them.
pub(crate) fn create_control(
    styles: &Styles,
    window: HWND,
    sort: Sort,
    is_enabled: bool,
) -> Result<HWND> {
    create_shown(styles, window, sort, is_enabled, false)
}

/// The same with a control that may be shown at once, still without a size.
pub(crate) fn create_shown(
    styles: &Styles,
    window: HWND,
    sort: Sort,
    is_enabled: bool,
    is_visible: bool,
) -> Result<HWND> {
    let (class, own, extended) = sort.class();
    let disabled = if is_enabled { 0 } else { wm::WS_DISABLED.0 };
    let shown = if is_visible { wm::WS_VISIBLE.0 } else { 0 };
    let style = wm::WS_CHILD.0 | wm::WS_CLIPSIBLINGS.0 | own | disabled | shown;
    let _active = styles.activate();
    if matches!(sort, Sort::Slider | Sort::ProgressBar) {
        range::register();
    }
    // SAFETY: the class is registered, and its name and the text are static.
    let control = unsafe {
        wm::CreateWindowExW(
            wm::WS_EX_NOPARENTNOTIFY | extended,
            class,
            w!(""),
            wm::WINDOW_STYLE(style),
            0,
            0,
            0,
            0,
            Some(window),
            None,
            Some(module()),
            None,
        )
    }?;
    if let Some(procedure) = sort.procedure() {
        // SAFETY: the procedure is a function of this module. It takes itself
        // out when the control goes.
        let _ = unsafe { SetWindowSubclass(control, Some(procedure), 1, 0) };
    }
    Ok(control)
}

/// Makes a control for the application, in no window yet, with this style besides
/// that of a child. `size` gives its size in physical pixels at a scale.
pub(crate) fn create_free_control(
    class: &str,
    text: &str,
    style: wm::WINDOW_STYLE,
    size: impl FnOnce(u32) -> (i32, i32),
) -> Result<HWND> {
    let styles = Styles::new()?;
    let relay = super::host::relay()?;
    let (class, text) = (wide(class), wide(text));
    let _active = styles.activate();
    // Not this module, which may be a library: Windows looks for a class that is
    // not global with the module that has registered it, and that of the program
    // is the one that it can be expected of.
    // SAFETY: asks for the module of the program.
    let program = unsafe { GetModuleHandleW(None) }?;
    // SAFETY: the texts end with a zero and live until the call returns.
    let control = unsafe {
        wm::CreateWindowExW(
            wm::WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR(text.as_ptr()),
            wm::WS_CHILD | wm::WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            Some(relay),
            None,
            Some(program.into()),
            None,
        )
    }?;
    super::take_out(control);
    let (width, height) = size(super::dpi(control));
    super::size_window(control, None, (width, height));
    Ok(control)
}

/// Puts a message into the queue of a window's thread, from any thread. `false`
/// if the queue is full or the window is gone.
pub(crate) fn post(window: HWND, message: u32) -> bool {
    // SAFETY: the message has no pointers.
    unsafe { wm::PostMessageW(Some(window), POSTED + message, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// The same for a thread that may be in a loop which takes only some messages out of the
/// queue. This one never goes there: Windows hands it on as soon as the thread looks for any.
/// Does not wait for that. Not for the thread of the window, which would have it at once.
#[cfg(feature = "host-input")]
pub(super) fn send_from_outside(window: HWND, message: u32) -> bool {
    // SAFETY: the message has no pointers.
    unsafe { wm::SendNotifyMessageW(window, POSTED + message, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Has the window told [`Message::Timer`] once there is nothing else to do, after
/// the shortest time that Windows knows for this.
pub(crate) fn start_timer(window: HWND) {
    // SAFETY: the timer belongs to a window, and has no function of its own.
    unsafe { wm::SetTimer(Some(window), 1, wm::USER_TIMER_MINIMUM, None) };
}

pub(crate) fn stop_timer(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::KillTimer(Some(window), 1) };
}

/// A loop of Windows itself, in which the user moves or resizes a window, has a
/// menu open or drags a scroll bar.
pub(crate) struct Modal(HWND);

impl Modal {
    /// That of this thread.
    pub fn current() -> Option<Modal> {
        let mut info = wm::GUITHREADINFO {
            cbSize: size_of::<wm::GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` says how large it is, and is there for the call to
        // write into.
        unsafe {
            let thread = windows::Win32::System::Threading::GetCurrentThreadId();
            wm::GetGUIThreadInfo(thread, &mut info).ok()?;
        }
        let windows = [info.hwndMoveSize, info.hwndMenuOwner, info.hwndCapture];
        windows.into_iter().find(|w| !w.is_invalid()).map(Modal)
    }

    /// Ends it, as if the user had pressed Escape.
    pub fn cancel(self) {
        // SAFETY: the message has no pointers.
        let _ = unsafe { wm::PostMessageW(Some(self.0), wm::WM_CANCELMODE, WPARAM(0), LPARAM(0)) };
    }
}
