//! Context menus, up to the point where AppKit would open one: in this process a stand-in
//! takes its place, so nothing comes up in front of whoever runs the tests. It runs the
//! loop as an open menu does, until the menu is told to close or the test has done with it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use nativane_appkit::attach;
use nativane_appkit::objc2_app_kit::{
    NSEvent, NSEventMask, NSEventModifierFlags, NSEventTrackingRunLoopMode, NSEventType, NSMenu,
    NSScrollView, NSScrollerStyle, NSTableView, NSTextField, NSTextView, NSView,
};
use nativane_core::{
    Action, Application, EnumValue, EventKind, MenuRole, NodeId, PropertyId, Strings, Value,
    WidgetKind,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, Imp, Sel};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSRunLoop, NSSize};

use crate::menu::{Scene, keys, own_menu, role, texts, titled, turn_to};
use crate::support::{Key, click_event, handled, key_events, main_thread, platform};
use crate::table::{changed, files, selected};

crate::tests![
    the_right_button_and_ctrl_open_the_innermost_one,
    a_text_input_has_its_own_menu_until_it_gets_another,
    a_table_selects_the_row_before_its_menu_opens,
    a_right_click_on_a_bar_of_a_table_is_for_the_bar,
    a_row_waits_for_its_change_also_while_a_handler_runs_a_loop,
    a_menu_goes_with_its_node_and_the_focus_stays,
    a_window_and_a_dialog_take_their_open_menu_along,
    a_view_of_the_application_keeps_the_clicks_that_it_uses,
    items_for_the_application_stay_in_a_context_menu,
    a_shortcut_in_an_open_context_menu_is_that_of_the_bar,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const CONTROL: NSEventModifierFlags = NSEventModifierFlags::Control;
const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;

/// What happens while a menu is open. Returns whether the user leaves it.
type Step = Box<dyn FnMut(&NSMenu) -> bool>;

thread_local! {
    /// The entries of the menus that would have come up, and where in the window.
    static OPENED: RefCell<Vec<(Vec<String>, NSPoint)>> = const { RefCell::new(Vec::new()) };
    static STEP: RefCell<Option<Step>> = const { RefCell::new(None) };
    /// Whether an open menu was told to close.
    static IS_CANCELLED: Cell<bool> = const { Cell::new(false) };
    /// How many clicks a text field has got.
    static OF_FIELDS: Cell<usize> = const { Cell::new(0) };
}

extern "C-unwind" fn pop_up(
    _: *const AnyClass,
    _: Sel,
    menu: &NSMenu,
    event: &NSEvent,
    _: &NSView,
) {
    let delegate = menu.delegate().expect("the delegate of the backend");
    // SAFETY: the delegate has the method.
    let () = unsafe { msg_send![&*delegate, menuNeedsUpdate: menu] };
    OPENED.with_borrow_mut(|all| all.push((texts(menu), event.locationInWindow())));
    let Some(mut step) = STEP.take() else {
        return;
    };
    IS_CANCELLED.set(false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !step(menu) && !IS_CANCELLED.get() {
        assert!(Instant::now() < deadline, "the menu never closes");
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
        // SAFETY: the mode is a constant of AppKit.
        let mode = unsafe { NSEventTrackingRunLoopMode };
        NSRunLoop::mainRunLoop().runMode_beforeDate(mode, &soon);
    }
}

extern "C-unwind" fn cancel(_: &NSMenu, _: Sel) {
    IS_CANCELLED.set(true);
}

extern "C-unwind" fn field_clicked(_: &NSView, _: Sel, _: &NSEvent) {
    OF_FIELDS.set(OF_FIELDS.get() + 1);
}

/// Takes the place of what would open a menu, for the rest of the process.
fn stand_in() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let replace = |class: &AnyClass, name: Sel, new: Imp, types: &std::ffi::CStr| {
            let class = std::ptr::from_ref(class).cast_mut();
            // SAFETY: each function has the signature of its method, and this is for the
            // process alone.
            unsafe { objc2::ffi::class_replaceMethod(class, name, new, types.as_ptr()) };
        };
        // SAFETY: only the type of the pointers to functions changes.
        let (pop_up, cancel, field) = unsafe {
            (
                std::mem::transmute::<*const (), Imp>(pop_up as *const ()),
                std::mem::transmute::<*const (), Imp>(cancel as *const ()),
                std::mem::transmute::<*const (), Imp>(field_clicked as *const ()),
            )
        };
        let name = sel!(popUpContextMenu:withEvent:forView:);
        replace(NSMenu::class().metaclass(), name, pop_up, c"v@:@@@");
        let name = sel!(rightMouseDown:);
        replace(NSTextField::class(), name, field, c"v@:@");
        // The editor that a field has while it has the focus.
        replace(NSTextView::class(), name, field, c"v@:@");
        let _ = CANCEL.set(cancel);
    });
    OPENED.take();
    OF_FIELDS.set(0);
}

