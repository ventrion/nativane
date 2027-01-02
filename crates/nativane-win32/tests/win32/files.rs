//! An OpenDialog and a SaveDialog with the dialogs of Windows and the keyboard of a user.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::run_until;
use nativane_win32::windows::Win32::Foundation::{
    CloseHandle, GENERIC_READ, HWND, LPARAM, LRESULT, WPARAM,
};
use nativane_win32::windows::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_CREATION_DISPOSITION, FILE_SHARE_READ,
    OPEN_EXISTING,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, VK_ESCAPE, VK_RETURN, VK_Y,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{self as windows_of, BOOL, HSTRING, w};

use crate::support::{PATIENCE, Ui, content, handled};
use crate::user::{bring_to_front, click_elsewhere, middle, press, type_text};

/// A folder with files and folders, which goes with this.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("nativane-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        for folder in ["one", "two"] {
            std::fs::create_dir_all(path.join(folder)).unwrap();
        }
        for file in ["a.txt", "b.txt"] {
            std::fs::write(path.join(file), "").unwrap();
        }
        // As the dialogs name it, without short names.
        let path = std::fs::canonicalize(path).unwrap();
        let path = path.to_str().unwrap().trim_start_matches(r"\\?\");
        Folder(path.into())
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().into()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Scene {
    pub ui: Ui,
    pub window: NodeId,
    pub input: NodeId,
}

impl Scene {
    pub fn new() -> Scene {
        let ui = Ui::new();
        let input = ui.node(WidgetKind::TextInput, &[]);
        let (window, _) = ui.window(&[input]);
        ui.length(window, PropertyId::Width, 300.0);
        ui.settle();
        bring_to_front(&ui, window);
        handled(ui.app.focus(input));
        ui.settle();
        Scene { ui, window, input }
    }

    pub fn open(&self, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        self.open_over(self.window, kind, set)
    }

    fn open_over(&self, owner: NodeId, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        let node = self.ui.node(kind, set);
        self.ui.listen(node, EventKind::Confirm);
        self.ui.listen(node, EventKind::Cancel);
        handled(self.ui.app.open(node, owner));
        node
    }

    /// The dialog of Windows, once the user can type a name in it. It has to be on the
    /// screen, not only in front with the keyboard in its field: Windows does that before
    /// it has read the folder, and uses an Escape for nothing while it reads.
    #[track_caller]
    pub fn dialog(&self) -> HWND {
        let mut found = None;
        self.ui.wait_for("the dialog of Windows is ready", || {
            found = dialogs().first().copied();
            found.is_some_and(|dialog| {
                front() == dialog && class_of(focus_in(dialog)).eq_ignore_ascii_case("edit")
            })
        });
        found.unwrap()
    }

    /// Types a name in the place of the one that is there, and presses Enter.
    #[track_caller]
    fn enter(&self, dialog: HWND, name: &str) {
        let field = focus_in(dialog);
        crate::support::select(field, 0, usize::MAX);
        type_text(name);
        self.ui.wait_for("the name", || content(field) == name);
        press(&[], VK_RETURN);
    }

    /// Opens a Dialog, a Message or a dialog for files over the window.
    fn open_in_front(&self, kind: WidgetKind) -> NodeId {
        match kind {
            WidgetKind::Dialog => self.open_dialog(),
            _ => self.open(kind, &[]),
        }
    }

    /// A Dialog with a TextInput over the window.
    fn open_dialog(&self) -> NodeId {
        let dialog = self.ui.node(WidgetKind::Dialog, &[]);
        let input = self.ui.node(WidgetKind::TextInput, &[]);
        self.ui.app.append(dialog, input).unwrap();
        handled(self.ui.app.open(dialog, self.window));
        self.ui.settle();
        dialog
    }

    /// The one dialog of Windows, which the user can use as before.
    #[track_caller]
    fn expect_usable(&self, dialog: HWND) {
        self.ui
            .wait_for("the others are gone", || dialogs() == [dialog]);
        assert_eq!(self.dialog(), dialog);
        assert!(is_enabled(dialog));
    }

    #[track_caller]
    fn expect(&self, node: NodeId, kind: EventKind, value: Option<Value>) {
        assert_eq!(self.ui.events(1), [(node, kind, value)]);
        assert!(self.ui.app.kind(node).is_err(), "it is gone");
    }

    #[track_caller]
    pub fn wait_until_it_is_gone(&self) {
        let since = Instant::now();
        let mut is_told = false;
        self.ui.wait_for("the dialog is gone", || {
            if since.elapsed() > Duration::from_secs(5) && !is_told {
                is_told = true;
                dialogs().into_iter().for_each(tell);
            }
            dialogs().is_empty()
        });
    }

    /// The user is back in the text field.
    #[track_caller]
    fn expect_the_owner_back(&self) {
        let owner = self.ui.handle(self.window);
        self.ui
            .wait_for("the owner is in front", || front() == owner);
        assert!(is_enabled(owner));
        assert!(self.ui.is_focused(self.input));
        let before = self.ui.value(self.input, PropertyId::Value);
        type_text("x");
        self.ui.wait_for("a letter", || {
            self.ui.value(self.input, PropertyId::Value) != before
        });
    }
}

pub fn front() -> HWND {
    // SAFETY: takes nothing.
    unsafe { wm::GetForegroundWindow() }
}

/// Whether there is a window that a thread with a dialog has, from its beginning on.
fn is_a_thread_there() -> bool {
    // SAFETY: takes names.
    unsafe { wm::FindWindowW(w!("Nativane.Files"), None) }.is_ok()
}

/// Says all of a window that is on the screen and should not be.
fn tell(window: HWND) {
    // SAFETY: take a handle.
    let (thread, owner) = unsafe {
        let thread = wm::GetWindowThreadProcessId(window, None);
        (thread, wm::GetWindow(window, wm::GW_OWNER))
    };
    let owner = owner.map(|owner| (owner, class_of(owner), is_enabled(owner)));
    println!(
        "left: {window:?} {:?} at {:?}, enabled {}, thread {thread}, over {owner:?}",
        content(window),
        crate::support::outer(window),
        is_enabled(window)
    );
}

fn is_enabled(window: HWND) -> bool {
    // SAFETY: takes a handle.
    unsafe { IsWindowEnabled(window) }.as_bool()
}

fn class_of(window: HWND) -> String {
    let mut class = [0; 80];
    // SAFETY: takes a handle and a place for the answer.
    let length = unsafe { wm::GetClassNameW(window, &mut class) };
    String::from_utf16_lossy(&class[..length as usize])
}

/// What has the keyboard in a window of another thread.
pub fn focus_in(window: HWND) -> HWND {
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: take a handle, and a place for the answer that says how large it is.
    let known = unsafe {
        let thread = wm::GetWindowThreadProcessId(window, None);
        wm::GetGUIThreadInfo(thread, &mut info)
    };
    known.map_or_else(|_| HWND::default(), |()| info.hwndFocus)
}

/// The dialogs of Windows of this process that are on the screen, the one in front first.
fn dialogs() -> Vec<HWND> {
    unsafe extern "system" fn note(window: HWND, found: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: the handle is one that Windows has just given, and the number is that of
        // the list below, which is there until the call has returned.
        unsafe {
            wm::GetWindowThreadProcessId(window, Some(&mut process));
            let is_ours = process == std::process::id();
            if is_ours && wm::IsWindowVisible(window).as_bool() && class_of(window) == "#32770" {
                (*(found.0 as *mut Vec<HWND>)).push(window);
            }
        }
        true.into()
    }
    let mut found = Vec::new();
    // SAFETY: the function gets the list that it expects.
    unsafe { wm::EnumWindows(Some(note), LPARAM(&raw mut found as isize)) }.unwrap();
    found
}

fn texts(all: &[&str]) -> Value {
    let all: Vec<_> = all.iter().map(ToString::to_string).collect();
    Value::Strings(all.into())
}

fn form(folder: bool, multiple: bool) -> [(PropertyId, Value); 4] {
    [
        (PropertyId::Folder, folder.into()),
        (PropertyId::Multiple, multiple.into()),
        (PropertyId::Title, "Which one?".into()),
        (PropertyId::Extensions, texts(&["txt", "md"])),
    ]
}

#[test]
fn the_user_chooses_files_and_folders_in_every_form() {
    let scene = Scene::new();
    let folder = Folder::new("choose");
    for (is_folder, names) in [(false, ["a.txt", "b.txt"]), (true, ["one", "two"])] {
        for is_multiple in [false, true] {
            let node = scene.open(WidgetKind::OpenDialog, &form(is_folder, is_multiple));
            let dialog = scene.dialog();
            assert_eq!(content(dialog), "Which one?");
            assert!(!is_enabled(scene.ui.handle(scene.window)));
            // Among files, a folder that is typed is opened.
            let count = if is_multiple && !is_folder { 2 } else { 1 };
            let paths: Vec<_> = names[..count].iter().map(|n| folder.path(n)).collect();
            if count == 2 {
                scene.enter(dialog, folder.0.to_str().unwrap());
                let field = focus_in(dialog);
                scene
                    .ui
                    .wait_for("the folder is open", || content(field).is_empty());
                scene.enter(dialog, "\"a.txt\" \"b.txt\"");
            } else {
                scene.enter(dialog, &paths[0]);
            }
            if is_folder {
                // Enter opens it, and the dialog has its name alone then. A second one
                // chooses it.
                scene.ui.wait_for("the folder is open", || {
                    content(focus_in(dialog)) == names[0]
                });
                press(&[], VK_RETURN);
            }
            let paths = Value::Strings(paths.into());
            scene.expect(node, EventKind::Confirm, Some(paths));
            scene.wait_until_it_is_gone();
            scene.expect_the_owner_back();
        }
    }
}

#[test]
fn escape_cancels_and_the_owner_has_the_keyboard_again() {
    let scene = Scene::new();
    for kind in [WidgetKind::OpenDialog, WidgetKind::SaveDialog] {
        let node = scene.open(kind, &[]);
        scene.dialog();
        press(&[], VK_ESCAPE);
        scene.expect(node, EventKind::Cancel, None);
        scene.wait_until_it_is_gone();
        scene.expect_the_owner_back();
    }
}

#[test]
fn a_name_without_an_extension_gets_the_first_one() {
    let scene = Scene::new();
    let folder = Folder::new("save");
    let cases = [
        ("new", "new.txt"),
        ("new.md", "new.md"),
        // One that Windows knows, but not the filter.
        ("new.png", "new.png"),
        // What it does not know is no extension for it.
        ("v1.2", "v1.2.txt"),
    ];
    for (typed, expected) in cases {
        let set = [
            (PropertyId::FileName, "proposed é.txt".into()),
            (PropertyId::Extensions, texts(&["txt", "md"])),
        ];
        let node = scene.open(WidgetKind::SaveDialog, &set);
        let dialog = scene.dialog();
        let field = focus_in(dialog);
        scene
            .ui
            .wait_for("the proposal", || content(field).starts_with("proposed é"));
        scene.enter(dialog, &folder.path(typed));
        let path = Value::String(folder.path(expected));
        scene.expect(node, EventKind::Confirm, Some(path));
        assert!(!Path::new(&folder.path(expected)).exists());
        scene.wait_until_it_is_gone();
    }
}

#[test]
fn a_file_is_replaced_only_if_the_user_says_so() {
    let scene = Scene::new();
    let folder = Folder::new("replace");
    let set = [(PropertyId::Extensions, texts(&["txt"]))];
    let ask = || {
        let node = scene.open(WidgetKind::SaveDialog, &set);
        let dialog = scene.dialog();
        // With the extension, a file of this name is there.
        scene.enter(dialog, &folder.path("a"));
        scene
            .ui
            .wait_for("the question of Windows", || dialogs().len() == 2);
        assert_eq!(scene.ui.take_events(), []);
        node
    };
    let node = ask();
    scene
        .ui
        .wait_for("its keyboard", || front() == dialogs()[0]);
    press(&[], VK_Y);
    let path = Value::String(folder.path("a.txt"));
    scene.expect(node, EventKind::Confirm, Some(path));
    scene.wait_until_it_is_gone();
    scene.expect_the_owner_back();

    // The application takes it back while Windows asks.
    let node = ask();
    handled(scene.ui.app.destroy(node));
    scene.wait_until_it_is_gone();
    scene.expect_the_owner_back();
    assert_eq!(scene.ui.take_events(), []);
}

#[test]
fn two_dialogs_are_answered_in_any_order_while_everything_goes_on() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let elsewhere = ui.node(WidgetKind::TextInput, &[]);
    let (other, _) = ui.window(&[elsewhere]);
    ui.settle();
    let first = scene.open(WidgetKind::OpenDialog, &[]);
    let first_dialog = scene.dialog();

    // Another Window can be operated, and a turn comes for what is posted.
    bring_to_front(ui, other);
    handled(ui.app.focus(elsewhere));
    ui.settle();
    type_text("yes");
    ui.wait_for("the other window", || {
        ui.value(elsewhere, PropertyId::Value) == "yes".into()
    });
    let poster = ui.app.poster();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || poster.post(move |_| sender.send(()).unwrap()));
    ui.wait_for("what was posted", || receiver.try_recv().is_ok());

    let second = scene.open_over(other, WidgetKind::OpenDialog, &[]);
    ui.wait_for("the second dialog", || {
        front() != first_dialog && dialogs().contains(&front())
    });
    let second_dialog = front();
    // SAFETY: takes a handle.
    let _ = unsafe { wm::SetForegroundWindow(first_dialog) };
    ui.wait_for("the first dialog", || front() == first_dialog);
    press(&[], VK_ESCAPE);
    scene.expect(first, EventKind::Cancel, None);
    ui.wait_for("the first to go", || dialogs() == [second_dialog]);
    let path = Action::SetValue("C:\\a.txt".into());
    ui.app.perform(second, &path).unwrap();
    scene.expect(second, EventKind::Confirm, Some(texts(&["C:\\a.txt"])));
    scene.wait_until_it_is_gone();
}

