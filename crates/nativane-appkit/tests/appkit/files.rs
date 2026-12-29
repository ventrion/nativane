//! An OpenDialog and a SaveDialog as panels of AppKit. A process of macOS draws them and gets
//! what the user does, so there is no input here but `cancel:`. The answers are tested with the
//! panels that AppKit can draw in the application itself, see [`choose_in_panels`].

use std::cell::RefCell;
use std::error::Error;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use nativane_appkit::objc2_app_kit::{
    NSOpenPanel, NSOpenSavePanelDelegate as _, NSSavePanel, NSWindow,
};
use nativane_appkit::run_until;
use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{ClassType, sel};
use objc2_foundation::{
    NSArgumentDomain, NSDictionary, NSNumber, NSString, NSURL, NSURLBookmarkCreationOptions,
    NSUserDefaults,
};

use crate::support::{Ui, handled, in_its_own_process};

crate::tests![
    a_panel_is_a_sheet_with_the_properties,
    the_user_cancels,
    a_panel_offers_and_names_files_by_their_extensions,
    a_panel_goes_without_an_answer,
    a_panel_keeps_its_place_among_the_sheets,
    a_panel_behind_another_window_takes_no_input,
    a_panel_offers_aliases_and_links_by_what_they_lead_to,
    a_panel_comes_back_with_its_properties_after_its_owner_was_hidden,
    what_the_user_chooses_arrives,
    a_panel_that_appkit_does_not_give_cancels_the_dialog,
    a_panel_that_has_gone_is_released,
];

/// In a run of all tests on a Mac with a locked screen, `openPanel` returned nil from about
/// the fifteenth panel of the process on. So each test that has a panel runs in a process of
/// its own.
macro_rules! in_processes_of_their_own {
    ($($test:ident => $body:ident,)*) => {
        $(
            fn $test() {
                in_its_own_process(stringify!($body), true);
            }
        )*

        pub const CHILDREN: &[crate::support::Test] = &[
            ("choose_in_panels", choose_in_panels),
            $((stringify!($body), $body),)*
        ];
    };
}

in_processes_of_their_own![
    a_panel_is_a_sheet_with_the_properties => sheet_with_the_properties,
    the_user_cancels => cancel_panels,
    a_panel_offers_and_names_files_by_their_extensions => by_their_extensions,
    a_panel_goes_without_an_answer => go_without_an_answer,
    a_panel_keeps_its_place_among_the_sheets => place_among_the_sheets,
    a_panel_behind_another_window_takes_no_input => behind_another_window,
    a_panel_offers_aliases_and_links_by_what_they_lead_to => by_what_they_lead_to,
    a_panel_comes_back_with_its_properties_after_its_owner_was_hidden => after_its_owner_was_hidden,
    a_panel_that_appkit_does_not_give_cancels_the_dialog => not_given,
    a_panel_that_has_gone_is_released => released_when_gone,
];

struct Scene {
    ui: Ui,
    window: NodeId,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let field = ui.node(WidgetKind::TextInput, &[]);
        let (window, _) = ui.window(&[field]);
        ui.settle();
        Scene { ui, window }
    }

    fn open(&self, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        self.open_over(self.window, kind, set)
    }

    fn open_over(&self, owner: NodeId, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        let node = self.ui.node(kind, set);
        self.ui.listen(node, EventKind::Confirm);
        self.ui.listen(node, EventKind::Cancel);
        handled(self.ui.app.open(node, owner));
        self.ui.settle();
        node
    }

    /// A Dialog over the window.
    fn open_dialog(&self) -> NodeId {
        let dialog = self.ui.node(WidgetKind::Dialog, &[]);
        handled(self.ui.app.open(dialog, self.window));
        self.ui.settle();
        dialog
    }

    /// The panel over a window, which is that of the scene or a sheet.
    #[track_caller]
    fn panel(&self, over: &NSWindow) -> Retained<NSSavePanel> {
        let sheet = over.attachedSheet().expect("a sheet");
        let class = sheet.class().name().to_string_lossy();
        assert!(class.contains("Panel"), "{class}");
        // SAFETY: the panels that draw themselves do not say that they are of the class, whose
        // methods they have.
        unsafe { Retained::cast_unchecked(sheet) }
    }

    /// The paths with which a dialog is confirmed.
    #[track_caller]
    fn confirmed(&self, node: NodeId) -> Vec<String> {
        let events = self.ui.events(1);
        let [(answered, EventKind::Confirm, Some(value))] = &events[..] else {
            panic!("{events:?}");
        };
        assert_eq!(*answered, node);
        match value {
            Value::Strings(paths) => paths.iter().map(|path| plain(path)).collect(),
            Value::String(path) => vec![plain(path)],
            _ => panic!("{value:?}"),
        }
    }

    fn below(&self) -> Retained<NSWindow> {
        self.ui.native(self.window)
    }
}