static CANCEL: OnceLock<Imp> = OnceLock::new();

/// Has menus only note that they are told to close, for as long as this is there. The other
/// tests open some.
struct Closing(Imp);

impl Closing {
    fn replace(new: Imp) -> Imp {
        let name = sel!(cancelTrackingWithoutAnimation);
        let method = NSMenu::class().instance_method(name).unwrap();
        // SAFETY: the function has the signature of the method.
        unsafe { method.set_implementation(new) }
    }

    fn noted() -> Closing {
        Closing(Closing::replace(*CANCEL.get().unwrap()))
    }
}

impl Drop for Closing {
    fn drop(&mut self) {
        Closing::replace(self.0);
    }
}

impl Scene {
    /// Gives a node a menu with one item.
    fn give(&self, node: NodeId, title: &str) -> (NodeId, NodeId) {
        let menu = self.ui.app.create(WidgetKind::Menu).unwrap();
        self.ui.app.set_context_menu(node, Some(menu)).unwrap();
        (menu, self.item(menu, &[titled(title)]))
    }

    /// The middle of a node in its window, also of one without a view.
    fn place(&self, window: NodeId, node: NodeId) -> NSPoint {
        let place = self.ui.observe(node).window_frame;
        let (x, y) = (place.x + place.width / 2.0, place.y + place.height / 2.0);
        self.in_window(window, NSPoint::new(x, y))
    }

    fn in_window(&self, window: NodeId, place: NSPoint) -> NSPoint {
        let content = self.ui.native(window).contentView().unwrap();
        content.convertPoint_toView(place, None)
    }

    fn right_click(&self, node: NodeId) {
        self.right_click_at(self.window, self.place(self.window, node));
    }

    fn right_click_at(&self, window: NodeId, place: NSPoint) {
        for kind in [NSEventType::RightMouseDown, NSEventType::RightMouseUp] {
            self.ui.mouse(window, kind, place);
        }
    }

    /// The entries of the one menu that has come up since the last call.
    #[track_caller]
    fn opened(&self) -> Vec<String> {
        self.ui
            .wait_for("a menu", || OPENED.with_borrow(|all| !all.is_empty()));
        self.ui.settle();
        let mut all = OPENED.take();
        assert_eq!(all.len(), 1);
        all.remove(0).0
    }

    #[track_caller]
    fn expect_none(&self) {
        self.ui.pass();
        self.ui.settle();
        self.ui.pass();
        assert_eq!(OPENED.take(), []);
    }

    /// Clicks on a node, and calls `step` while its menu is open.
    #[track_caller]
    fn while_open(
        &self,
        window: NodeId,
        node: NodeId,
        step: impl FnMut(&NSMenu) -> bool + 'static,
    ) {
        STEP.set(Some(Box::new(step)));
        self.right_click_at(window, self.place(window, node));
        self.opened();
    }
}

fn choose(menu: &NSMenu) -> bool {
    menu.performActionForItemAtIndex(0);
    true
}