#[test]
fn a_dialog_goes_with_its_node_and_its_owner_at_any_moment() {
    type End = fn(&Scene, NodeId);
    let ends: [End; 3] = [
        |scene, node| handled(scene.ui.app.destroy(node)),
        |scene, _| scene.ui.app.close(scene.window).unwrap(),
        |scene, _| scene.ui.app.quit(),
    ];
    for end in ends {
        for is_up in [false, true] {
            let scene = Scene::new();
            let node = scene.open(WidgetKind::SaveDialog, &[]);
            if is_up {
                scene.dialog();
            } else {
                // Its thread has started, and there is no dialog yet.
                run_until(&scene.ui.app, &scene.ui.win32, || {
                    !scene.ui.app.is_turn_requested()
                })
                .unwrap();
            }
            end(&scene, node);
            let deadline = Instant::now() + PATIENCE;
            run_until(&scene.ui.app, &scene.ui.win32, || {
                scene.ui.app.kind(node).is_err() || Instant::now() > deadline
            })
            .unwrap();
            assert_eq!(scene.ui.take_events(), []);
            let since = Instant::now();
            drop(scene);
            assert!(since.elapsed() < Duration::from_millis(1900), "it hangs");
            assert_eq!(dialogs(), []);
            assert!(!is_a_thread_there(), "a thread is left");
        }
    }
}