fn as_open(panel: Retained<NSSavePanel>) -> Retained<NSOpenPanel> {
    // SAFETY: as above, for an OpenDialog.
    unsafe { Retained::cast_unchecked(panel) }
}

fn texts(all: &[&str]) -> Value {
    let all: Vec<_> = all.iter().map(ToString::to_string).collect();
    Value::Strings(all.into())
}

fn sheet_with_the_properties() {
    let scene = Scene::new();
    for is_folder in [false, true] {
        for is_multiple in [false, true] {
            let set = [
                (PropertyId::Title, "Which one?".into()),
                (PropertyId::Folder, is_folder.into()),
                (PropertyId::Multiple, is_multiple.into()),
            ];
            let node = scene.open(WidgetKind::OpenDialog, &set);
            let panel = scene.panel(&scene.below());
            assert_eq!(panel.message().to_string(), "Which one?");
            let open = as_open(panel);
            assert_eq!(open.canChooseFiles(), !is_folder);
            assert_eq!(open.canChooseDirectories(), is_folder);
            assert_eq!(open.allowsMultipleSelection(), is_multiple);
            handled(scene.ui.app.destroy(node));
            scene.ui.settle();
            assert_eq!(scene.below().attachedSheet(), None);
            assert!(!open.isVisible());
        }
    }
    let name = (PropertyId::FileName, "notes é.txt".into());
    scene.open(WidgetKind::SaveDialog, &[name]);
    let panel = scene.panel(&scene.below());
    assert_eq!(panel.nameFieldStringValue().to_string(), "notes é.txt");
    assert_eq!(scene.ui.take_events(), []);
}

fn cancel_panels() {
    let scene = Scene::new();
    for kind in [WidgetKind::OpenDialog, WidgetKind::SaveDialog] {
        let node = scene.open(kind, &[]);
        let panel = scene.panel(&scene.below());
        // SAFETY: the sender may be nil.
        unsafe { panel.cancel(None) };
        assert_eq!(scene.ui.events(1), [(node, EventKind::Cancel, None)]);
        assert!(scene.ui.app.kind(node).is_err());
        assert_eq!(scene.below().attachedSheet(), None);
    }
}

