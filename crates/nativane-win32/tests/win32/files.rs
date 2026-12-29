//! An OpenDialog and a SaveDialog with the dialogs of Windows and the keyboard of a user.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::run_until;
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, VK_ESCAPE, VK_RETURN, VK_Y,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{BOOL, w};

use crate::support::{PATIENCE, Ui, content, handled};
use crate::user::{bring_to_front, press, type_text};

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

struct Scene {
    ui: Ui,
    window: NodeId,
    input: NodeId,
}

impl Scene {
    fn new() -> Scene {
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

    fn open(&self, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        self.open_over(self.window, kind, set)
    }

    fn open_over(&self, owner: NodeId, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        let node = self.ui.node(kind, set);
        self.ui.listen(node, EventKind::Confirm);
        self.ui.listen(node, EventKind::Cancel);
        handled(self.ui.app.open(node, owner));
        node
    }

    /// The dialog of Windows, once the user can type a name in it.
    #[track_caller]
    fn dialog(&self) -> HWND {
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

    #[track_caller]
    fn expect(&self, node: NodeId, kind: EventKind, value: Option<Value>) {
        assert_eq!(self.ui.events(1), [(node, kind, value)]);
        assert!(self.ui.app.kind(node).is_err(), "it is gone");
    }

    #[track_caller]
    fn wait_until_it_is_gone(&self) {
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

fn front() -> HWND {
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
fn focus_in(window: HWND) -> HWND {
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
            // A folder that is typed is chosen where folders can be, and else opened.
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

/// Not to be kept: what a dialog that does not answer does to the other windows.
#[test]
fn measure_a_dialog_that_hangs() {
    use nativane_win32::windows::Win32::System::Threading::{
        OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME,
    };
    use std::io::Write as _;
    let folder = Folder::new("measure");
    let scene = Scene::new();
    let ui = &scene.ui;
    for typed in ["v1.2", "x.foo", "dot."] {
        let set = [(PropertyId::Extensions, texts(&["txt", "md"]))];
        scene.open(WidgetKind::SaveDialog, &set);
        let dialog = scene.dialog();
        scene.enter(dialog, &folder.path(typed));
        let _ = writeln!(std::io::stderr(), "MEASURED {typed} {:?}", ui.events(1));
        scene.wait_until_it_is_gone();
    }
    let elsewhere = ui.node(WidgetKind::TextInput, &[]);
    let (other, _) = ui.window(&[elsewhere]);
    ui.settle();
    scene.open(WidgetKind::OpenDialog, &[]);
    let dialog = scene.dialog();
    bring_to_front(ui, other);
    handled(ui.app.focus(elsewhere));
    ui.settle();
    let thread = unsafe { wm::GetWindowThreadProcessId(dialog, None) };
    let start = Instant::now();
    unsafe { SuspendThread(OpenThread(THREAD_SUSPEND_RESUME, false, thread).unwrap()) };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        unsafe { ResumeThread(OpenThread(THREAD_SUSPEND_RESUME, false, thread).unwrap()) };
    });
    let (sender, receiver) = std::sync::mpsc::channel();
    let _ = ui.app.poster().post(move |_| sender.send(()).unwrap());
    ui.wait_for("posted", || receiver.try_recv().is_ok());
    let _ = writeln!(
        std::io::stderr(),
        "MEASURED posted after {:?}",
        start.elapsed()
    );
    type_text("yes");
    ui.wait_for("typed", || {
        ui.value(elsewhere, PropertyId::Value) == "yes".into()
    });
    let _ = writeln!(
        std::io::stderr(),
        "MEASURED typed after {:?}",
        start.elapsed()
    );
}