/// Windows would have the owner disabled again by a dialog that is still on its way.
#[test]
fn the_owner_is_enabled_once_the_dialog_is_taken_back() {
    let scene = Scene::new();
    let owner = scene.ui.handle(scene.window);
    let node = scene.open(WidgetKind::SaveDialog, &[]);
    scene.ui.wait_for("the thread", is_a_thread_there);
    handled(scene.ui.app.destroy(node));
    scene.ui.settle();
    scene.ui.wait_for("the thread is gone", || {
        assert!(is_enabled(owner));
        !is_a_thread_there()
    });
}

#[test]
fn a_dialog_gives_way_to_a_later_message_and_comes_back() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let node = scene.open(WidgetKind::OpenDialog, &[]);
    let dialog = scene.dialog();
    let message = scene.open(WidgetKind::Message, &[]);
    ui.settle();
    let over = ui.handle(message);
    ui.wait_for("the message is in front", || front() == over);
    press(&[], VK_RETURN);
    scene.expect(message, EventKind::Confirm, None);
    ui.wait_for("the dialog is back", || front() == dialog);

    // Hidden it is closed, and one that is shown again behind a Message waits.
    ui.set(node, PropertyId::Visible, false);
    scene.wait_until_it_is_gone();
    scene.expect_the_owner_back();
    let message = scene.open(WidgetKind::Message, &[]);
    ui.settle();
    ui.set(node, PropertyId::Visible, true);
    ui.settle();
    let over = ui.handle(message);
    ui.wait_for("the message is in front", || front() == over);
    assert_eq!(dialogs(), []);
    press(&[], VK_RETURN);
    scene.expect(message, EventKind::Confirm, None);
    scene.dialog();
    press(&[], VK_ESCAPE);
    scene.expect(node, EventKind::Cancel, None);
}