fn by_their_extensions() {
    let scene = Scene::new();
    let folder = Folder::new("offer");
    let set = [(PropertyId::Extensions, texts(&["txt", "md"]))];
    let node = scene.open(WidgetKind::OpenDialog, &set);
    let panel = scene.panel(&scene.below());
    // SAFETY: the backend holds it as long as the panel.
    let delegate = unsafe { panel.delegate() }.expect("a delegate");
    let is_offered = |name: &str| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.path(name)));
        // SAFETY: the panel is the one that asks.
        unsafe { delegate.panel_shouldEnableURL(&panel, &url) }
    };
    let offered = [
        "a.txt", "A.TXT", "b.md", "a.png", "a.text", "txt", "inner", "v1.2",
    ];
    let offered = offered.map(|name| (name, is_offered(name)));
    let expected = [
        ("a.txt", true),
        ("A.TXT", true),
        ("b.md", true),
        ("a.png", false),
        // Plain text for macOS, too.
        ("a.text", false),
        ("txt", false),
        // Folders, to go into them.
        ("inner", true),
        ("v1.2", true),
    ];
    assert_eq!(offered, expected);
    handled(scene.ui.app.destroy(node));

    let set = [(PropertyId::Extensions, texts(&["jpg", "png"]))];
    scene.open(WidgetKind::SaveDialog, &set);
    let panel = scene.panel(&scene.below());
    // SAFETY: the backend holds it as long as the panel.
    let delegate = unsafe { panel.delegate() }.expect("a delegate");
    let name = |typed: &str, is_confirmed| {
        let typed = NSString::from_str(typed);
        // SAFETY: the panel is the one that asks.
        let name =
            unsafe { delegate.panel_userEnteredFilename_confirmed(&panel, &typed, is_confirmed) };
        name.unwrap().to_string()
    };
    assert_eq!(name("photo", true), "photo.jpg");
    assert_eq!(name("photo.", true), "photo.jpg");
    assert_eq!(name("photo", false), "photo");
    assert_eq!(name("photo.png", true), "photo.png");
    assert_eq!(name("photo.txt", true), "photo.txt");
}

fn go_without_an_answer() {
    let scene = Scene::new();
    let node = scene.open(WidgetKind::OpenDialog, &[]);
    scene.ui.set(node, PropertyId::Visible, false);
    scene.ui.settle();
    assert_eq!(scene.below().attachedSheet(), None);
    // What has changed meanwhile counts for the new one.
    scene.ui.set(node, PropertyId::Title, "Again");
    scene.ui.set(node, PropertyId::Visible, true);
    scene.ui.settle();
    let panel = scene.panel(&scene.below());
    assert_eq!(panel.message().to_string(), "Again");

    let path = Action::SetValue("/a.txt".into());
    scene.ui.app.perform(node, &path).unwrap();
    let confirmed = (node, EventKind::Confirm, Some(texts(&["/a.txt"])));
    assert_eq!(scene.ui.events(1), [confirmed]);
    assert!(!panel.isVisible());

    type End = fn(&Scene);
    let ends: [End; 2] = [
        |scene| scene.ui.app.close(scene.window).unwrap(),
        |scene| scene.ui.app.quit(),
    ];
    for end in ends {
        let scene = Scene::new();
        scene.open(WidgetKind::SaveDialog, &[]);
        let panel = scene.panel(&scene.below());
        end(&scene);
        // The loop ends with the application.
        scene.ui.wait_for("the end", || false);
        assert!(scene.ui.app.is_finished());
        assert!(!panel.isVisible());
        assert_eq!(scene.ui.take_events(), []);
    }
}

fn place_among_the_sheets() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let below = ui.node(WidgetKind::Dialog, &[]);
    handled(ui.app.open(below, scene.window));
    let node = scene.open(WidgetKind::OpenDialog, &[]);
    let panel = scene.panel(&ui.native(below));

    // A Message comes in front of it.
    let message = scene.open(WidgetKind::Message, &[]);
    assert_eq!(ui.native(message).sheetParent().as_deref(), Some(&***panel));

    // The Dialog below goes, and a new panel is put up in its place.
    handled(ui.app.destroy(below));
    ui.settle();
    assert!(!panel.isVisible());
    let panel = scene.panel(&scene.below());
    assert_eq!(ui.native(message).sheetParent().as_deref(), Some(&***panel));
    handled(ui.app.destroy(message));
    ui.settle();
    assert_eq!(panel.attachedSheet(), None);
    assert_eq!(ui.take_events(), []);
    // SAFETY: the sender may be nil.
    unsafe { panel.cancel(None) };
    assert_eq!(ui.events(1), [(node, EventKind::Cancel, None)]);
}

