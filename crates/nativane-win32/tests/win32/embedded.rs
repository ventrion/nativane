//! A Window in a window that a program of Win32 has made, with a loop of that program.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Instant;

use nativane_core::{
    Action, ActionError, EventKind, Insets, Length, NodeId, PropertyId, UsageError, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use nativane_win32::windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_UNAWARE, GetThreadDpiAwarenessContext,
    SetThreadDpiAwarenessContext,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, IsWindowEnabled, SetFocus, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_TAB, VK_UP,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::w;
use nativane_win32::{Sizes, attach, control, sizes};

use crate::around::{Around, DEFAULT, Page, Scene, be_aware, focus, is_in, page, step, wait_for};
use crate::support::{PATIENCE, alone, client, content, is_in_menu, outer, post, thread};
use crate::user::{click, middle, press, right_click_at, type_text, wait_until};

const ESCAPED: usize = wm::IDCANCEL.0 as usize;

fn px(length: f64) -> Length {
    Length::px(length).unwrap()
}

fn is_enabled(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { IsWindowEnabled(window) }.as_bool()
}

fn enable(window: HWND, is_enabled: bool) {
    // SAFETY: takes a handle.
    let _ = unsafe { EnableWindow(window, is_enabled) };
}

fn give_focus(window: HWND) {
    // SAFETY: takes a handle.
    unsafe { SetFocus(Some(window)) }.unwrap();
}

fn is_window(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::IsWindow(Some(window)) }.as_bool()
}

fn show(window: HWND, is_shown: bool) {
    let how = if is_shown { wm::SW_SHOWNA } else { wm::SW_HIDE };
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(window, how) };
}

#[test]
fn the_program_asks_for_the_size_and_is_told_of_another_one() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    scene.around.show();
    let told = &around.state.resizes;
    let before = told.get();
    let text = "Several words that need more than one line where there is little room";
    let label = page.add(WidgetKind::Label, text);
    wait_for("the notice", || told.get() > before);
    let all = sizes(page.shell, None);
    assert!(all.natural.0 > all.least.0 && all.least.0 > 0, "{all:?}");
    let narrow = sizes(page.shell, Some(all.least.0));
    assert!(narrow.least.1 > 2 * all.least.1, "{narrow:?} {all:?}");
    // Nothing has changed.
    assert_eq!(sizes(page.shell, Some(all.least.0)), narrow);

    let before = told.get();
    page.set(label, PropertyId::Text, "Short");
    wait_for("the notice", || told.get() > before);
    assert!(sizes(page.shell, None).natural.0 < all.natural.0);
    // The place is the one that the program gives, and the frame of the Window follows.
    let (width, height) = client(around.window);
    assert_eq!(client(page.shell), (width, height - 80));
    let seen = page.observe(page.window).unwrap().frame;
    let scale = f64::from(client(page.shell).0) / seen.width;
    assert!((seen.height * scale - f64::from(height - 80)).abs() < 1.0);
    // SAFETY: takes a handle and numbers.
    unsafe {
        let flags = wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
        wm::SetWindowPos(around.window, None, 0, 0, 640, 300, flags).unwrap();
    }
    // At once, without the loop.
    let seen = page.observe(page.window).unwrap().frame;
    assert!((seen.width * scale - f64::from(client(around.window).0)).abs() < 1.0);

    let before = told.get();
    page.set(page.window, PropertyId::Visible, false);
    wait_for("the notice", || told.get() > before);
    assert_eq!(sizes(page.shell, None), Sizes::default());
}

#[test]
fn the_width_and_height_of_the_window_are_the_natural_size() {
    let _serial = alone();
    be_aware();
    let mut shell = HWND::default();
    let running = nativane_win32::start(|app| {
        let window = app.create(WidgetKind::Window)?;
        app.set(window, PropertyId::Width, px(300.0))?;
        app.set(window, PropertyId::Height, px(200.0))?;
        shell = nativane_win32::widget(app, window)?;
        assert_eq!(nativane_win32::widget(app, window), Ok(shell));
        Ok(())
    })
    .unwrap();
    // It is known when the start returns, and the window has it already.
    let natural = sizes(shell, None).natural;
    assert!(
        natural.0 >= 300 && natural.0 * 2 == natural.1 * 3,
        "{natural:?}"
    );
    assert_eq!(client(shell), natural);
    assert_eq!(sizes(shell, None).least, (0, 0));
    running.quit();
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(shell) }.unwrap();
}