/// The user can operate only the last window opened that is shown, also where the one
/// behind it is a dialog of Windows for files, which is another thread's.
#[test]
fn a_dialog_behind_another_takes_no_input() {
    let in_front = [
        WidgetKind::Message,
        WidgetKind::Dialog,
        WidgetKind::OpenDialog,
        WidgetKind::SaveDialog,
    ];
    // Also one over a Dialog, with the other over the Window.
    for (over_dialog, kind) in [false, true]
        .into_iter()
        .flat_map(|over_dialog| in_front.map(|kind| (over_dialog, kind)))
    {
        let scene = Scene::new();
        let ui = &scene.ui;
        let owner = match over_dialog {
            true => scene.open_dialog(),
            false => scene.window,
        };
        let node = scene.open_over(owner, WidgetKind::OpenDialog, &[]);
        let dialog = scene.dialog();
        let other = scene.open_in_front(kind);
        ui.settle();
        ui.wait_for("the first takes no input", || {
            !is_enabled(dialog) && front() != dialog
        });
        if kind.is_file_dialog() {
            ui.wait_for("the second", || dialogs().len() == 2);
            assert!(is_enabled(dialogs()[0]));
        }
        assert_eq!(ui.take_events(), []);
        handled(ui.app.destroy(other));
        scene.expect_usable(dialog);
        press(&[], VK_ESCAPE);
        scene.expect(node, EventKind::Cancel, None);
    }
}