/// AppKit keeps the user from what has a sheet, and each that comes later is the sheet of
/// the one before.
fn behind_another_window() {
    let in_front = [
        WidgetKind::Message,
        WidgetKind::Dialog,
        WidgetKind::OpenDialog,
        WidgetKind::SaveDialog,
    ];
    for (over_dialog, kind) in [false, true]
        .into_iter()
        .flat_map(|over_dialog| in_front.map(|kind| (over_dialog, kind)))
    {
        let scene = Scene::new();
        let owner = match over_dialog {
            true => scene.open_dialog(),
            false => scene.window,
        };
        scene.open_over(owner, WidgetKind::OpenDialog, &[]);
        let panel = scene.panel(&scene.ui.native(owner));
        let other = match kind {
            WidgetKind::Dialog => scene.open_dialog(),
            _ => scene.open(kind, &[]),
        };
        assert!(panel.attachedSheet().is_some(), "{kind:?}");
        handled(scene.ui.app.destroy(other));
        scene.ui.settle();
        assert_eq!(panel.attachedSheet(), None);
        assert!(panel.isVisible());
        assert_eq!(scene.ui.take_events(), []);
    }
}

fn by_what_they_lead_to() {
    let scene = Scene::new();
    let folder = Folder::new("aliases");
    std::fs::write(folder.path("b.png"), "").unwrap();
    let url = |name: &str| NSURL::fileURLWithPath(&NSString::from_str(&folder.path(name)));
    let link = |name: &str, target: &str| {
        std::os::unix::fs::symlink(folder.path(target), folder.path(name)).unwrap();
    };
    let alias = |name: &str, target: &str| {
        let options = NSURLBookmarkCreationOptions::SuitableForBookmarkFile;
        let data = url(target)
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                options, None, None,
            )
            .unwrap();
        NSURL::writeBookmarkData_toURL_options_error(&data, &url(name), 0).unwrap();
    };
    link("to inner", "inner");
    alias("inner alias", "inner");
    link("to a", "a.txt");
    alias("a.txt alias", "a.txt");
    // The name of what it leads to counts.
    link("picture.txt", "b.png");
    alias("b.png alias", "b.png");

    let set = [(PropertyId::Extensions, texts(&["txt"]))];
    scene.open(WidgetKind::OpenDialog, &set);
    let panel = scene.panel(&scene.below());
    // SAFETY: the backend holds it as long as the panel.
    let delegate = unsafe { panel.delegate() }.expect("a delegate");
    let expected = [
        ("to inner", true),
        ("inner alias", true),
        ("to a", true),
        ("a.txt alias", true),
        ("picture.txt", false),
        ("b.png alias", false),
    ];
    let offered = expected.map(|(name, _)| {
        // SAFETY: the panel is the one that asks.
        let is_offered = unsafe { delegate.panel_shouldEnableURL(&panel, &url(name)) };
        (name, is_offered)
    });
    assert_eq!(offered, expected);
}