#[test]
fn tab_goes_into_the_tree_and_out_again_in_both_directions() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let first = page.add(WidgetKind::TextInput, "");
    let view = page.add(WidgetKind::ScrollView, "");
    let inner = page.button(view, "inside");
    around.come_to_front();
    page.wait_shown(inner);
    // It has not taken the focus as it was shown.
    assert!(!is_in(page.shell, focus()));
    give_focus(around.edit);
    let on = |window: HWND| wait_for("the focus outside", || focus() == window);
    press(&[], VK_TAB);
    page.wait_focus(first);
    press(&[], VK_TAB);
    page.wait_focus(inner);
    press(&[], VK_TAB);
    on(around.button);
    press(&[VK_SHIFT], VK_TAB);
    page.wait_focus(inner);
    press(&[VK_SHIFT], VK_TAB);
    page.wait_focus(first);
    press(&[VK_SHIFT], VK_TAB);
    on(around.edit);
    // `focus` takes it from a control outside, and the program can give it to the window.
    page.app.focus(inner).unwrap();
    page.wait_focus(inner);
    give_focus(around.edit);
    give_focus(page.shell);
    page.wait_focus(first);
}

#[test]
fn enter_and_the_arrows_stay_in_the_tree_and_escape_leaves_it() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let input = page.add(WidgetKind::TextInput, "");
    let other = page.button(page.column, "other");
    let save = page.button(page.column, "save");
    page.set(save, PropertyId::Primary, true);
    let area = page.add(WidgetKind::TextArea, "");
    around.come_to_front();
    page.wait_shown(save);
    let commands = &around.state.commands;
    page.app.focus(input).unwrap();
    page.wait_focus(input);
    type_text("abc");
    wait_for("the text", || content(page.handle(input)) == "abc");
    press(&[], VK_RETURN);
    page.wait_click(save);
    page.app.focus(other).unwrap();
    page.wait_focus(other);
    press(&[], VK_RETURN);
    page.wait_click(other);
    // As in a Window of its own.
    press(&[VK_CONTROL], VK_RETURN);
    page.wait_click(other);
    page.app.focus(area).unwrap();
    page.wait_focus(area);
    press(&[], VK_RETURN);
    let lines = || content(page.handle(area)) == "\r\n";
    wait_for("a line", lines);
    assert_eq!(commands.take(), Vec::<usize>::new());

    for node in [input, other, area] {
        page.app.focus(node).unwrap();
        page.wait_focus(node);
        press(&[], VK_ESCAPE);
        wait_for("Escape", || !commands.borrow().is_empty());
        assert_eq!(commands.take(), [ESCAPED]);
    }
    // From the last button of the tree, the arrows do not lead to those of the program.
    page.app.focus(save).unwrap();
    page.wait_focus(save);
    for key in [VK_DOWN, VK_DOWN, VK_DOWN, VK_UP] {
        press(&[], key);
    }
    press(&[], VK_ESCAPE);
    wait_for("Escape", || !commands.borrow().is_empty());
    assert!(is_in(page.shell, focus()));
    assert_eq!(commands.take(), [ESCAPED]);

    // Outside, Enter is that of the program.
    give_focus(around.edit);
    press(&[], VK_RETURN);
    wait_for("Enter", || !commands.borrow().is_empty());
    assert_eq!(commands.take(), [DEFAULT]);
    assert!(page.clicked.borrow().is_empty());
    assert_eq!(page.closed.get(), 0);
}

#[test]
fn a_loop_that_knows_no_dialogs_has_the_keys_of_the_tree() {
    knows_no_dialogs(wm::PM_NOREMOVE);
}

/// A loop may ask for more than that the message is removed.
#[test]
fn a_loop_with_other_flags_has_the_keys_of_the_tree() {
    knows_no_dialogs(wm::PM_NOYIELD);
}