fn the_right_button_and_ctrl_open_the_innermost_one() {
    stand_in();
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    let label = scene.add(scene.column, WidgetKind::Label, &[titled("A Label")]);
    let slider = scene.add(scene.column, WidgetKind::Slider, &[]);
    ui.length(slider, PropertyId::Width, 100.0);
    for (node, kind) in [(button, EventKind::Click), (slider, EventKind::Change)] {
        ui.listen(node, kind);
    }
    let (_, outer) = scene.give(scene.column, "Outer");
    let (menu, inner) = scene.give(button, "Inner");
    scene.give(label, "Label");
    ui.settle();
    scene.focus(scene.input);

    let place = scene.place(scene.window, button);
    scene.right_click(button);
    ui.wait_for("a menu", || OPENED.with_borrow(|all| !all.is_empty()));
    let (_, at) = OPENED.with_borrow(|all| all[0].clone());
    assert!((at.x - place.x).abs() < 1.0 && (at.y - place.y).abs() < 1.0);
    assert_eq!(scene.opened(), ["Inner"]);
    // Else it would press the Button.
    ui.click(scene.window, place, CONTROL, 1);
    assert_eq!(scene.opened(), ["Inner"]);
    for (node, expected) in [(label, "Label"), (slider, "Outer")] {
        scene.right_click(node);
        assert_eq!(scene.opened(), [expected]);
    }
    assert_eq!(ui.take_events(), []);
    scene.while_open(scene.window, button, choose);
    assert_eq!(scene.chosen(1), [inner]);
    assert!(ui.is_focused(scene.input));

    ui.set(button, PropertyId::Enabled, false);
    ui.settle();
    scene.right_click(button);
    assert_eq!(scene.opened(), ["Outer"]);
    ui.set(button, PropertyId::Enabled, true);
    ui.set(menu, PropertyId::Visible, false);
    ui.settle();
    scene.while_open(scene.window, button, choose);
    assert_eq!(scene.chosen(1), [outer]);
    ui.set(scene.column, PropertyId::Enabled, false);
    ui.settle();
    scene.right_click(button);
    scene.expect_none();
}

fn a_text_input_has_its_own_menu_until_it_gets_another() {
    stand_in();
    let scene = Scene::new();
    let ui = &scene.ui;
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    scene.give(scene.column, "Outer");
    ui.set(scene.input, PropertyId::Value, "text");
    ui.settle();
    // In the middle and at the edge, which is no part of the text.
    let place = ui.observe(scene.input).window_frame;
    let y = place.y + place.height / 2.0;
    let at = |x| scene.in_window(scene.window, NSPoint::new(place.x + x, y));
    scene.right_click_at(scene.window, at(place.width / 2.0));
    ui.wait_for("AppKit gets it", || OF_FIELDS.get() == 1);
    scene.expect_none();
    scene.right_click_at(scene.window, at(1.0));
    scene.expect_none();
    // One that is disabled is passed over.
    ui.set(scene.input, PropertyId::Enabled, false);
    ui.settle();
    scene.right_click(scene.input);
    assert_eq!(scene.opened(), ["Outer"]);
    ui.set(scene.input, PropertyId::Enabled, true);

    let (menu, all) = scene.give(scene.input, "Own");
    let (name, value) = role(MenuRole::SelectAll);
    ui.set(all, name, value);
    ui.settle();
    handled(ui.app.focus(button));
    ui.settle();
    scene.right_click(scene.input);
    assert_eq!(scene.opened(), ["Own"]);
    assert!(ui.is_focused(scene.input));
    ui.app.destroy(menu).unwrap();
    ui.settle();
    let before = OF_FIELDS.get();
    scene.right_click(scene.input);
    ui.wait_for("AppKit gets it", || OF_FIELDS.get() == before + 1);
    scene.expect_none();
}

/// A window with a Table of three rows, in the scene of the bar.
fn with_table() -> (Scene, NodeId, NodeId) {
    let scene = Scene::new();
    let files = files(&scene.ui, 3, 280.0, 160.0);
    let (window, table) = (files.window, files.node);
    scene.ui.set(table, PropertyId::Multiple, true);
    scene.ui.settle();
    (scene, window, table)
}

fn rows(scene: &Scene, table: NodeId) -> Retained<NSTableView> {
    let frame = scene.ui.view(table);
    let frame = frame.downcast::<NSScrollView>();
    frame.unwrap().documentView().unwrap().downcast().unwrap()
}

fn row_place(scene: &Scene, table: NodeId, row: isize) -> NSPoint {
    let table = rows(scene, table);
    let area = table.rectOfRow(row);
    let middle = NSPoint::new(area.origin.x + 20.0, area.origin.y + area.size.height / 2.0);
    table.convertPoint_toView(middle, None)
}