/// Hidden means closed, also where it is the owner that is hidden: what has changed
/// meanwhile counts for the new panel.
fn after_its_owner_was_hidden() {
    let folder = Folder::new("hidden");
    // What is hidden: the owner, or the Window that the owner is over.
    for (over_dialog, hides_window) in [(false, true), (true, false), (true, true)] {
        for kind in [WidgetKind::OpenDialog, WidgetKind::SaveDialog] {
            let scene = Scene::new();
            let ui = &scene.ui;
            let owner = match over_dialog {
                true => scene.open_dialog(),
                false => scene.window,
            };
            let mut set = vec![
                (PropertyId::Title, "First".into()),
                (PropertyId::Extensions, texts(&["txt"])),
            ];
            if kind == WidgetKind::SaveDialog {
                set.push((PropertyId::FileName, "first.txt".into()));
            }
            let node = scene.open_over(owner, kind, &set);
            let panel = scene.panel(&ui.native(owner));
            let hidden = if hides_window { scene.window } else { owner };
            ui.set(hidden, PropertyId::Visible, false);
            ui.settle();
            assert!(!panel.isVisible());
            ui.set(node, PropertyId::Title, "Again");
            ui.set(node, PropertyId::Extensions, texts(&["md"]));
            if kind == WidgetKind::SaveDialog {
                ui.set(node, PropertyId::FileName, "second.md");
            } else {
                ui.set(node, PropertyId::Multiple, true);
            }
            ui.set(hidden, PropertyId::Visible, true);
            ui.settle();
            let panel = scene.panel(&ui.native(owner));
            assert_eq!(panel.message().to_string(), "Again");
            // SAFETY: the backend holds it as long as the panel.
            let delegate = unsafe { panel.delegate() }.expect("a delegate");
            if kind == WidgetKind::SaveDialog {
                assert_eq!(panel.nameFieldStringValue().to_string(), "second.md");
                let typed = NSString::from_str("notes");
                // SAFETY: the panel is the one that asks.
                let name =
                    unsafe { delegate.panel_userEnteredFilename_confirmed(&panel, &typed, true) };
                assert_eq!(name.unwrap().to_string(), "notes.md");
            } else {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.path("a.txt")));
                // SAFETY: the panel is the one that asks.
                assert!(!unsafe { delegate.panel_shouldEnableURL(&panel, &url) });
                let open = as_open(panel.clone());
                assert!(open.allowsMultipleSelection());
                // And one of folders.
                ui.set(hidden, PropertyId::Visible, false);
                ui.settle();
                ui.set(node, PropertyId::Folder, true);
                ui.set(hidden, PropertyId::Visible, true);
                ui.settle();
                let open = as_open(scene.panel(&ui.native(owner)));
                assert!(open.canChooseDirectories() && !open.canChooseFiles());
            }
            assert_eq!(ui.take_events(), []);
        }
    }
}

/// In a process of its own, as it changes AppKit for all of it.
fn what_the_user_chooses_arrives() {
    in_its_own_process("choose_in_panels", true);
}

/// AppKit still has the panels that draw themselves in the application, and takes them if this
/// setting says so. They have the methods with which a program can press their buttons. They
/// also store what the user has chosen last, which nobody wants from a test, so the two
/// methods of `NSUserDefaults` that set an object by a key do nothing here. That is all that is
/// held back: nothing shows that a panel could not store something in another way.
fn use_panels_of_this_process() {
    extern "C-unwind" fn store(_: *const AnyObject, _: Sel) {}
    let name = NSString::from_str("NSUseRemoteSavePanel");
    let no = NSNumber::new_bool(false);
    let settings = NSDictionary::<NSString, AnyObject>::from_slices(&[&*name], &[&no]);
    let class: *const AnyClass = NSUserDefaults::class();
    // SAFETY: the domain is that of the arguments of this process and is written nowhere. A
    // method that does nothing can be called with more arguments than it reads.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setVolatileDomain_forName(&settings, NSArgumentDomain);
        let nothing = std::mem::transmute::<extern "C-unwind" fn(*const AnyObject, Sel), Imp>(
            store as extern "C-unwind" fn(*const AnyObject, Sel),
        );
        for (method, types) in [
            (sel!(setObject:forKey:), c"v@:@@"),
            (sel!(setObject:forKey:inDomain:), c"v@:@@@"),
        ] {
            objc2::ffi::class_replaceMethod(class.cast_mut(), method, nothing, types.as_ptr());
        }
    }
}

thread_local! {
    /// What an NSOpenPanel has selected when it comes up.
    static SELECTED: RefCell<PathBuf> = RefCell::default();
}