fn knows_no_dialogs(more: wm::PEEK_MESSAGE_REMOVE_TYPE) {
    let scene = Scene::new();
    scene.around.take_with(more);
    let (page, around) = (&scene.page, &scene.around);
    around.is_no_dialog();
    let input = page.add(WidgetKind::TextInput, "");
    let area = page.add(WidgetKind::TextArea, "");
    let save = page.button(page.column, "save");
    page.set(save, PropertyId::Primary, true);
    around.come_to_front();
    page.wait_shown(save);
    page.app.focus(input).unwrap();
    page.wait_focus(input);
    press(&[], VK_RETURN);
    page.wait_click(save);
    for node in [area, save, input] {
        press(&[], VK_TAB);
        page.wait_focus(node);
    }
    press(&[VK_SHIFT], VK_TAB);
    page.wait_focus(save);
    press(&[VK_SHIFT], VK_TAB);
    page.wait_focus(area);
    assert_eq!(content(page.handle(area)), "");
}

#[test]
fn the_window_closes_with_the_window_around_it() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let host = page.add(WidgetKind::NativeHost, "");
    let own = control("Static", "of the program", wm::WINDOW_STYLE(0), 50.0, 20.0).unwrap();
    attach(&page.app, host, own).unwrap();
    let order = Rc::new(Cell::new(0));
    let at_end = Rc::clone(&order);
    let closed = Rc::clone(&page.closed);
    page.running.at_end(move || at_end.set(1 + closed.get()));
    around.show();
    page.wait_shown(host);
    // As most programs do. The loop ends once nothing is posted any more, before a timer.
    around.state.is_last.set(true);
    around.destroy();
    assert!(!is_window(page.shell));
    assert_eq!(page.closed.get(), 0);
    let since = Instant::now();
    while step().is_some() {
        assert!(since.elapsed() < PATIENCE);
    }
    assert_eq!(page.closed.get(), 1);
    assert_eq!(order.get(), 2);
    assert!(!page.running.is_running());
    // It belongs to the program, and was not destroyed with the window that it was in.
    assert!(is_window(own));
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(own) }.unwrap();
}

/// The message that asks for the turn is taken, and the turn waits for its timer.
#[test]
fn the_window_closes_although_a_turn_waits_as_the_window_around_goes() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    around.show();
    page.wait_shown(page.column);
    around.state.is_last.set(true);
    let has_run = Arc::new(AtomicBool::new(false));
    let ran = Arc::clone(&has_run);
    let poster = page.app.poster();
    // Nothing else waits, so that the next message is the one that asks for the turn.
    while step() == Some(true) {}
    poster
        .post(move |_| ran.store(true, Ordering::SeqCst))
        .unwrap();
    assert_eq!(step(), Some(true));
    let waits = !has_run.load(Ordering::SeqCst);
    assert!(waits, "the turn has run already");
    around.destroy();
    let since = Instant::now();
    while step().is_some() {
        assert!(since.elapsed() < PATIENCE);
    }
    assert_eq!(page.closed.get(), 1);
}

#[test]
fn the_widget_stays_empty_when_the_application_ends_first() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let label = page.add(WidgetKind::Label, "text");
    around.come_to_front();
    page.wait_shown(label);
    let before = around.state.resizes.get();
    page.running.quit();
    assert_eq!(page.closed.get(), 1);
    assert!(!page.running.is_running());
    assert!(is_window(page.shell));
    assert_eq!(sizes(page.shell, Some(100)), Sizes::default());
    assert!(around.state.resizes.get() > before);
    // SAFETY: takes a handle, valid or not.
    let inside = unsafe { wm::GetWindow(page.shell, wm::GW_CHILD) };
    assert!(inside.is_err());
    page.running.quit();
    assert_eq!(page.closed.get(), 1);
}

#[test]
fn closing_the_window_from_a_handler_ends_the_application() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let done = page.add(WidgetKind::Button, "Done");
    let (app, window) = (page.app.clone(), page.window);
    let close = move |_: &nativane_core::Event| app.close(window).unwrap();
    let handler = page.app.set_handler(done, EventKind::Click, close);
    handler.unwrap();
    around.come_to_front();
    page.wait_shown(done);
    click(page.handle(done), 1);
    wait_for("the end", || !page.running.is_running());
    assert_eq!(page.closed.get(), 1);
    assert!(is_window(page.shell) && is_window(around.window));
}