#[test]
fn a_click_on_a_dialog_behind_a_message_chooses_nothing() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let node = scene.open(WidgetKind::OpenDialog, &[]);
    let dialog = scene.dialog();
    // SAFETY: takes a handle and a number.
    let cancel = unsafe { wm::GetDlgItem(Some(dialog), wm::IDCANCEL.0) }.unwrap();
    let message = scene.open(WidgetKind::Message, &[]);
    ui.settle();
    let over = ui.handle(message);
    ui.wait_for("the message is in front", || front() == over);
    // The user clicks on what is to be seen of the dialog, and presses Enter.
    click_elsewhere(middle(cancel));
    press(&[], VK_RETURN);
    scene.expect(message, EventKind::Confirm, None);
    scene.expect_usable(dialog);
    press(&[], VK_ESCAPE);
    scene.expect(node, EventKind::Cancel, None);
}

/// Windows would put it in front of the Message that was there first.
#[test]
fn a_dialog_that_is_on_its_way_stays_behind_a_message() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let node = scene.open(WidgetKind::OpenDialog, &[]);
    // Its thread has started, and there is no dialog yet.
    run_until(&ui.app, &ui.win32, || !ui.app.is_turn_requested()).unwrap();
    let message = scene.open(WidgetKind::Message, &[]);
    ui.settle();
    let over = ui.handle(message);
    let since = Instant::now();
    ui.wait_for("the message is in front", || front() == over);
    // Long enough for Windows to show a dialog.
    ui.wait_for("what comes of the other", || {
        !dialogs().is_empty() || since.elapsed() > Duration::from_secs(3)
    });
    assert!(dialogs().into_iter().all(|dialog| !is_enabled(dialog)));
    assert_eq!(front(), over);
    press(&[], VK_RETURN);
    scene.expect(message, EventKind::Confirm, None);
    scene.dialog();
    press(&[], VK_ESCAPE);
    scene.expect(node, EventKind::Cancel, None);
}