/// Has every new NSOpenPanel begin with a file or a folder selected, as if the user had clicked
/// it. A panel takes this only before it is shown.
fn select_in_new_panels() {
    type OpenPanel = extern "C-unwind" fn(*const AnyClass, Sel) -> *mut NSOpenPanel;
    static ORIGINAL: OnceLock<OpenPanel> = OnceLock::new();
    extern "C-unwind" fn open_panel(class: *const AnyClass, method: Sel) -> *mut NSOpenPanel {
        let panel = ORIGINAL
            .get()
            .map_or(std::ptr::null_mut(), |make| make(class, method));
        let path = SELECTED.with_borrow(|path| NSString::from_str(path.to_str().unwrap()));
        // SAFETY: what the original has returned, a panel or nil.
        if let Some(panel) = unsafe { panel.as_ref() } {
            panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&path)));
        }
        panel
    }
    let class = NSOpenPanel::class();
    let original = class
        .class_method(sel!(openPanel))
        .unwrap()
        .implementation();
    // SAFETY: the method has this signature, and this is for the process alone.
    unsafe {
        let original = std::mem::transmute::<Imp, OpenPanel>(original);
        assert!(ORIGINAL.set(original).is_ok());
        let new = std::mem::transmute::<OpenPanel, Imp>(open_panel);
        let class = std::ptr::from_ref(class.metaclass()).cast_mut();
        objc2::ffi::class_replaceMethod(class, sel!(openPanel), new, c"@@:".as_ptr());
    }
}

fn choose_in_panels() {
    use_panels_of_this_process();
    select_in_new_panels();
    let scene = Scene::new();
    let folder = Folder::new("choose");
    let directory = NSURL::fileURLWithPath(&NSString::from_str(folder.0.to_str().unwrap()));
    // Presses the button that confirms.
    let confirm = |panel: &NSSavePanel| {
        // SAFETY: the sender may be nil.
        unsafe { panel.ok(None) };
    };
    for (is_folder, name) in [(false, "a.txt"), (true, "inner")] {
        for is_multiple in [false, true] {
            let set = [
                (PropertyId::Folder, is_folder.into()),
                (PropertyId::Multiple, is_multiple.into()),
                (PropertyId::Extensions, texts(&["txt"])),
            ];
            let path = folder.path(name);
            SELECTED.set(path.clone().into());
            let node = scene.open(WidgetKind::OpenDialog, &set);
            let panel = scene.panel(&scene.below());
            let open = as_open(panel.clone());
            scene.ui.wait_for("the panel has found it", || {
                let urls = open.URLs().to_vec();
                urls.iter()
                    .any(|url| plain(&url.path().unwrap().to_string()) == path)
            });
            confirm(&panel);
            assert_eq!(scene.confirmed(node), [path]);
            assert_eq!(scene.below().attachedSheet(), None);
        }
    }

    let set = [(PropertyId::Extensions, texts(&["jpg"]))];
    for (typed, expected) in [("photo", "photo.jpg"), ("a.png", "a.png")] {
        let node = scene.open(WidgetKind::SaveDialog, &set);
        let panel = scene.panel(&scene.below());
        panel.setDirectoryURL(Some(&directory));
        panel.setNameFieldStringValue(&NSString::from_str(typed));
        confirm(&panel);
        assert_eq!(scene.confirmed(node), [folder.path(expected)]);
    }

    // There is such a file with the extension, so macOS asks. Then the application takes the
    // dialog back.
    std::fs::write(folder.path("there.jpg"), "").unwrap();
    let node = scene.open(WidgetKind::SaveDialog, &set);
    let panel = scene.panel(&scene.below());
    panel.setDirectoryURL(Some(&directory));
    panel.setNameFieldStringValue(&NSString::from_str("there"));
    confirm(&panel);
    scene
        .ui
        .wait_for("the question of macOS", || panel.attachedSheet().is_some());
    let question = panel.attachedSheet().unwrap();
    assert_eq!(scene.ui.take_events(), []);
    handled(scene.ui.app.destroy(node));
    scene.ui.settle();
    assert_eq!(scene.below().attachedSheet(), None);
    assert!(!panel.isVisible() && !question.isVisible());
    assert_eq!(scene.ui.take_events(), []);
}