#[test]
fn a_dialog_blocks_only_the_window_around_and_goes_with_the_page() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let other = Around::new();
    let input = page.add(WidgetKind::TextInput, "");
    around.come_to_front();
    page.wait_shown(input);
    page.app.focus(input).unwrap();
    page.wait_focus(input);
    let (dialog, accept) = page.dialog();
    let window = page.handle(dialog);
    // SAFETY: takes a handle.
    let owner = unsafe { wm::GetWindow(window, wm::GW_OWNER) };
    assert_eq!(owner, Ok(around.window));
    assert!(!is_enabled(around.window) && is_enabled(other.window));
    let [above, below] = [middle(window), middle(around.window)];
    assert!((above.x - below.x).abs() <= 2, "{above:?} {below:?}");

    // The keys of the Dialog, in the loop of the program.
    let inside = || is_in(window, focus());
    wait_for("the focus", inside);
    let first = focus();
    press(&[], VK_TAB);
    wait_for("Tab", || inside() && focus() != first);
    press(&[], VK_TAB);
    wait_for("Tab", || focus() == first);
    press(&[], VK_RETURN);
    page.wait_click(accept);
    // A message box of the program would free its window.
    enable(around.window, true);
    give_focus(around.edit);
    press(&[], VK_RETURN);
    wait_for("it is in front again", || {
        !is_enabled(around.window) && inside()
    });
    assert_eq!(around.state.commands.take(), Vec::<usize>::new());

    // It is there as long as the page can be seen.
    show(page.shell, false);
    wait_for("it goes", || {
        page.observe(dialog).is_none() && is_enabled(around.window)
    });
    show(page.shell, true);
    wait_for("it is back", || {
        page.observe(dialog).is_some() && !is_enabled(around.window)
    });
    wait_for("the focus", inside);
    press(&[], VK_ESCAPE);
    wait_for("the end of the Dialog", || !is_window(window));
    assert!(is_enabled(around.window));
    page.wait_focus(input);
}

/// What is not a window of the backend's own kind: a Message, and the dialog of Windows, which
/// is that of another thread.
#[test]
fn a_message_and_a_dialog_for_files_are_over_the_window_around() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    around.come_to_front();
    page.wait_shown(page.column);
    for kind in [WidgetKind::Message, WidgetKind::OpenDialog] {
        let dialog = page.app.create(kind).unwrap();
        page.app.open(dialog, page.window).unwrap();
        // The one in front is owned by the window around, directly or not.
        let is_over = || {
            // SAFETY: take a handle, valid or not.
            let front = unsafe { wm::GetForegroundWindow() };
            // SAFETY: the same.
            let owner = unsafe { wm::GetAncestor(front, wm::GA_ROOTOWNER) };
            front != around.window && owner == around.window && !is_enabled(around.window)
        };
        wait_for("it is over the window", is_over);
        page.app.destroy(dialog).unwrap();
        wait_for("it is gone", || is_enabled(around.window));
        wait_for("the window is in front", || {
            // SAFETY: takes nothing.
            unsafe { wm::GetForegroundWindow() == around.window }
        });
    }
}

#[test]
fn the_clipboard_answers_in_the_loop_of_the_program() {
    let scene = Scene::new();
    let page = &scene.page;
    page.app.copy_text("from the tree").unwrap();
    let pasted = Rc::new(Cell::new(false));
    let is_pasted = Rc::clone(&pasted);
    let note = move |text: String| is_pasted.set(text == "from the tree");
    page.app.paste_text(note).unwrap();
    wait_for("the text", || pasted.get());
}

#[test]
fn a_dialog_goes_with_the_window_around() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    around.show();
    let (dialog, _) = page.dialog();
    let window = page.handle(dialog);
    around.destroy();
    assert!(!is_window(window));
    wait_for("the end", || !page.running.is_running());
    assert_eq!(page.closed.get(), 1);
}