fn a_table_selects_the_row_before_its_menu_opens() {
    stand_in();
    let (scene, window, table) = with_table();
    let ui = &scene.ui;
    let (menu, item) = scene.give(table, "Delete");
    scene.item(menu, &[titled("Other")]);
    ui.set(item, PropertyId::Visible, false);
    ui.settle();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (events, app) = (Rc::clone(&heard), ui.app.clone());
    // The menu depends on what the handler does.
    ui.app
        .set_handler(table, EventKind::Change, move |event| {
            events
                .borrow_mut()
                .push((event.node, EventKind::Change, event.value.clone()));
            app.set(item, PropertyId::Visible, true).unwrap();
        })
        .unwrap();
    scene.right_click_at(window, row_place(&scene, table, 2));
    assert_eq!(scene.opened(), ["Delete", "Other"]);
    assert_eq!(heard.take(), [changed(table, &["k2"])]);
    assert!(ui.is_focused(table));

    // One that is selected keeps the others, and so does all that is no row.
    ui.set(
        table,
        PropertyId::Selection,
        Strings::from_iter(["k0", "k1"]),
    );
    ui.settle();
    let below = NSPoint::new(20.0, 150.0);
    let header = NSPoint::new(20.0, 5.0);
    let places = [
        row_place(&scene, table, 1),
        scene.in_window(window, below),
        scene.in_window(window, header),
    ];
    for place in places {
        scene.right_click_at(window, place);
        assert_eq!(scene.opened(), ["Delete", "Other"]);
        assert_eq!(selected(&rows(&scene, table)), [0, 1]);
    }
    ui.click(window, row_place(&scene, table, 0), CONTROL, 1);
    assert_eq!(scene.opened(), ["Delete", "Other"]);
    assert_eq!(heard.take(), []);
    ui.click(window, row_place(&scene, table, 2), CONTROL, 1);
    assert_eq!(scene.opened(), ["Delete", "Other"]);
    assert_eq!(heard.take(), [changed(table, &["k2"])]);

    // Turns run while it is open, also if it has waited for one.
    let is_gone = Cell::new(false);
    let app = ui.app.clone();
    STEP.set(Some(Box::new(move |_| {
        if !is_gone.replace(true) {
            let more = app.create(WidgetKind::MenuItem).unwrap();
            app.set(more, PropertyId::Text, "More").unwrap();
            let menu = app.parent(item).unwrap().unwrap();
            app.append(menu, more).unwrap();
        }
        !app.is_turn_requested()
    })));
    scene.right_click_at(window, row_place(&scene, table, 1));
    assert_eq!(scene.opened(), ["Delete", "Other"]);
    scene.right_click_at(window, row_place(&scene, table, 1));
    assert_eq!(scene.opened(), ["Delete", "Other", "More"]);

    // The handler may destroy the Table.
    let app = ui.app.clone();
    ui.app
        .set_handler(table, EventKind::Change, move |_| {
            app.destroy(table).unwrap();
        })
        .unwrap();
    scene.right_click_at(window, row_place(&scene, table, 0));
    ui.wait_for("the handler", || ui.app.kind(table).is_err());
    scene.expect_none();
}

fn a_right_click_on_a_bar_of_a_table_is_for_the_bar() {
    stand_in();
    let scene = Scene::new();
    let ui = &scene.ui;
    let files = files(ui, 100, 280.0, 160.0);
    scene.give(files.node, "Delete");
    ui.settle();
    let frame = ui.view(files.node).downcast::<NSScrollView>().unwrap();
    // One that takes room is there all the time.
    frame.setScrollerStyle(NSScrollerStyle::Legacy);
    frame.tile();
    let bar = frame.verticalScroller().unwrap();
    let area = bar.bounds();
    let middle = NSPoint::new(area.size.width / 2.0, area.size.height / 2.0);
    scene.right_click_at(files.window, bar.convertPoint_toView(middle, None));
    scene.expect_none();
    assert_eq!(selected(&rows(&scene, files.node)), []);
    scene.right_click_at(files.window, row_place(&scene, files.node, 1));
    assert_eq!(scene.opened(), ["Delete"]);
}

fn a_row_waits_for_its_change_also_while_a_handler_runs_a_loop() {
    stand_in();
    let (scene, window, table) = with_table();
    let ui = &scene.ui;
    let (_, item) = scene.give(table, "Early");
    let button = scene.add(scene.column, WidgetKind::Button, &[titled("Go")]);
    ui.settle();
    let app = ui.app.clone();
    ui.app
        .set_handler(table, EventKind::Change, move |_| {
            app.set(item, PropertyId::Text, "Late").unwrap();
        })
        .unwrap();
    let (list, place) = (rows(&scene, table), row_place(&scene, table, 1));
    let number = ui.native(window).windowNumber();
    let is_early = Rc::new(Cell::new(None));
    let early = Rc::clone(&is_early);
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            let click = click_event(number, NSEventType::RightMouseDown, place, NONE, 1);
            platform().postEvent_atStart(&click, false);
            // The loop has slept twice after the click.
            let mut left = 3;
            while left > 0 {
                let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
                // SAFETY: the mode is a constant of the system.
                let mode = unsafe { NSDefaultRunLoopMode };
                let event = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
                    NSEventMask::Any,
                    Some(&soon),
                    mode,
                    true,
                );
                match event {
                    Some(event) => platform().sendEvent(&event),
                    None if list.isRowSelected(1) => left -= 1,
                    None => {}
                }
            }
            early.set(Some(OPENED.with_borrow(Vec::len)));
        })
        .unwrap();
    ui.app.perform(button, &Action::Click).unwrap();
    ui.wait_for("the handler", || is_early.get().is_some());
    assert_eq!(is_early.get(), Some(0));
    assert_eq!(scene.opened(), ["Late"]);
}