/// Has AppKit give nil where a panel is asked for, as it has done on a Mac with a locked screen.
fn give_no_panels() {
    extern "C-unwind" fn nothing(_: *const AnyClass, _: Sel) -> *mut NSSavePanel {
        std::ptr::null_mut()
    }
    type Make = extern "C-unwind" fn(*const AnyClass, Sel) -> *mut NSSavePanel;
    let methods = [
        (NSOpenPanel::class(), sel!(openPanel)),
        (NSSavePanel::class(), sel!(savePanel)),
    ];
    for (class, method) in methods {
        let class_side = std::ptr::from_ref(class.metaclass()).cast_mut();
        // SAFETY: the method takes nothing and returns an object or nil, and this is for the
        // process alone.
        unsafe {
            let nothing = std::mem::transmute::<Make, Imp>(nothing);
            objc2::ffi::class_replaceMethod(class_side, method, nothing, c"@@:".as_ptr());
        }
    }
}

fn not_given() {
    give_no_panels();
    let scene = Scene::new();
    let ui = &scene.ui;
    for kind in [WidgetKind::OpenDialog, WidgetKind::SaveDialog] {
        let node = ui.node(kind, &[]);
        ui.listen(node, EventKind::Confirm);
        ui.listen(node, EventKind::Cancel);
        handled(ui.app.open(node, scene.window));
        // A Dialog that is opened after it comes up all the same.
        let dialog = ui.node(WidgetKind::Dialog, &[]);
        handled(ui.app.open(dialog, scene.window));
        let result = run_until(&ui.app, &ui.appkit, || ui.app.kind(node).is_err());
        let error = result.expect_err("the handler for errors hears of it");
        // The reason is that of the input that the turn could not take.
        let said = std::iter::successors(Some(&error as &dyn Error), |error| (*error).source())
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(": ");
        let expected = format!("the {} cannot be shown", kind.name());
        assert!(said.contains(&expected), "{said}");
        assert_eq!(ui.take_events(), [(node, EventKind::Cancel, None)]);
        ui.settle();
        assert_eq!(scene.below().attachedSheet(), Some(ui.native(dialog)));
        handled(ui.app.destroy(dialog));
        ui.settle();
        assert_eq!(scene.below().attachedSheet(), None);
    }
}

fn released_when_gone() {
    let scene = Scene::new();
    let ui = &scene.ui;
    type End = fn(&Scene, NodeId, &NSSavePanel);
    let ends: [End; 3] = [
        // SAFETY: the sender may be nil.
        |_, _, panel| unsafe { panel.cancel(None) },
        |scene, node, _| handled(scene.ui.app.destroy(node)),
        |scene, node, _| {
            scene.ui.set(node, PropertyId::Visible, false);
            scene.ui.settle();
            handled(scene.ui.app.destroy(node));
        },
    ];
    let mut gone = Vec::new();
    for kind in [WidgetKind::OpenDialog, WidgetKind::SaveDialog] {
        for end in ends {
            // What a call returns here lives as long as this.
            gone.push(autoreleasepool(|_| {
                // With extensions, so that there is a delegate as well.
                let node = scene.open(kind, &[(PropertyId::Extensions, texts(&["txt"]))]);
                let panel = scene.panel(&scene.below());
                let weak = Weak::from_retained(&panel);
                assert!(weak.load().is_some());
                end(&scene, node, &panel);
                ui.settle();
                assert_eq!(scene.below().attachedSheet(), None);
                weak
            }));
        }
    }
    let alive = || {
        gone.iter()
            .map(|panel| panel.load().is_some())
            .collect::<Vec<_>>()
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    ui.wait_for("the loop has released what it can", || {
        !alive().contains(&true) || Instant::now() > deadline
    });
    assert_eq!(alive(), [false; 6]);
}

/// The folder for temporary files has two names, and macOS gives now one and now the other.
fn plain(path: &str) -> String {
    path.strip_prefix("/private").unwrap_or(path).into()
}

/// A folder with files and folders, which goes with this.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("nativane-{name}-{}", std::process::id()));
        for folder in ["inner", "v1.2"] {
            std::fs::create_dir_all(path.join(folder)).unwrap();
        }
        std::fs::write(path.join("a.txt"), "").unwrap();
        Folder(plain(path.to_str().unwrap()).into())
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