#[test]
fn two_dialogs_in_one_window_free_it_when_both_are_gone() {
    let scene = Scene::new();
    let (first, around) = (&scene.page, &scene.around);
    // Of another application, beside the first one.
    let second: Page = page();
    // SAFETY: takes handles and numbers.
    unsafe {
        wm::SetParent(second.shell, Some(around.window)).unwrap();
        wm::MoveWindow(second.shell, 200, 0, 100, 35, true).unwrap();
    }
    around.show();
    let behind = second.button(second.column, "behind");
    second.wait_shown(behind);
    let (one, _) = first.dialog();
    // Of the other application there is no node to name.
    let click = second.app.perform(behind, &Action::Click);
    assert_eq!(click, Err(ActionError::Disabled));
    let (two, _) = second.dialog();
    assert!(!is_enabled(around.window));
    first.app.close(one).unwrap();
    wait_for("the first one goes", || first.app.observe(one).is_err());
    assert!(!is_enabled(around.window));
    second.app.close(two).unwrap();
    wait_for("the second one goes", || is_enabled(around.window));
    second.running.quit();
    assert!(first.running.is_running());
    let label = first.add(WidgetKind::Label, "still there");
    first.wait_shown(label);
}

/// Another embedded Window of the same application, with a button, at the right of the
/// window around.
fn another(page: &Page, around: &Around) -> (NodeId, NodeId) {
    let window = page.app.create(WidgetKind::Window).unwrap();
    let column = page.app.create(WidgetKind::Column).unwrap();
    page.app.append(window, column).unwrap();
    let button = page.button(column, "beside");
    let shell = nativane_win32::widget(&page.app, window).unwrap();
    // SAFETY: takes handles and numbers.
    unsafe {
        wm::SetParent(shell, Some(around.window)).unwrap();
        wm::MoveWindow(shell, 200, 0, 100, 35, true).unwrap();
    }
    (window, button)
}

#[test]
fn a_dialog_over_one_embedded_window_covers_the_others_in_that_window() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    around.show();
    let (_, beside) = another(page, around);
    page.wait_shown(beside);
    let click = |button| page.app.perform(button, &Action::Click);
    assert_eq!(click(beside), Ok(()));
    page.wait_click(beside);
    let (dialog, accept) = page.dialog();
    assert_eq!(click(beside), Err(ActionError::Covered(dialog)));
    assert_eq!(click(accept), Ok(()));
    page.wait_click(accept);
    page.app.close(dialog).unwrap();
    wait_for("it is free", || is_enabled(around.window));
    assert_eq!(click(beside), Ok(()));
}

/// Windows destroys a Dialog with its owner. The loop has not run since the page has left
/// that, so it has not given the Dialog to the other window.
#[test]
fn a_page_that_moves_as_its_window_goes_leaves_the_new_one_free() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let button = page.button(page.column, "press");
    // The page is in a panel of the program, which is what moves. The shell hears nothing
    // of that.
    let panel = control("Static", "", wm::WINDOW_STYLE(0), 400.0, 200.0).unwrap();
    let put = |window: HWND, inside: HWND| {
        // SAFETY: takes handles and numbers.
        unsafe {
            wm::SetParent(window, Some(inside)).unwrap();
            wm::MoveWindow(window, 0, 40, 400, 200, true).unwrap();
        }
    };
    put(panel, around.window);
    put(page.shell, panel);
    show(panel, true);
    around.show();
    page.wait_shown(button);
    let (dialog, _) = page.dialog();
    let other = Around::new();
    other.show();
    put(panel, other.window);
    around.destroy();
    wait_for("the end of the Dialog", || {
        page.app.observe(dialog).is_err() && is_enabled(other.window)
    });
    page.wait_shown(button);
    assert_eq!(page.app.perform(button, &Action::Click), Ok(()));
    assert_eq!(page.closed.get(), 0);
}