#[test]
fn a_dialog_behind_another_goes_with_its_node() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let node = scene.open(WidgetKind::SaveDialog, &[]);
    scene.dialog();
    let message = scene.open(WidgetKind::Message, &[]);
    ui.settle();
    handled(ui.app.destroy(node));
    scene.wait_until_it_is_gone();
    let over = ui.handle(message);
    ui.wait_for("the message is in front", || front() == over);
    press(&[], VK_RETURN);
    scene.expect(message, EventKind::Confirm, None);
    scene.expect_the_owner_back();
}

/// A Dialog that was hidden and is shown again was opened before the dialog for files, and
/// so comes up behind it.
#[test]
fn a_dialog_stays_in_front_of_one_that_comes_back_behind_it() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let behind = scene.open_dialog();
    let node = scene.open(WidgetKind::OpenDialog, &[]);
    let dialog = scene.dialog();
    ui.set(behind, PropertyId::Visible, false);
    ui.settle();
    ui.set(behind, PropertyId::Visible, true);
    ui.settle();
    let below = ui.handle(behind);
    ui.wait_for("it is back", || is_on_screen(below));
    assert!(!is_enabled(below));
    assert!(is_above(dialog, below));
    scene.expect_usable(dialog);
    press(&[], VK_ESCAPE);
    scene.expect(node, EventKind::Cancel, None);
}

/// Hidden means closed: what has changed meanwhile counts for the new one.
#[test]
fn a_hidden_dialog_comes_back_with_its_properties() {
    // What is hidden: the owner, or the Window that the owner is over.
    for (over_dialog, hides_window) in [(false, true), (true, false), (true, true)] {
        let scene = Scene::new();
        let ui = &scene.ui;
        let owner = match over_dialog {
            true => scene.open_dialog(),
            false => scene.window,
        };
        let set = [
            (PropertyId::Title, "First".into()),
            (PropertyId::FileName, "first.txt".into()),
        ];
        let node = scene.open_over(owner, WidgetKind::SaveDialog, &set);
        scene.dialog();
        let hidden = if hides_window { scene.window } else { owner };
        ui.set(hidden, PropertyId::Visible, false);
        scene.wait_until_it_is_gone();
        ui.set(node, PropertyId::Title, "Again");
        ui.set(node, PropertyId::FileName, "second.txt");
        ui.set(hidden, PropertyId::Visible, true);
        ui.settle();
        let dialog = scene.dialog();
        assert_eq!(content(dialog), "Again");
        ui.wait_for("the name", || {
            content(focus_in(dialog)).starts_with("second")
        });
        handled(ui.app.destroy(node));
        scene.wait_until_it_is_gone();
        assert_eq!(ui.take_events(), []);
    }
}