fn a_menu_goes_with_its_node_and_the_focus_stays() {
    stand_in();
    type Leave = fn(&Application, NodeId, NodeId);
    let ways: [(&str, Leave); 6] = [
        ("destroyed", |app, node, _| app.destroy(node).unwrap()),
        ("hidden", |app, node, _| {
            app.set(node, PropertyId::Visible, false).unwrap();
        }),
        ("taken away", |app, node, _| app.detach(node).unwrap()),
        ("around it hidden", |app, _, row| {
            app.set(row, PropertyId::Visible, false).unwrap();
        }),
        ("around it taken away", |app, _, row| {
            app.detach(row).unwrap();
        }),
        ("without a menu", |app, node, _| {
            app.set_context_menu(node, None).unwrap();
        }),
    ];
    for (way, leave) in ways {
        let scene = Scene::new();
        let ui = &scene.ui;
        let row = scene.add(scene.column, WidgetKind::Row, &[]);
        let button = scene.add(row, WidgetKind::Button, &[titled("Go")]);
        let (menu, _) = scene.give(button, "One");
        ui.settle();
        scene.focus(scene.input);
        let _closing = Closing::noted();
        let app = ui.app.clone();
        let mut done = 0;
        scene.while_open(scene.window, button, move |native| {
            if done == 0 {
                // It follows what is changed.
                let two = app.create(WidgetKind::MenuItem).unwrap();
                app.set(two, PropertyId::Text, "Two").unwrap();
                app.append(menu, two).unwrap();
                done = 1;
            } else if done == 1 && texts(native) == ["One", "Two"] {
                assert!(!IS_CANCELLED.get());
                assert!(native.itemAtIndex(1).unwrap().isEnabled());
                leave(&app, button, row);
                done = 2;
            }
            // Only that it is told to closes it.
            false
        });
        assert!(ui.is_focused(scene.input), "{way}");
        assert_eq!(ui.take_events(), []);
    }
}

fn a_window_and_a_dialog_take_their_open_menu_along() {
    stand_in();
    let scene = Scene::new();
    let ui = &scene.ui;
    scene.focus(scene.input);
    let _closing = Closing::noted();
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.length(dialog, PropertyId::Width, 150.0);
    ui.length(dialog, PropertyId::Height, 60.0);
    let button = scene.add(dialog, WidgetKind::Button, &[titled("Go")]);
    let (menu, _) = scene.give(button, "One");
    scene.give(scene.column, "Outer");
    ui.app.open(dialog, scene.window).unwrap();
    ui.settle();
    // Nothing opens behind it.
    scene.right_click(scene.column);
    scene.expect_none();
    let app = ui.app.clone();
    let mut is_done = false;
    scene.while_open(dialog, button, move |_| {
        if !std::mem::replace(&mut is_done, true) {
            app.close(dialog).unwrap();
        }
        false
    });
    assert!(ui.app.kind(menu).is_err());
    ui.wait_for("the focus", || ui.is_focused(scene.input));

    let ways: [fn(&Application, NodeId); 2] = [
        |app, window| app.set(window, PropertyId::Visible, false).unwrap(),
        |app, window| app.destroy(window).unwrap(),
    ];
    let other = ui.window(&[]).0;
    for leave in ways {
        ui.set(scene.window, PropertyId::Visible, true);
        ui.settle();
        let (app, window) = (ui.app.clone(), scene.window);
        let mut is_done = false;
        scene.while_open(window, scene.column, move |_| {
            if !std::mem::replace(&mut is_done, true) {
                leave(&app, window);
            }
            false
        });
    }
    assert_eq!(ui.app.roots(), [other]);
}