/// As the window around the first one is, not as the one that happens to have the lowest
/// number: Windows gives the numbers of windows that are gone to new ones.
#[test]
fn it_is_dark_as_the_window_around_the_first_one_is() {
    const DARK: u32 = 0x0030_2010;
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let number = |window: HWND| window.0 as usize;
    let mut later = None;
    for _ in 0..64 {
        let window = page.app.create(WidgetKind::Window).unwrap();
        let column = page.app.create(WidgetKind::Column).unwrap();
        page.app.append(window, column).unwrap();
        let shell = nativane_win32::widget(&page.app, window).unwrap();
        later = Some((column, shell));
        if number(shell) < number(page.shell) {
            break;
        }
    }
    let (column, shell) = later.unwrap();
    let light = Around::new();
    light.take(shell);
    around.show();
    light.show();
    around.paint(DARK);
    page.wait_shown(column);
    // Its corner is its background: nothing else is there.
    let dialog = page.app.create(WidgetKind::Dialog).unwrap();
    let padded = page.app.create(WidgetKind::Column).unwrap();
    page.app.append(dialog, padded).unwrap();
    page.set(padded, PropertyId::Padding, Insets::uniform(20.0).unwrap());
    page.node(padded, WidgetKind::Label, "Text");
    page.app.open(dialog, page.window).unwrap();
    wait_for("the dialog", || page.observe(dialog).is_some());
    wait_for("a dark Dialog", || {
        page.app.request_drawing(dialog).unwrap();
        let png = page.app.capture(dialog).unwrap().png;
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let mut reader = decoder.read_info().unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut bytes).unwrap();
        bytes[0] < 0x80
    });
}

/// Where the pointer was when the loop of the test heard of it last.
static HEARD: Mutex<Option<POINT>> = Mutex::new(None);

fn heard() -> MutexGuard<'static, Option<POINT>> {
    HEARD.lock().unwrap_or_else(PoisonError::into_inner)
}

unsafe extern "system" fn hear(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: Windows calls this with a message, and it is passed on.
    unsafe {
        let message = &*(lparam.0 as *const wm::MSG);
        if message.message == wm::WM_MOUSEMOVE {
            *heard() = Some(message.pt);
        }
        wm::CallNextHookEx(None, code, wparam, lparam)
    }
}

fn pointer() -> POINT {
    let mut place = POINT::default();
    // SAFETY: takes a place for the answer.
    unsafe { wm::GetCursorPos(&mut place) }.unwrap();
    place
}

/// Alt+Space, Size, the arrows and Enter.
#[test]
fn the_keys_are_those_of_windows_while_the_user_sizes_the_window_around() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let first = page.button(page.column, "first");
    let save = page.button(page.column, "save");
    page.set(save, PropertyId::Primary, true);
    around.come_to_front();
    page.wait_shown(save);
    page.app.focus(first).unwrap();
    page.wait_focus(first);
    let width = || outer(around.window).right - outer(around.window).left;
    let before = width();
    // SAFETY: the function has the signature of such a hook, and the thread is this one.
    let hook = unsafe { wm::SetWindowsHookExW(wm::WH_GETMESSAGE, Some(hear), None, thread()) };
    let mut last = pointer();
    post(around.window, wm::WM_SYSCOMMAND, wm::SC_SIZE as usize, 0);
    // Windows runs the loop while it lasts. It puts the pointer into the middle of the window,
    // and elsewhere with each arrow. The edge follows what the loop hears of that, which may
    // come after a key that is pressed at once, and the edge is where the pointer was then.
    let user = std::thread::spawn(move || {
        be_aware();
        for key in [VK_RIGHT, VK_RIGHT, VK_RETURN] {
            wait_until("the loop knows where the pointer is", || {
                let now = pointer();
                now != last && *heard() == Some(now)
            });
            last = pointer();
            press(&[], key);
        }
        // Ends the loop if it has not got Enter.
        press(&[], VK_ESCAPE);
    });
    let commands = &around.state.commands;
    wait_for("Escape", || !commands.borrow().is_empty());
    user.join().unwrap();
    // SAFETY: the hook is the one from above.
    unsafe { wm::UnhookWindowsHookEx(hook.unwrap()) }.unwrap();
    assert!(width() > before, "{} {before}", width());
    assert!(page.has_focus(first));
    assert!(page.clicked.borrow().is_empty());
}