/// Keeps the thread of a window from handling anything, as a server does that does not
/// answer, until this is dropped, or for a while at most.
struct Hang {
    hook: wm::HHOOK,
    release: Sender<()>,
}

/// What a thread that is to hang waits for.
static HELD: Mutex<Option<Receiver<()>>> = Mutex::new(None);
static IS_HANGING: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn hold_on(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let release = HELD.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(release) = release {
        IS_HANGING.store(true, Ordering::SeqCst);
        // Ends also with the test.
        let _ = release.recv_timeout(Duration::from_secs(6));
    }
    // SAFETY: passes on what Windows has called this with.
    unsafe { wm::CallNextHookEx(None, code, wparam, lparam) }
}

impl Hang {
    #[track_caller]
    fn new(ui: &Ui, window: HWND) -> Hang {
        let (release, held) = channel();
        IS_HANGING.store(false, Ordering::SeqCst);
        // SAFETY: the function has the signature of such a hook, and the thread is one of
        // this process.
        let hook = unsafe {
            let thread = wm::GetWindowThreadProcessId(window, None);
            wm::SetWindowsHookExW(wm::WH_GETMESSAGE, Some(hold_on), None, thread)
        };
        let hook = hook.unwrap();
        *HELD.lock().unwrap_or_else(PoisonError::into_inner) = Some(held);
        crate::support::post(window, wm::WM_NULL, 0, 0);
        ui.wait_for("the thread hangs", || IS_HANGING.load(Ordering::SeqCst));
        Hang { hook, release }
    }
}

impl Drop for Hang {
    fn drop(&mut self) {
        let _ = self.release.send(());
        // SAFETY: the hook is the one of this.
        let _ = unsafe { wm::UnhookWindowsHookEx(self.hook) };
    }
}

#[test]
fn a_dialog_that_hangs_keeps_nothing_waiting_as_it_is_taken_back() {
    for closes_owner in [false, true] {
        let scene = Scene::new();
        let ui = &scene.ui;
        // Not the only one, with which the application would end.
        let input = ui.node(WidgetKind::TextInput, &[]);
        let (owner, _) = ui.window(&[input]);
        ui.settle();
        bring_to_front(ui, owner);
        let node = scene.open_over(owner, WidgetKind::OpenDialog, &[]);
        let dialog = scene.dialog();
        let hang = Hang::new(ui, dialog);
        let since = Instant::now();
        if closes_owner {
            ui.app.close(owner).unwrap();
        } else {
            handled(ui.app.destroy(node));
        }
        ui.settle();
        let took = since.elapsed();
        assert!(
            took < Duration::from_secs(2),
            "closing its owner: {closes_owner}, took {took:?}"
        );
        assert_eq!(ui.app.kind(node).ok(), None);
        drop(hang);
        scene.wait_until_it_is_gone();
        assert_eq!(ui.take_events(), []);
        if !closes_owner {
            let owner = ui.handle(owner);
            ui.wait_for("the owner is in front", || front() == owner);
            assert!(is_enabled(owner));
        }
    }
}