define_class!(
    /// A view that takes a click also in a window behind others, where the tests have
    /// theirs, and does nothing with it.
    // SAFETY: `NSView` has no requirements for this method, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    struct Plain;

    impl Plain {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }
    }
);

define_class!(
    /// The same, which counts the clicks and keeps them.
    // SAFETY: the class above has no requirements either, and there is no `Drop`.
    #[unsafe(super = Plain)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<usize>]
    struct Taker;

    impl Taker {
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _: &NSEvent) {
            self.ivars().set(self.ivars().get() + 1);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            self.ivars().set(self.ivars().get() + 1);
        }
    }
);

fn a_view_of_the_application_keeps_the_clicks_that_it_uses() {
    stand_in();
    let scene = Scene::new();
    let ui = &scene.ui;
    let area = NSRect::new(NSPoint::ZERO, NSSize::new(100.0, 40.0));
    // SAFETY: the initializer of `NSView`.
    let plain: Retained<Plain> =
        unsafe { msg_send![Plain::alloc(main_thread()), initWithFrame: area] };
    let taker = Taker::alloc(main_thread()).set_ivars(Cell::new(0));
    // SAFETY: the initializer of `NSView`.
    let taker: Retained<Taker> = unsafe { msg_send![super(taker), initWithFrame: area] };
    let hosts: [&NSView; 2] = [&plain, &taker];
    let hosts = hosts.map(|view| {
        let host = scene.add(scene.column, WidgetKind::NativeHost, &[]);
        ui.length(host, PropertyId::Width, 100.0);
        ui.length(host, PropertyId::Height, 40.0);
        attach(&ui.app, host, view).unwrap();
        scene.give(host, "Host");
        host
    });
    ui.settle();
    let click_twice = |host| {
        scene.right_click(host);
        ui.click(scene.window, scene.place(scene.window, host), CONTROL, 1);
    };
    click_twice(hosts[0]);
    ui.wait_for("both menus", || OPENED.with_borrow(Vec::len) == 2);
    OPENED.take();
    click_twice(hosts[1]);
    ui.wait_for("both clicks", || taker.ivars().get() == 2);
    scene.expect_none();
    ui.set(hosts[1], PropertyId::Enabled, false);
    scene.give(scene.column, "Outer");
    ui.settle();
    scene.right_click(hosts[1]);
    assert_eq!(scene.opened(), ["Outer"]);
}

fn items_for_the_application_stay_in_a_context_menu() {
    stand_in();
    let scene = Scene::new();
    let ui = &scene.ui;
    ui.settle();
    turn_to(&ui.native(scene.window));
    ui.settle();
    let before = texts(&own_menu());
    let (menu, _) = scene.give(scene.column, "One");
    for (title, own) in [("About us", MenuRole::About), ("Leave", MenuRole::Quit)] {
        scene.item(menu, &[titled(title), role(own)]);
    }
    ui.settle();
    scene.right_click(scene.column);
    assert_eq!(scene.opened(), ["One", "About us", "Leave"]);
    assert_eq!(texts(&own_menu()), before);
}

fn a_shortcut_in_an_open_context_menu_is_that_of_the_bar() {
    stand_in();
    let scene = Scene::new();
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
    let (menu, _) = scene.give(scene.column, "One");
    scene.item(menu, &[titled("Also"), keys("Ctrl+S")]);
    scene.item(menu, &[titled("Alone"), keys("Ctrl+T")]);
    let copy = scene.item(menu, &[titled("Shown")]);
    let copy_role = Value::Enum(EnumValue::MenuRole(MenuRole::Copy));
    ui.set(copy, PropertyId::Role, copy_role);
    ui.settle();
    turn_to(&ui.native(scene.window));
    ui.settle();
    for (key, chosen) in [(Key("s", 1), vec![save]), (Key("t", 17), vec![])] {
        scene.while_open(scene.window, scene.column, move |menu| {
            let [down, _] = key_events(0, COMMAND, key, false);
            platform().postEvent_atStart(&down, true);
            // SAFETY: the mode is a constant of the system.
            let mode = unsafe { NSDefaultRunLoopMode };
            // It is the event that AppKit is at from now on.
            let down = platform().nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::KeyDown,
                None,
                mode,
                true,
            );
            assert!(menu.performKeyEquivalent(&down.unwrap()));
            true
        });
        ui.pass();
        ui.settle();
        let events = ui.take_events();
        let clicked: Vec<NodeId> = events.iter().map(|event| event.0).collect();
        assert_eq!(clicked, chosen);
    }
}