#[test]
fn what_is_around_it_disables_and_hides_the_tree() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let button = page.button(page.column, "press");
    around.show();
    page.wait_shown(button);
    let click = || page.app.perform(button, &Action::Click);
    for window in [page.shell, around.window] {
        enable(window, false);
        assert_eq!(click(), Err(ActionError::Disabled));
        enable(window, true);
        assert_eq!(click(), Ok(()));
        show(window, false);
        assert!(page.observe(button).is_none());
        assert_eq!(click(), Err(ActionError::Hidden));
        show(window, true);
    }
    let size = Action::Resize {
        width: Some(100.0),
        height: None,
    };
    for action in [size, Action::Close] {
        let answer = page.app.perform(page.window, &action);
        assert_eq!(answer, Err(ActionError::Unsupported));
    }
    let visible = page.app.property(button, PropertyId::Visible);
    assert_eq!(visible, Ok(true.into()));
}

/// Its colours are asked for at the corner, and its Dialog is over the new one.
#[test]
fn it_moves_to_another_window_and_looks_as_it_is_there() {
    const DARK: u32 = 0x0030_2010;
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let label = page.add(WidgetKind::Label, "Text");
    page.app
        .set(
            page.column,
            PropertyId::Padding,
            Insets::uniform(20.0).unwrap(),
        )
        .unwrap();
    around.show();
    page.wait_shown(label);
    let seen = || page.colors();
    wait_for("the colour of the window", || seen().0 == [0xff; 3]);
    let other = Around::new();
    other.state.color.set(DARK);
    other.show();
    let (dialog, _) = page.dialog();
    other.take(page.shell);
    wait_for("the dark colour", || {
        let (corner, _, brightest) = seen();
        (corner, brightest) == ([0x10, 0x20, 0x30], 0xff)
    });
    wait_for("the Dialog follows", || {
        // SAFETY: takes a handle.
        let owner = unsafe { wm::GetWindow(page.handle(dialog), wm::GW_OWNER) };
        owner == Ok(other.window) && is_enabled(around.window) && !is_enabled(other.window)
    });
    page.app.close(dialog).unwrap();
    // The window is painted anew in another colour.
    other.paint(0x00f0_f0f0);
    wait_for("the light colour", || seen().0 == [0xf0; 3]);
    page.running.quit();
}

#[test]
fn turns_run_in_a_loop_of_windows() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let label = page.add(WidgetKind::Label, "waits");
    around.show();
    page.wait_shown(label);
    let poster = page.app.poster();
    let (send, is_open) = mpsc::channel();
    let work = std::thread::spawn(move || {
        let since = Instant::now();
        // SAFETY: the names are static.
        let find =
            || unsafe { wm::FindWindowW(w!("#32770"), w!("A message box of the program")) }.ok();
        let found = loop {
            if let Some(found) = find() {
                break found.0 as isize;
            }
            assert!(since.elapsed() < PATIENCE, "no message box");
            std::thread::yield_now();
        };
        let done = poster.post(move |app| {
            app.set(label, PropertyId::Text, "done").unwrap();
            send.send(()).unwrap();
        });
        done.unwrap();
        let is_done = is_open.recv_timeout(PATIENCE).is_ok();
        let found = HWND(found as *mut _);
        // SAFETY: the message has no pointers.
        let _ = unsafe {
            let none = (Default::default(), Default::default());
            wm::PostMessageW(Some(found), wm::WM_CLOSE, none.0, none.1)
        };
        is_done
    });
    // SAFETY: the texts are static.
    unsafe {
        {
            let title = w!("A message box of the program");
            wm::MessageBoxW(Some(around.window), w!("Text"), title, wm::MB_OK)
        }
    };
    assert!(work.join().unwrap());
    wait_for("the text", || content(page.handle(label)) == "done");
}