#[test]
fn a_path_longer_than_260_characters_arrives_in_a_form_that_opens() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let folder = Folder::new("long");
    let deep = ["a", "b", "c"].map(|letter| letter.repeat(100)).join(r"\");
    std::fs::create_dir_all(folder.0.join(&deep)).unwrap();
    // Names that have short ones, with other extensions.
    let names = ["a first long name.document", "a second long name.markdown"];
    let paths = names.map(|name| folder.path(&format!(r"{deep}\{name}")));
    for path in &paths {
        std::fs::write(path, "").unwrap();
        assert!(path.len() > 300, "{path}");
    }
    let new = folder.path(&format!(r"{deep}\a name that is new.document"));
    let quoted = format!("\"{}\" \"{}\"", names[0], names[1]);
    let cases: [(WidgetKind, bool, &str, Vec<&String>); 4] = [
        (WidgetKind::OpenDialog, false, names[0], vec![&paths[0]]),
        (
            WidgetKind::OpenDialog,
            true,
            &quoted,
            vec![&paths[0], &paths[1]],
        ),
        (
            WidgetKind::SaveDialog,
            false,
            "a name that is new.document",
            vec![&new],
        ),
        (WidgetKind::SaveDialog, false, names[1], vec![&paths[1]]),
    ];
    for (kind, is_multiple, name, expected) in cases {
        let set: &[_] = match kind {
            WidgetKind::OpenDialog => &[(PropertyId::Multiple, is_multiple.into())],
            _ => &[],
        };
        let node = scene.open(kind, set);
        let dialog = scene.dialog();
        // The field takes no more than 260 characters, so the user opens one folder
        // after the other.
        for part in std::iter::once(folder.0.to_str().unwrap()).chain(deep.split('\\')) {
            let field = focus_in(dialog);
            let before = content(field);
            scene.enter(dialog, part);
            ui.wait_for("the folder is open", || {
                let now = content(focus_in(dialog));
                now.is_empty() || now == before
            });
        }
        scene.enter(dialog, name);
        if name == names[1] {
            ui.wait_for("the question of Windows", || dialogs().len() == 2);
            ui.wait_for("its keyboard", || front() == dialogs()[0]);
            press(&[], VK_Y);
        }
        let events = ui.events(1);
        let [(chooser, EventKind::Confirm, Some(value))] = &events[..] else {
            panic!("{events:?}");
        };
        assert_eq!(*chooser, node);
        assert!(ui.app.kind(node).is_err(), "it is gone");
        let given = match value {
            Value::String(one) => vec![one.to_string()],
            Value::Strings(all) => all.to_vec(),
            other => panic!("{other:?}"),
        };
        // What the application does with it: the file that a SaveDialog names is made.
        for path in &given {
            let disposition =
                if *path.rsplit('\\').next().unwrap() == *"a name that is new.document" {
                    CREATE_NEW
                } else {
                    OPEN_EXISTING
                };
            // This program has no manifest that makes it aware of long paths, so without
            // the prefix Windows does not open it, whatever the registry says.
            let plain = path.trim_start_matches(r"\\?\");
            assert!(open(plain, disposition).is_err(), "{plain}");
            open(path, disposition).unwrap_or_else(|error| panic!("{path}: {error}"));
        }
        let expected: Vec<_> = expected.iter().map(|p| format!(r"\\?\{p}")).collect();
        assert_eq!(given, expected);
        scene.wait_until_it_is_gone();
        scene.expect_the_owner_back();
    }
}

/// `CreateFileW` as it is: `std` would put `\\?\` before a long path itself.
fn open(path: &str, disposition: FILE_CREATION_DISPOSITION) -> windows_of::Result<()> {
    let name = HSTRING::from(path);
    // SAFETY: the name ends with a zero, and the handle is closed at once.
    unsafe {
        let file = CreateFileW(
            &name,
            GENERIC_READ.0,
            FILE_SHARE_READ,
            None,
            disposition,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )?;
        CloseHandle(file)
    }
}

fn is_on_screen(window: HWND) -> bool {
    // SAFETY: takes a handle.
    unsafe { wm::IsWindowVisible(window) }.as_bool()
}

/// Whether a window is in front of another one, among those of the screen.
fn is_above(window: HWND, other: HWND) -> bool {
    // SAFETY: takes a handle and a number.
    let next = |window: &HWND| unsafe { wm::GetWindow(*window, wm::GW_HWNDNEXT) }.ok();
    std::iter::successors(next(&window), next).any(|below| below == other)
}