#[test]
fn a_context_menu_opens_and_its_keys_are_its_own() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let button = page.button(page.column, "with a menu");
    let menu = page.app.create(WidgetKind::Menu).unwrap();
    let item = page.app.create(WidgetKind::MenuItem).unwrap();
    page.set(item, PropertyId::Text, "Item");
    page.app.append(menu, item).unwrap();
    let chosen = Rc::new(Cell::new(0));
    let count = Rc::clone(&chosen);
    let note = move |_: &nativane_core::Event| count.set(count.get() + 1);
    page.app.set_handler(item, EventKind::Click, note).unwrap();
    page.app.set_context_menu(button, Some(menu)).unwrap();
    around.come_to_front();
    page.wait_shown(button);
    right_click_at(middle(page.handle(button)));
    let own = thread();
    // Windows runs the loop while it is open.
    let user = std::thread::spawn(move || {
        let since = Instant::now();
        while !is_in_menu(own) {
            assert!(since.elapsed() < PATIENCE, "no menu");
            std::thread::yield_now();
        }
        press(&[], VK_DOWN);
        press(&[], VK_RETURN);
    });
    wait_for("the choice", || chosen.get() == 1);
    user.join().unwrap();
    assert!(page.clicked.borrow().is_empty());
}

#[test]
fn a_menu_of_the_window_is_not_shown() {
    let scene = Scene::new();
    let (page, around) = (&scene.page, &scene.around);
    let menu = page.node(page.window, WidgetKind::Menu, "File");
    let item = page.node(menu, WidgetKind::MenuItem, "Save");
    let label = page.add(WidgetKind::Label, "text");
    around.show();
    page.wait_shown(label);
    let answer = page.app.perform(item, &Action::Click);
    assert!(answer.is_err(), "{answer:?}");
    assert_eq!(client(page.handle(page.window)), client(page.shell));
}

#[test]
fn what_cannot_be_embedded_is_refused() {
    let scene = Scene::new();
    let page = &scene.page;
    let widget = |node: NodeId| nativane_win32::widget(&page.app, node);
    let is_refused = |answer| matches!(answer, Err(UsageError::NotEmbeddable(_)));
    assert!(is_refused(widget(page.column)));
    let own = page.app.create(WidgetKind::Window).unwrap();
    wait_for("the window", || page.observe(own).is_some());
    assert!(is_refused(widget(own)));
    page.app.close(own).unwrap();
    assert_eq!(widget(page.window), Ok(page.shell));
    // One whose shell nobody has put anywhere closes like any other.
    let unused = page.app.create(WidgetKind::Window).unwrap();
    let shell = widget(unused).unwrap();
    page.app.destroy(unused).unwrap();
    wait_for("it is empty", || {
        // SAFETY: takes a handle.
        unsafe { wm::GetWindow(shell, wm::GW_CHILD) }.is_err()
    });
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(shell) }.unwrap();
}

#[test]
fn an_interface_that_cannot_be_built_leaves_an_empty_widget() {
    let _serial = alone();
    let mut shell = HWND::default();
    let result = nativane_win32::start(|app| {
        let window = app.create(WidgetKind::Window)?;
        shell = nativane_win32::widget(app, window)?;
        Err("no".into())
    });
    assert!(result.is_err());
    assert_eq!(sizes(shell, None), Sizes::default());
    // SAFETY: takes a handle.
    unsafe { wm::DestroyWindow(shell) }.unwrap();
}

/// The scale is that of the program. Windows does not let a window into one of another
/// awareness.
#[test]
fn the_awareness_of_the_scale_is_that_of_the_thread() {
    let _serial = alone();
    // SAFETY: takes a constant.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE) };
    let around = Around::new();
    let first = page();
    // SAFETY: takes numbers.
    let now = unsafe { GetThreadDpiAwarenessContext() };
    // SAFETY: the same.
    assert!(unsafe { AreDpiAwarenessContextsEqual(now, DPI_AWARENESS_CONTEXT_UNAWARE) }.as_bool());
    around.take(first.shell);
    around.show();
    let label = first.add(WidgetKind::Label, "text");
    first.wait_shown(label);
    be_aware();
    let second = page();
    // SAFETY: takes handles.
    let answer = unsafe { wm::SetParent(second.shell, Some(around.window)) };
    assert!(answer.is_err(), "{answer:?}");
    second.running.quit();
    first.running.quit();
    let place = outer(around.window);
    assert!(place.right > place.left);
}
