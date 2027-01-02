//! A Window in a window that a program of AppKit has made, with a loop of that program.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use nativane_appkit::Running;
use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSBackingStoreType, NSButton, NSEvent, NSEventMask, NSEventModifierFlags,
    NSEventTrackingRunLoopMode, NSEventType, NSMenu, NSModalPanelRunLoopMode, NSTextField, NSView,
    NSWindow, NSWindowOrderingMode, NSWindowStyleMask,
};
use nativane_core::{
    Action, ActionError, Application, EventKind, Length, NodeId, Observed, PropertyId, UsageError,
    Value, WidgetKind,
};
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Imp, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_core_foundation::{
    CFRunLoop, CFRunLoopActivity, CFRunLoopObserver, kCFRunLoopCommonModes,
};
use objc2_foundation::{
    NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSRunLoop, NSRunLoopMode, NSSize, NSString,
};

use crate::support::{
    BACK_TAB, ESCAPE, Key, RETURN, TAB, Test, Ui, click_event, handled, in_its_own_process,
    key_events, main_thread, platform, repeat,
};
use crate::{context_menu, tests};

tests![
    the_view_asks_for_the_size_of_its_content,
    what_is_below_the_view_moves_with_the_height_for_its_width,
    tab_goes_into_the_tree_and_out_again_in_both_directions,
    tab_goes_around_where_nothing_else_is,
    tab_goes_on_in_the_tree_and_out_of_it_from_where_the_focus_was,
    tab_goes_on_in_the_tree_that_had_the_focus_last,
    a_control_of_the_program_that_had_the_focus_ends_the_place,
    return_stays_in_the_tree_and_escape_leaves_it,
    a_primary_button_leaves_the_window_its_default_button,
    the_program_gives_the_view_the_focus,
    the_window_closes_with_the_window_around_it,
    a_view_that_is_held_keeps_the_window_open,
    the_view_stays_empty_when_the_application_ends_first,
    closing_the_window_in_a_handler_ends_the_application,
    a_dialog_is_over_the_window_around_and_goes_with_the_view,
    a_dialog_goes_with_the_window_around,
    a_message_and_a_dialog_for_files_are_over_the_window_around,
    dialogs_of_two_views_in_one_window_come_one_after_the_other,
    a_sheet_of_the_program_keeps_the_user_out,
    two_applications_are_in_one_window,
    what_is_around_the_view_hides_the_tree,
    the_view_moves_to_another_window_and_is_dark_as_that_is,
    a_menu_of_the_window_is_not_shown,
    the_view_has_the_name_of_the_window,
    a_context_menu_opens_in_the_tree_alone,
    turns_run_in_the_loops_of_appkit,
    the_clipboard_answers_in_the_loop_of_the_program,
    what_cannot_be_embedded_is_refused,
    a_window_that_is_destroyed_at_once_leaves_an_empty_view,
    the_program_keeps_what_it_has_set_up,
    the_end_of_the_process_closes_the_window,
    the_loop_sleeps_after_the_end_while_the_application_is_held,
    a_modal_window_of_the_program_keeps_the_user_out,
    the_application_ends_with_a_dialog_open,
    the_application_ends_with_a_panel_open,
    the_application_ends_with_a_context_menu_open,
    terminate_in_a_handler_ends_the_process,
    terminate_with_a_dialog_open,
    terminate_with_a_panel_open,
    terminate_with_a_context_menu_open,
];

/// Those that need a process of their own.
pub const CHILDREN: &[Test] = &[
    ("open_a_message_and_a_panel", open_a_message_and_a_panel),
    ("copy_and_paste", copy_and_paste),
    ("keep_what_is_set_up", keep_what_is_set_up),
    ("end_with_terminate", end_with_terminate),
    ("quit_with_a_panel", quit_with_a_panel),
    ("terminate_in_a_handler", terminate_in_a_handler),
    ("terminate_with_a_dialog", terminate_with_a_dialog),
    ("terminate_with_a_panel", terminate_with_a_panel),
    ("terminate_with_a_menu", terminate_with_a_menu),
];

const PATIENCE: Duration = Duration::from_secs(20);

type BoxError = Box<dyn std::error::Error + Send + Sync>;

define_class!(
    /// A window of a program, and what reaches it.
    // SAFETY: `NSWindow` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSWindow)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<RefCell<Vec<&'static str>>>]
    pub struct AroundWindow;

    impl AroundWindow {
        #[unsafe(method(cancelOperation:))]
        fn cancel(&self, _: Option<&AnyObject>) {
            self.ivars().borrow_mut().push("escape");
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let name = match event.keyCode() {
                53 => "escape",
                36 => "return",
                _ => "key",
            };
            self.ivars().borrow_mut().push(name);
        }

        #[unsafe(method(pressed:))]
        fn pressed(&self, _: Option<&AnyObject>) {
            self.ivars().borrow_mut().push("default");
        }

        #[unsafe(method(worksWhenModal))]
        fn works_when_modal(&self) -> bool {
            WORKS_WHEN_MODAL.get()
        }
    }
);

/// A window of a program: a field, below it a place for the page, below that another field
/// and a default button.
pub struct Around {
    pub window: Retained<AroundWindow>,
    before: Retained<NSTextField>,
    after: Retained<NSTextField>,
    button: Retained<NSButton>,
    seen: Rc<RefCell<Vec<&'static str>>>,
}

fn area(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

impl Around {
    pub fn new() -> Around {
        let main = main_thread();
        let seen = Rc::<RefCell<Vec<&'static str>>>::default();
        let this = AroundWindow::alloc(main).set_ivars(Rc::clone(&seen));
        // SAFETY: the initializer of `NSWindow`. It is not released when it closes, which the
        // next call sees to.
        let window: Retained<AroundWindow> = unsafe {
            msg_send![
                super(this),
                initWithContentRect: area(80.0, 80.0, 400.0, 400.0),
                styleMask: NSWindowStyleMask::Titled | NSWindowStyleMask::Resizable,
                backing: NSBackingStoreType::Buffered,
                defer: true,
            ]
        };
        // SAFETY: as above.
        unsafe { window.setReleasedWhenClosed(false) };
        let field = |y: f64| {
            let field = NSTextField::new(main);
            field.setFrame(area(10.0, y, 200.0, 24.0));
            field
        };
        let (before, after) = (field(360.0), field(40.0));
        let title = NSString::from_str("Default");
        // SAFETY: the window has the method, and lives longer than its button.
        let button = unsafe {
            let target: &AnyObject = &window;
            NSButton::buttonWithTitle_target_action(
                &title,
                Some(target),
                Some(sel!(pressed:)),
                main,
            )
        };
        button.setFrame(area(10.0, 4.0, 120.0, 30.0));
        button.setKeyEquivalent(&NSString::from_str("\r"));
        let content = window.contentView().unwrap();
        content.addSubview(&before);
        content.addSubview(&after);
        content.addSubview(&button);
        Around {
            window,
            before,
            after,
            button,
            seen,
        }
    }

    fn content(&self) -> Retained<NSView> {
        self.window.contentView().unwrap()
    }

    /// Puts the view between the two fields, also for Tab.
    pub fn put(&self, page: &Page) {
        let view = page.view();
        view.setFrame(area(0.0, 80.0, 400.0, 260.0));
        self.content().addSubview_positioned_relativeTo(
            &view,
            NSWindowOrderingMode::Above,
            Some(&self.before),
        );
        self.link(&view);
    }

    fn link(&self, view: &NSView) {
        // SAFETY: all are in the same window.
        unsafe {
            self.before.setNextKeyView(Some(view));
            view.setNextKeyView(Some(&self.after));
            self.after.setNextKeyView(Some(&self.before));
        }
        self.window.setInitialFirstResponder(Some(&self.before));
    }

    pub fn show(&self) {
        self.window.orderBack(None);
        turn_loop();
    }

    /// What `NSApplication` does with a key, in a window that is not in front: whoever watches
    /// the events of the process is asked, and then the window gets it.
    fn press(&self, held: NSEventModifierFlags, key: Key) {
        let [down, up] = key_events(self.window.windowNumber(), held, key, false);
        if passes(&down) {
            self.window.sendEvent(&down);
        }
        self.window.sendEvent(&up);
        turn_loop();
    }

    fn tap(&self, key: Key) {
        self.press(NSEventModifierFlags::empty(), key);
    }

    fn back(&self) {
        self.press(NSEventModifierFlags::Shift, BACK_TAB);
    }

    fn has_focus(&self, view: &NSView) -> bool {
        let focus = self.window.firstResponder();
        let focus = focus.and_then(|focus| focus.downcast::<NSView>().ok());
        focus.is_some_and(|focus| focus.isDescendantOf(view))
    }
}

impl Drop for Around {
    fn drop(&mut self) {
        self.window.orderOut(None);
    }
}

type Watch = dyn Fn(NonNull<NSEvent>) -> *mut NSEvent;
type Handler = block2::DynBlock<Watch>;
type AddMonitor = extern "C-unwind" fn(&AnyClass, Sel, NSEventMask, &Handler) -> *mut AnyObject;

thread_local! {
    /// What the backend does with an event that `NSApplication` is about to hand on.
    static HANDLER: RefCell<Option<block2::RcBlock<Watch>>> =
        const { RefCell::new(None) };
}
static ADD_MONITOR: OnceLock<Imp> = OnceLock::new();

extern "C-unwind" fn note_monitor(
    class: &AnyClass,
    name: Sel,
    events: NSEventMask,
    handler: &Handler,
) -> *mut AnyObject {
    // AppKit itself watches some, too.
    let of_backend =
        NSEventMask::KeyDown | NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
    if events == of_backend {
        HANDLER.set(Some(handler.copy()));
    }
    // SAFETY: only the type of the pointer changes, which is that of this method.
    let own: AddMonitor = unsafe { std::mem::transmute(*ADD_MONITOR.get().unwrap()) };
    own(class, name, events, handler)
}

/// Notes who watches the events of this process from now on. `NSApplication` asks them in no
/// certain order, so another one does not learn what has become of an event.
fn note_monitors() {
    ADD_MONITOR.get_or_init(|| {
        let name = sel!(addLocalMonitorForEventsMatchingMask:handler:);
        let method = NSEvent::class().class_method(name).unwrap();
        // SAFETY: the function has the signature of the method.
        unsafe {
            let new = std::mem::transmute::<AddMonitor, Imp>(note_monitor);
            method.set_implementation(new)
        }
    });
}

/// Whether an event gets past the backend.
fn passes(event: &NSEvent) -> bool {
    let handler = HANDLER.with_borrow(Clone::clone);
    handler.is_none_or(|handler| !handler.call((NonNull::from(event),)).is_null())
}

/// One round of the loop of a program.
fn turn_loop() {
    autoreleasepool(|_| {
        // SAFETY: the mode is a constant of the system.
        let mode = unsafe { NSDefaultRunLoopMode };
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
        let app = platform();
        let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&soon),
            mode,
            true,
        );
        if let Some(event) = event {
            app.sendEvent(&event);
        }
    });
}

#[track_caller]
pub fn wait_for(what: &str, mut is_done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !is_done() {
        assert!(Instant::now() < deadline, "never: {what}");
        turn_loop();
    }
}

/// An application with one embedded Window and a Column in it.
pub struct Page {
    pub app: Application,
    running: Running,
    window: NodeId,
    pub column: NodeId,
    /// Until the test lets it go.
    view: RefCell<Option<Retained<NSView>>>,
    closed: Rc<Cell<u32>>,
    clicked: Rc<RefCell<Vec<NodeId>>>,
}

pub fn page() -> Page {
    note_monitors();
    let mut made = None;
    let closed = Rc::new(Cell::new(0));
    let count = Rc::clone(&closed);
    let running = nativane_appkit::start(|app| {
        let window = app.create(WidgetKind::Window)?;
        let column = app.create(WidgetKind::Column)?;
        app.append(window, column)?;
        app.set_handler(window, EventKind::Closed, move |_| {
            count.set(count.get() + 1);
        })?;
        app.set_handler(window, EventKind::CloseRequested, |_| {
            panic!("nobody has asked");
        })?;
        let view = nativane_appkit::widget(app, window)?;
        made = Some((app.clone(), window, column, view));
        Ok::<_, BoxError>(())
    })
    .unwrap();
    let (app, window, column, view) = made.unwrap();
    Page {
        app,
        running,
        window,
        column,
        view: RefCell::new(Some(view)),
        closed,
        clicked: Rc::default(),
    }
}

impl Page {
    fn view(&self) -> Retained<NSView> {
        self.view.borrow().clone().expect("the view")
    }

    pub fn node(&self, parent: NodeId, kind: WidgetKind, text: &str) -> NodeId {
        let node = self.app.create(kind).unwrap();
        if !text.is_empty() {
            self.app.set(node, PropertyId::Text, text).unwrap();
        }
        self.app.append(parent, node).unwrap();
        node
    }

    fn add(&self, kind: WidgetKind, text: &str) -> NodeId {
        self.node(self.column, kind, text)
    }

    fn button(&self, parent: NodeId, text: &str) -> NodeId {
        let button = self.node(parent, WidgetKind::Button, text);
        let clicked = Rc::clone(&self.clicked);
        let note = move |event: &nativane_core::Event| clicked.borrow_mut().push(event.node);
        handled(self.app.set_handler(button, EventKind::Click, note));
        button
    }

    fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.app.set(node, property, value).unwrap();
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.app.observe(node).ok().flatten()
    }

    fn has_focus(&self, node: NodeId) -> bool {
        self.observe(node).is_some_and(|seen| seen.focused)
    }

    #[track_caller]
    pub fn settle(&self) {
        wait_for("it settles", || !self.app.is_turn_requested());
        // Once more for what is around it.
        turn_loop();
    }

    /// Opens a Dialog over the Window, with a button in it.
    fn dialog(&self, title: &str) -> (NodeId, NodeId) {
        let dialog = self.app.create(WidgetKind::Dialog).unwrap();
        self.set(dialog, PropertyId::Title, title);
        let button = self.button(dialog, "In the Dialog");
        self.app.open(dialog, self.window).unwrap();
        (dialog, button)
    }

    fn sheet(&self, node: NodeId) -> Retained<NSWindow> {
        self.running.appkit().window(node).expect("a sheet")
    }

    /// Whether a Dialog is on the screen, as a sheet of this window.
    fn is_over(&self, node: NodeId, window: &NSWindow) -> bool {
        let sheet = self.running.appkit().window(node);
        sheet.is_some_and(|sheet| {
            sheet.isVisible()
                && sheet
                    .sheetParent()
                    .is_some_and(|parent| std::ptr::eq(&*parent, window))
        })
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.running.quit();
        }
    }
}

const LONG: &str = "Several words that need more than one line where there is little room";

fn size_of(view: &NSView) -> (f64, f64) {
    let size = view.intrinsicContentSize();
    (size.width, size.height)
}

fn the_view_asks_for_the_size_of_its_content() {
    let page = page();
    let view = page.view();
    let label = page.add(WidgetKind::Label, LONG);
    page.settle();
    let natural = size_of(&view);
    assert!(natural.0 > 200.0 && natural.1 > 5.0, "{natural:?}");
    // In no other view it has that size.
    let frame = view.frame().size;
    assert_eq!((frame.width, frame.height), natural);

    let around = Around::new();
    around.content().addSubview(&view);
    view.setFrameSize(NSSize::new(100.0, 200.0));
    let narrow = size_of(&view);
    assert_eq!(narrow.0, natural.0);
    assert!(narrow.1 > 2.0 * natural.1, "{narrow:?} {natural:?}");
    // The content has its new frames at once.
    let seen = page.running.appkit().view(label).unwrap().frame().size;
    assert!(seen.width <= 105.0, "{seen:?}");

    page.set(label, PropertyId::Text, "Short");
    page.settle();
    let short = size_of(&view);
    assert!(short.0 < 100.0 && short.1 == natural.1, "{short:?}");
    let width = Length::px(300.0).unwrap();
    page.set(page.window, PropertyId::Width, width);
    page.settle();
    assert_eq!(size_of(&view), (300.0, short.1));
    page.set(page.window, PropertyId::Visible, false);
    page.settle();
    assert_eq!(size_of(&view), (0.0, 0.0));
    assert!(page.observe(label).is_none());
}

fn what_is_below_the_view_moves_with_the_height_for_its_width() {
    let page = page();
    page.add(WidgetKind::Label, LONG);
    let around = Around::new();
    let (view, content) = (page.view(), around.content());
    let below = &around.after;
    for view in [&*view, &**below] {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
    }
    content.addSubview(&view);
    let sides = [
        view.topAnchor()
            .constraintEqualToAnchor(&content.topAnchor()),
        view.leadingAnchor()
            .constraintEqualToAnchor(&content.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor()),
        below
            .topAnchor()
            .constraintEqualToAnchor(&view.bottomAnchor()),
    ];
    sides.iter().for_each(|side| side.setActive(true));
    around.show();
    page.settle();
    let height = |width: f64| {
        around.window.setContentSize(NSSize::new(width, 400.0));
        around.window.layoutIfNeeded();
        assert_eq!(view.frame().size.width, content.frame().size.width);
        let below = below.frameForAlignmentRect(below.alignmentRectForFrame(below.frame()));
        let gap = view.frame().origin.y - (below.origin.y + below.size.height);
        assert!(gap.abs() < 3.0, "{gap}");
        view.frame().size.height
    };
    let one = height(600.0);
    let more = height(120.0);
    assert!(more > 2.0 * one, "{more} {one}");
    assert_eq!(height(600.0), one);
    // Not less than what the longest word needs.
    height(5.0);
    assert!(view.frame().size.width > 20.0, "{:?}", view.frame());
}

/// Whether both fields and both inputs get the focus, forward and backward.
#[track_caller]
fn go_round(around: &Around, page: &Page, [first, second]: [NodeId; 2]) {
    let stops: [(&str, &dyn Fn() -> bool); 4] = [
        ("the field before", &|| around.has_focus(&around.before)),
        ("the first input", &|| page.has_focus(first)),
        ("the second input", &|| page.has_focus(second)),
        ("the field after", &|| around.has_focus(&around.after)),
    ];
    // Without the setting for it Tab does not stop at a button.
    around.window.makeFirstResponder(Some(&around.before));
    for (name, has_focus) in &stops[1..] {
        around.tap(TAB);
        assert!(has_focus(), "Tab does not lead to {name}");
    }
    for (name, has_focus) in stops[..3].iter().rev() {
        around.back();
        assert!(has_focus(), "Tab does not lead back to {name}");
    }
}

fn tab_goes_into_the_tree_and_out_again_in_both_directions() {
    let page = page();
    let around = Around::new();
    // The first one is below the second, so its place is not that of the tree.
    let column = page.column;
    page.set(column, PropertyId::Gap, 10.0);
    let inputs = [
        page.add(WidgetKind::TextInput, ""),
        page.add(WidgetKind::TextInput, ""),
    ];
    around.put(&page);
    around.show();
    page.settle();
    go_round(&around, &page, inputs);
    // Another control comes to the front of the others.
    let row = page.app.create(WidgetKind::Row).unwrap();
    page.app.insert(column, row, 0).unwrap();
    let new = page.node(row, WidgetKind::TextInput, "");
    page.app.destroy(inputs[1]).unwrap();
    page.settle();
    go_round(&around, &page, [new, inputs[0]]);

    // A window that finds the order itself goes by the places.
    around.window.setAutorecalculatesKeyViewLoop(true);
    let late = NSTextField::new(main_thread());
    late.setFrame(area(300.0, 4.0, 60.0, 24.0));
    around.content().addSubview(&late);
    around.window.makeFirstResponder(Some(&around.before));
    around.tap(TAB);
    assert!(page.has_focus(new));
    around.tap(TAB);
    assert!(page.has_focus(inputs[0]));
    around.tap(TAB);
    assert!(around.has_focus(&around.after));
    around.back();
    assert!(page.has_focus(inputs[0]));
}

fn tab_goes_around_where_nothing_else_is() {
    let page = page();
    let around = Around::new();
    let inputs = [
        page.add(WidgetKind::TextInput, ""),
        page.add(WidgetKind::TextInput, ""),
    ];
    for view in around.content().subviews().to_vec() {
        view.removeFromSuperview();
    }
    around.content().addSubview(&page.view());
    page.view().setFrame(around.content().bounds());
    around.show();
    page.settle();
    page.app.focus(inputs[0]).unwrap();
    page.settle();
    around.tap(TAB);
    assert!(page.has_focus(inputs[1]));
    around.tap(TAB);
    assert!(page.has_focus(inputs[0]));
    around.back();
    assert!(page.has_focus(inputs[1]));
}

/// A control in the tree loses the focus to nobody.
fn tab_goes_on_in_the_tree_and_out_of_it_from_where_the_focus_was() {
    let page = page();
    let around = Around::new();
    let [first, second] = [(); 2].map(|()| page.add(WidgetKind::TextInput, ""));
    around.put(&page);
    around.show();
    page.settle();
    // The places of the focus before, and where it is then.
    let lose = |node, is_back| {
        page.app.focus(node).unwrap();
        page.settle();
        assert!(page.has_focus(node));
        page.set(node, PropertyId::Enabled, false);
        page.settle();
        assert!(!page.has_focus(first) && !page.has_focus(second));
        if is_back {
            around.back()
        } else {
            around.tap(TAB)
        }
        page.set(node, PropertyId::Enabled, true);
        page.settle();
    };
    lose(first, false);
    assert!(page.has_focus(second));
    lose(second, true);
    assert!(page.has_focus(first));
    lose(second, false);
    assert!(around.has_focus(&around.after));
    lose(first, true);
    assert!(around.has_focus(&around.before));
}

/// The place in a tree ends as another one in the window gets the focus.
fn tab_goes_on_in_the_tree_that_had_the_focus_last() {
    let page = page();
    let around = Around::new();
    let in_first = [(); 2].map(|()| page.add(WidgetKind::TextInput, ""));
    around.put(&page);
    let window = page.app.create(WidgetKind::Window).unwrap();
    let column = page.node(window, WidgetKind::Column, "");
    let in_second = [(); 2].map(|()| page.node(column, WidgetKind::TextInput, ""));
    let view = nativane_appkit::widget(&page.app, window).unwrap();
    view.setFrame(area(220.0, 0.0, 180.0, 70.0));
    around.content().addSubview(&view);
    around.show();
    page.settle();
    let disable = |node| {
        page.set(node, PropertyId::Enabled, false);
        page.settle();
        assert!(!page.has_focus(node));
    };
    let enable = |node| {
        page.set(node, PropertyId::Enabled, true);
        page.settle();
    };
    let click = |node| {
        let native = page.running.appkit().view(node).unwrap();
        around.window.makeFirstResponder(Some(&native));
    };
    let focus = |node| {
        page.app.focus(node).unwrap();
        page.settle();
    };
    for by_user in [true, false] {
        focus(in_first[0]);
        disable(in_first[0]);
        // At once, as a handler does.
        if by_user {
            click(in_second[0]);
        } else {
            focus(in_second[0]);
        }
        disable(in_second[0]);
        around.tap(TAB);
        assert!(page.has_focus(in_second[1]), "by the user: {by_user}");
        enable(in_first[0]);
        enable(in_second[0]);
    }
}

/// Nothing of the program tells the core of it.
fn a_control_of_the_program_that_had_the_focus_ends_the_place() {
    let page = page();
    let around = Around::new();
    let [first, second] = [(); 2].map(|()| page.add(WidgetKind::TextInput, ""));
    around.put(&page);
    around.show();
    page.settle();
    page.app.focus(first).unwrap();
    page.settle();
    page.set(first, PropertyId::Enabled, false);
    page.settle();
    around.window.makeFirstResponder(Some(&around.after));
    turn_loop();
    around.window.makeFirstResponder(None);
    around.seen.take();
    around.tap(TAB);
    assert!(!page.has_focus(second));
    assert_eq!(around.seen.take(), ["key"], "the program gets it");
}

fn return_stays_in_the_tree_and_escape_leaves_it() {
    let page = page();
    let around = Around::new();
    let input = page.add(WidgetKind::TextInput, "");
    let list = page.add(WidgetKind::Checkbox, "Mark");
    let primary = page.button(page.column, "Primary");
    page.set(primary, PropertyId::Primary, true);
    around.put(&page);
    around.show();
    page.settle();
    for node in [input, list] {
        page.app.focus(node).unwrap();
        page.settle();
        assert!(page.has_focus(node));
        around.seen.take();
        around.tap(RETURN);
        wait_for("the click", || !page.clicked.borrow().is_empty());
        assert_eq!(page.clicked.take(), [primary]);
        assert_eq!(around.seen.take(), [""; 0], "Return has left the tree");
        around.tap(ESCAPE);
        assert_eq!(around.seen.take(), ["escape"]);
        // With Command it is a shortcut of the program.
        let held = NSEventModifierFlags::Command;
        let [down, _] = key_events(around.window.windowNumber(), held, RETURN, false);
        assert!(passes(&down));
    }
    // Those keys come from `NSApplication`.
    let none = NSEventModifierFlags::empty();
    let [down, _] = key_events(around.window.windowNumber(), none, RETURN, false);
    platform().sendEvent(&down);
    wait_for("the click", || page.clicked.take() == [primary]);
    // Outside, nothing of the tree answers.
    around.window.makeFirstResponder(Some(&around.after));
    around.tap(RETURN);
    page.settle();
    assert!(page.clicked.take().is_empty());
}

fn a_primary_button_leaves_the_window_its_default_button() {
    let page = page();
    let around = Around::new();
    let cell = || {
        let cell = around.window.defaultButtonCell();
        let view = cell.and_then(|cell| {
            // SAFETY: the returned pointer holds the view.
            unsafe { cell.controlView() }
        });
        view.is_some_and(|view| std::ptr::eq(&*view, &***around.button))
    };
    assert!(cell());
    around.put(&page);
    let primary = page.button(page.column, "Primary");
    page.set(primary, PropertyId::Primary, true);
    around.show();
    page.settle();
    assert!(cell());
    let native = page.running.appkit().view(primary).unwrap();
    let native = native.downcast::<NSButton>().unwrap();
    assert!(native.bezelColor().is_some());
    page.set(primary, PropertyId::Primary, false);
    page.settle();
    assert!(native.bezelColor().is_none());
    assert!(cell());
}

fn the_program_gives_the_view_the_focus() {
    let page = page();
    let around = Around::new();
    page.add(WidgetKind::Label, "Text");
    let input = page.add(WidgetKind::TextInput, "");
    around.put(&page);
    around.show();
    page.settle();
    // Being shown does not take it.
    assert!(!page.has_focus(input));
    around.window.makeFirstResponder(Some(&page.view()));
    wait_for("the focus", || page.has_focus(input));
    // `focus` takes it from a control outside.
    around.window.makeFirstResponder(Some(&around.after));
    page.app.focus(input).unwrap();
    wait_for("the focus", || page.has_focus(input));
}

fn the_window_closes_with_the_window_around_it() {
    for is_turn_asked in [false, true] {
        let page = page();
        let label = page.add(WidgetKind::Label, "Text");
        let weak = autoreleasepool(|_| {
            let around = Around::new();
            around.put(&page);
            around.show();
            page.settle();
            page.view.take();
            if is_turn_asked {
                page.set(label, PropertyId::Text, "Other");
                assert!(page.app.is_turn_requested());
            }
            Weak::from_retained(&around.window)
        });
        assert!(weak.load().is_none(), "the backend holds the window");
        // It is not done in the middle of the end of a window.
        assert_eq!(page.closed.get(), 0);
        wait_for("the end", || !page.running.is_running());
        assert_eq!(page.closed.get(), 1);
    }
}

fn a_view_that_is_held_keeps_the_window_open() {
    let page = page();
    let input = page.add(WidgetKind::TextInput, "");
    let around = Around::new();
    around.put(&page);
    around.show();
    page.settle();
    assert!(page.observe(input).is_some());
    around.window.close();
    page.settle();
    assert!(page.observe(input).is_none());
    assert_eq!(page.closed.get(), 0);
    let other = Around::new();
    drop(around);
    other.put(&page);
    other.show();
    page.settle();
    assert!(page.observe(input).is_some());
    page.running.quit();
    assert_eq!(page.closed.get(), 1);
}

fn the_view_stays_empty_when_the_application_ends_first() {
    let page = page();
    let around = Around::new();
    let input = page.add(WidgetKind::TextInput, "");
    around.put(&page);
    around.show();
    page.settle();
    page.app.focus(input).unwrap();
    page.settle();
    page.running.quit();
    assert!(!page.running.is_running());
    assert_eq!(page.closed.get(), 1);
    let view = page.view();
    assert_eq!(view.subviews().count(), 0);
    assert_eq!(size_of(&view), (0.0, 0.0));
    assert!(view.window().is_some());
    // The window around goes on.
    around.window.makeFirstResponder(Some(&around.before));
    around.tap(TAB);
    assert!(around.has_focus(&around.after));
    page.running.quit();
    assert_eq!(page.closed.get(), 1);
}

fn closing_the_window_in_a_handler_ends_the_application() {
    let page = page();
    let around = Around::new();
    around.put(&page);
    around.show();
    let button = page.add(WidgetKind::Button, "Close");
    let (app, window) = (page.app.clone(), page.window);
    let close = move |_: &nativane_core::Event| app.close(window).unwrap();
    handled(page.app.set_handler(button, EventKind::Click, close));
    page.settle();
    let ended = Rc::new(Cell::new(0));
    let (own, closed) = (Rc::clone(&ended), Rc::clone(&page.closed));
    page.running.at_end(move || own.set(closed.get()));
    page.app.perform(button, &Action::Click).unwrap();
    wait_for("the end", || !page.running.is_running());
    assert_eq!((page.closed.get(), ended.get()), (1, 1));
    assert_eq!(page.view().subviews().count(), 0);
}

fn a_dialog_is_over_the_window_around_and_goes_with_the_view() {
    let page = page();
    let around = Around::new();
    let input = page.add(WidgetKind::TextInput, "");
    let (dialog, button) = page.dialog("Over it");
    // The view is in no window yet.
    page.settle();
    assert!(page.observe(button).is_none());
    around.put(&page);
    around.show();
    wait_for("the Dialog", || page.is_over(dialog, &around.window));
    assert!(page.observe(button).is_some());
    let focus = page.app.perform(input, &Action::Focus);
    assert_eq!(focus, Err(ActionError::Covered(dialog)));

    // On a page that is not shown, and back.
    page.view().setHidden(true);
    wait_for("it goes", || around.window.attachedSheet().is_none());
    assert!(page.observe(button).is_none());
    page.view().setHidden(false);
    wait_for("it is back", || page.is_over(dialog, &around.window));

    // Into another window.
    let other = Around::new();
    other.show();
    other.put(&page);
    wait_for("it follows", || page.is_over(dialog, &other.window));
    assert!(around.window.attachedSheet().is_none());
    page.app.close(dialog).unwrap();
    wait_for("its end", || other.window.attachedSheet().is_none());
    assert_eq!(page.closed.get(), 0);
}

fn a_dialog_goes_with_the_window_around() {
    let page = page();
    let (dialog, _) = page.dialog("Over it");
    let (window, sheet) = autoreleasepool(|_| {
        let around = Around::new();
        around.put(&page);
        around.show();
        wait_for("the Dialog", || page.is_over(dialog, &around.window));
        page.view.take();
        around.window.close();
        (
            Weak::from_retained(&around.window),
            Weak::from_retained(&page.sheet(dialog)),
        )
    });
    wait_for("the end", || !page.running.is_running());
    assert_eq!(page.closed.get(), 1);
    wait_for("the window goes", || window.load().is_none());
    assert!(sheet.load().is_none_or(|sheet| !sheet.isVisible()));
}

fn a_message_and_a_dialog_for_files_are_over_the_window_around() {
    // As for all tests with panels.
    in_its_own_process("open_a_message_and_a_panel", true);
}

fn open_a_message_and_a_panel() {
    let page = page();
    let around = Around::new();
    around.put(&page);
    around.show();
    page.settle();
    for kind in [WidgetKind::Message, WidgetKind::OpenDialog] {
        let node = page.app.create(kind).unwrap();
        page.set(node, PropertyId::Title, "Over it");
        page.app.open(node, page.window).unwrap();
        wait_for("it is there", || {
            around
                .window
                .attachedSheet()
                .is_some_and(|sheet| sheet.isVisible())
        });
        page.app.destroy(node).unwrap();
        wait_for("it goes", || around.window.attachedSheet().is_none());
    }
}

/// A second embedded Window of the same application, below the first.
fn second(page: &Page, around: &Around) -> (NodeId, NodeId, Retained<NSView>) {
    let window = page.app.create(WidgetKind::Window).unwrap();
    let view = nativane_appkit::widget(&page.app, window).unwrap();
    let button = page.button(window, "In the second");
    view.setFrame(area(220.0, 0.0, 180.0, 70.0));
    around.content().addSubview(&view);
    (window, button, view)
}

fn dialogs_of_two_views_in_one_window_come_one_after_the_other() {
    let page = page();
    let around = Around::new();
    let input = page.add(WidgetKind::TextInput, "");
    around.put(&page);
    let (window, button, _view) = second(&page, &around);
    around.show();
    page.settle();
    // The focus of one stays while the other is looked at.
    page.app.focus(input).unwrap();
    page.settle();
    assert!(page.has_focus(input) && page.observe(button).is_some());

    let (first, in_first) = page.dialog("First");
    wait_for("the first", || page.is_over(first, &around.window));
    // It is over all of the window.
    let click = page.app.perform(button, &Action::Click);
    assert_eq!(click, Err(ActionError::Covered(first)));
    let later = page.app.create(WidgetKind::Dialog).unwrap();
    let in_later = page.button(later, "In the second Dialog");
    page.app.open(later, window).unwrap();
    page.settle();
    assert!(page.is_over(first, &around.window));
    assert!(page.observe(in_later).is_none());
    let click = page.app.perform(in_later, &Action::Click);
    assert_eq!(click, Err(ActionError::Hidden));
    page.app.perform(in_first, &Action::Click).unwrap();
    wait_for("the click", || page.clicked.take() == [in_first]);

    page.app.close(first).unwrap();
    wait_for("the second", || page.is_over(later, &around.window));
    wait_for("it is seen", || page.observe(in_later).is_some());
    page.app.perform(in_later, &Action::Click).unwrap();
    wait_for("the click", || page.clicked.take() == [in_later]);
    page.app.close(later).unwrap();
    wait_for("the end of both", || {
        around.window.attachedSheet().is_none()
    });
    page.app.perform(button, &Action::Click).unwrap();
    wait_for("the click", || page.clicked.take() == [button]);

    // One that still waits can go.
    let (first, _) = page.dialog("First");
    wait_for("the first", || page.is_over(first, &around.window));
    let later = page.app.create(WidgetKind::Dialog).unwrap();
    page.app.open(later, window).unwrap();
    page.settle();
    page.app.close(later).unwrap();
    page.settle();
    assert!(page.is_over(first, &around.window));
    page.app.close(first).unwrap();
    wait_for("the end of it", || around.window.attachedSheet().is_none());
    page.settle();
    assert!(around.window.attachedSheet().is_none());
    page.app.perform(button, &Action::Click).unwrap();
    wait_for("the click", || page.clicked.take() == [button]);
}

fn a_sheet_of_the_program_keeps_the_user_out() {
    let page = page();
    let around = Around::new();
    let button = page.button(page.column, "Button");
    around.put(&page);
    around.show();
    page.settle();
    let own = Around::new();
    // As the backend does it, so that the window stays behind others.
    around.window.setLevel(-1);
    around
        .window
        .beginSheet_completionHandler(&own.window, None);
    let click = page.app.perform(button, &Action::Click);
    assert_eq!(click, Err(ActionError::Disabled));
    let (dialog, _) = page.dialog("Waits");
    page.settle();
    assert!(!page.is_over(dialog, &around.window));
    around.window.endSheet(&own.window);
    own.window.orderOut(None);
    wait_for("the Dialog", || page.is_over(dialog, &around.window));
}

fn two_applications_are_in_one_window() {
    for is_first_out_first in [true, false] {
        let around = Around::new();
        let pages = [page(), page()];
        let inputs = pages
            .each_ref()
            .map(|page| page.add(WidgetKind::TextInput, ""));
        for (page, x) in pages.iter().zip([0.0, 200.0]) {
            page.view().setFrame(area(x, 100.0, 190.0, 200.0));
            around.content().addSubview(&page.view());
        }
        let views = pages.each_ref().map(Page::view);
        around.link(&views[0]);
        // SAFETY: all are in the same window.
        unsafe {
            views[0].setNextKeyView(Some(&views[1]));
            views[1].setNextKeyView(Some(&around.after));
        }
        around.show();
        pages.iter().for_each(Page::settle);
        around.window.makeFirstResponder(Some(&around.before));
        for (page, input) in pages.iter().zip(inputs) {
            around.tap(TAB);
            assert!(page.has_focus(input));
        }
        around.tap(TAB);
        assert!(around.has_focus(&around.after));
        around.back();
        around.back();
        assert!(pages[0].has_focus(inputs[0]) && !pages[1].has_focus(inputs[1]));

        let (ends, stays) = match is_first_out_first {
            true => (0, 1),
            false => (1, 0),
        };
        pages[ends].running.quit();
        assert_eq!(pages[ends].closed.get(), 1);
        around.window.makeFirstResponder(Some(&around.before));
        around.tap(TAB);
        assert!(pages[stays].has_focus(inputs[stays]));
        around.tap(TAB);
        assert!(around.has_focus(&around.after));
        assert!(pages[stays].running.is_running());
    }
}

fn what_is_around_the_view_hides_the_tree() {
    let page = page();
    let around = Around::new();
    let button = page.button(page.column, "Button");
    page.settle();
    assert!(page.observe(button).is_none());
    let click = || page.app.perform(button, &Action::Click);
    assert_eq!(click(), Err(ActionError::Hidden));
    let inner = NSView::new(main_thread());
    inner.setFrame(area(0.0, 0.0, 300.0, 300.0));
    around.content().addSubview(&inner);
    inner.addSubview(&page.view());
    page.view().setFrame(inner.bounds());
    around.show();
    page.settle();
    assert!(page.observe(button).is_some());
    click().unwrap();
    inner.setHidden(true);
    assert!(page.observe(button).is_none());
    assert_eq!(click(), Err(ActionError::Hidden));
    inner.setHidden(false);
    around.window.orderOut(None);
    assert_eq!(click(), Err(ActionError::Hidden));
    // The program does both.
    around.show();
    for action in [
        Action::Close,
        Action::Resize {
            width: Some(200.0),
            height: None,
        },
    ] {
        let result = page.app.perform(page.window, &action);
        assert_eq!(result, Err(ActionError::Unsupported));
    }
}

/// The brightness of the brightest pixel that is there, and how much of it is.
fn ink(page: &Page, node: NodeId) -> (u8, u8) {
    let png = page.app.capture(node).unwrap().png;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!(info.color_type.samples(), 4);
    let pixels = bytes[..info.buffer_size()].as_chunks::<4>().0.iter();
    // The corner has nothing in it, so no background either.
    assert_eq!(bytes[3], 0);
    let covered = pixels.filter(|pixel| pixel[3] > 200);
    let bright = covered.map(|pixel| pixel[1]).max().unwrap_or(0);
    (bright, bytes[3])
}

fn the_view_moves_to_another_window_and_is_dark_as_that_is() {
    let page = page();
    let label = page.add(WidgetKind::Label, "Text with some ink");
    page.set(
        page.column,
        PropertyId::Padding,
        nativane_core::Insets::uniform(8.0).unwrap(),
    );
    let look = |around: &Around, name| {
        let look = NSAppearance::appearanceNamed(name);
        around.window.setAppearance(look.as_deref());
    };
    // SAFETY: constants of the system.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let arounds = [Around::new(), Around::new()];
    look(&arounds[0], light);
    look(&arounds[1], dark);
    arounds[0].put(&page);
    arounds[0].show();
    page.settle();
    assert!(page.observe(label).is_some());
    assert!(ink(&page, page.window).0 < 100);
    arounds[1].show();
    arounds[1].put(&page);
    page.settle();
    assert!(page.observe(label).is_some());
    assert!(ink(&page, page.window).0 > 150);
    // And while it is open.
    look(&arounds[1], light);
    page.settle();
    assert!(ink(&page, page.window).0 < 100);
}

fn a_menu_of_the_window_is_not_shown() {
    let page = page();
    let around = Around::new();
    let before = platform().mainMenu();
    let menu = page.node(page.window, WidgetKind::Menu, "File");
    let item = page.node(menu, WidgetKind::MenuItem, "Save");
    page.add(WidgetKind::Label, "Text");
    around.put(&page);
    around.show();
    let (dialog, _) = page.dialog("Over it");
    wait_for("the Dialog", || page.is_over(dialog, &around.window));
    assert_eq!(platform().mainMenu(), before);
    let click = page.app.perform(item, &Action::Click);
    assert!(click.is_err(), "{click:?}");
    page.app.close(dialog).unwrap();
    wait_for("its end", || around.window.attachedSheet().is_none());
    let click = page.app.perform(item, &Action::Click);
    assert_eq!(click, Err(ActionError::Unsupported));
}

fn the_view_has_the_name_of_the_window() {
    let page = page();
    let name = || {
        page.view()
            .accessibilityLabel()
            .map(|name| name.to_string())
    };
    page.set(page.window, PropertyId::Title, "Settings");
    page.settle();
    assert_eq!(name().as_deref(), Some("Settings"));
    page.set(page.window, PropertyId::AccessibleLabel, "All settings");
    page.settle();
    assert_eq!(name().as_deref(), Some("All settings"));
    page.set(page.window, PropertyId::AccessibleLabel, "");
    page.settle();
    assert_eq!(name().as_deref(), Some("Settings"));
}

fn a_context_menu_opens_in_the_tree_alone() {
    context_menu::stand_in();
    let page = page();
    let around = Around::new();
    let label = page.add(WidgetKind::Label, "Text");
    let menu = page.app.create(WidgetKind::Menu).unwrap();
    page.node(menu, WidgetKind::MenuItem, "Open");
    page.app.set_context_menu(label, Some(menu)).unwrap();
    around.put(&page);
    around.show();
    page.settle();
    let click = |place: NSPoint| {
        let number = around.window.windowNumber();
        let none = NSEventModifierFlags::empty();
        let event = click_event(number, NSEventType::RightMouseDown, place, none, 1);
        passes(&event)
    };
    let native = page.running.appkit().view(label).unwrap();
    let on_label = native.convertPoint_toView(NSPoint::new(5.0, 5.0), None);
    assert!(!click(on_label), "the event went on");
    assert_eq!(context_menu::take_opened(), [["Open"]]);
    // Beside the view, and where something of the program lies over it.
    assert!(click(NSPoint::new(300.0, 20.0)));
    let over = NSView::new(main_thread());
    over.setFrame(around.content().bounds());
    around.content().addSubview(&over);
    assert!(click(on_label));
    assert!(context_menu::take_opened().is_empty());
}

fn turns_run_in_the_loops_of_appkit() {
    let page = page();
    let around = Around::new();
    let label = page.add(WidgetKind::Label, "Before");
    around.put(&page);
    around.show();
    page.settle();
    // Those of a modal window, and of a menu or a border that the mouse drags.
    // SAFETY: constants of the system.
    let modes: [&NSRunLoopMode; 2] =
        unsafe { [NSModalPanelRunLoopMode, NSEventTrackingRunLoopMode] };
    for mode in modes {
        page.set(label, PropertyId::Text, mode.to_string());
        assert!(page.app.is_turn_requested());
        let timer = repeat(|| ());
        let deadline = Instant::now() + PATIENCE;
        while page.app.is_turn_requested() {
            assert!(Instant::now() < deadline, "no turn in {mode}");
            let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
            NSRunLoop::mainRunLoop().runMode_beforeDate(mode, &soon);
        }
        timer.invalidate();
    }
}

fn the_clipboard_answers_in_the_loop_of_the_program() {
    // With a locked screen, animations of the tests before never end, and hold all threads that
    // macOS lets a process have for its calls to the clipboard.
    in_its_own_process("copy_and_paste", true);
}

fn copy_and_paste() {
    let page = page();
    let pasted = Rc::<RefCell<Option<String>>>::default();
    page.app.copy_text("from the tree").unwrap();
    let own = Rc::clone(&pasted);
    page.app
        .paste_text(move |text| {
            own.replace(Some(text));
        })
        .unwrap();
    wait_for("an answer", || pasted.borrow().is_some());
    assert_eq!(pasted.take().as_deref(), Some("from the tree"));
}

fn what_cannot_be_embedded_is_refused() {
    let page = page();
    let refused = |node| {
        let result = nativane_appkit::widget(&page.app, node);
        matches!(result, Err(UsageError::NotEmbeddable(_)))
    };
    assert!(refused(page.column));
    let same = nativane_appkit::widget(&page.app, page.window).unwrap();
    assert_eq!(same, page.view());
    // In a window of its own.
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    ui.settle();
    let result = nativane_appkit::widget(&ui.app, window);
    assert!(matches!(result, Err(UsageError::NotEmbeddable(_))));
    // Nobody has the view any more, but no turn has run yet.
    drop(same);
    autoreleasepool(|_| drop(page.view.take()));
    assert!(refused(page.window));
    wait_for("the end", || !page.running.is_running());
}

fn a_window_that_is_destroyed_at_once_leaves_an_empty_view() {
    let page = page();
    let window = page.app.create(WidgetKind::Window).unwrap();
    let view = nativane_appkit::widget(&page.app, window).unwrap();
    page.app.destroy(window).unwrap();
    page.settle();
    assert_eq!(view.subviews().count(), 0);
    assert_eq!(size_of(&view), (0.0, 0.0));
    let failed = nativane_appkit::start(|_| Err("no".into()));
    assert!(matches!(failed, Err(nativane_appkit::RunError::Build(_))));
    assert!(page.running.is_running());
}

fn the_program_keeps_what_it_has_set_up() {
    in_its_own_process("keep_what_is_set_up", true);
}

fn the_end_of_the_process_closes_the_window() {
    in_its_own_process("end_with_terminate", true);
}

define_class!(
    /// The delegate of a program.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct Delegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: all of its methods are optional.
    unsafe impl NSApplicationDelegate for Delegate {}
);

/// The policy, the delegate and the menu are those of the program, also with a Dialog, and once
/// the application has ended.
fn keep_what_is_set_up() {
    let main = main_thread();
    let app = platform();
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // SAFETY: the initializer of `NSObject`.
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(main), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    let menu = NSMenu::new(main);
    app.setMainMenu(Some(&menu));
    let check = |app: &NSApplication| {
        let policy = app.activationPolicy();
        assert_eq!(policy, NSApplicationActivationPolicy::Accessory);
        let own: Retained<AnyObject> = app.delegate().expect("the delegate").into();
        assert!(own.downcast_ref::<Delegate>().is_some());
        assert_eq!(app.mainMenu().as_deref(), Some(&*menu));
        assert!(!app.isActive());
    };
    let page = page();
    check(&app);
    let around = Around::new();
    around.put(&page);
    around.show();
    let (dialog, _) = page.dialog("Over it");
    wait_for("the Dialog", || page.is_over(dialog, &around.window));
    check(&app);
    page.running.quit();
    turn_loop();
    check(&app);
}

/// `terminate` ends the process, and no turn comes after it.
fn end_with_terminate() {
    let page = page();
    let around = Around::new();
    around.put(&page);
    around.show();
    page.settle();
    let window = page.window;
    let print = |_: &nativane_core::Event| println!("{}", crate::support::DONE);
    handled(page.app.set_handler(window, EventKind::Closed, print));
    platform().terminate(None);
}

/// How often the loop is about to sleep in some rounds of the loop of a program.
fn sleeps() -> u32 {
    let count = Rc::new(Cell::new(0));
    let own = Rc::clone(&count);
    let block = block2::RcBlock::new(move |_, _| own.set(own.get() + 1));
    let activity = CFRunLoopActivity::BeforeWaiting.0;
    // SAFETY: the block is called with these two arguments on this thread, the main one.
    let observer =
        unsafe { CFRunLoopObserver::with_handler(None, activity, true, 0, Some(&block)) };
    let observer = observer.expect("an observer");
    let main = CFRunLoop::main().expect("the loop");
    // SAFETY: a constant of the system.
    main.add_observer(Some(&observer), unsafe { kCFRunLoopCommonModes });
    (0..20).for_each(|_| turn_loop());
    observer.invalidate();
    count.get()
}

/// A program may keep the application, which `Ui::application` and the closure of `start` give
/// it. That costs nothing once it has ended.
fn the_loop_sleeps_after_the_end_while_the_application_is_held() {
    for is_quit in [true, false] {
        let page = page();
        let around = Around::new();
        around.put(&page);
        around.show();
        page.settle();
        if is_quit {
            page.running.quit();
        } else {
            page.app.close(page.window).unwrap();
            wait_for("the end", || !page.running.is_running());
        }
        (0..3).for_each(|_| turn_loop());
        // A few for each round, and thousands if the backend wakes the loop for ever.
        let count = sleeps();
        assert!(
            count < 200,
            "the loop went to sleep {count} times, quit: {is_quit}"
        );
    }
}

thread_local! {
    /// What the window of a test answers to `worksWhenModal`.
    static WORKS_WHEN_MODAL: Cell<bool> = const { Cell::new(false) };
    /// What `NSApplication` answers to `modalWindow`.
    static MODAL: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
}

extern "C-unwind" fn modal_window(_: &NSApplication, _: Sel) -> *mut NSWindow {
    MODAL.with_borrow(|modal| {
        modal
            .clone()
            .map_or(std::ptr::null_mut(), Retained::autorelease_return)
    })
}

/// A modal window of the program, as `runModal` of an alert makes one, without one that comes
/// to the front: `NSApplication` only says that there is one. AppKit keeps the events of the
/// mouse from other windows before anybody sees them, so this is about `perform`, and about
/// events that the program hands on itself.
struct Modal(Imp);

impl Modal {
    fn stand_in() -> Modal {
        let method = NSApplication::class()
            .instance_method(sel!(modalWindow))
            .unwrap();
        // SAFETY: only the type of the pointer changes, and the function has the signature of
        // the method.
        let new = unsafe { std::mem::transmute::<*const (), Imp>(modal_window as *const ()) };
        // SAFETY: as above.
        Modal(unsafe { method.set_implementation(new) })
    }
}

impl Drop for Modal {
    fn drop(&mut self) {
        MODAL.take();
        WORKS_WHEN_MODAL.set(false);
        let method = NSApplication::class()
            .instance_method(sel!(modalWindow))
            .unwrap();
        // SAFETY: what was there before.
        unsafe { method.set_implementation(self.0) };
    }
}

fn a_modal_window_of_the_program_keeps_the_user_out() {
    context_menu::stand_in();
    let page = page();
    let around = Around::new();
    let label = page.add(WidgetKind::Label, "Text");
    let button = page.button(page.column, "Button");
    let menu = page.app.create(WidgetKind::Menu).unwrap();
    page.node(menu, WidgetKind::MenuItem, "Open");
    page.app.set_context_menu(label, Some(menu)).unwrap();
    around.put(&page);
    around.show();
    page.settle();
    let native = page.running.appkit().view(label).unwrap();
    let on_label = native.convertPoint_toView(NSPoint::new(5.0, 5.0), None);
    let click = || {
        let number = around.window.windowNumber();
        let none = NSEventModifierFlags::empty();
        let event = click_event(number, NSEventType::RightMouseDown, on_label, none, 1);
        passes(&event)
    };
    let own = Around::new();
    let _modal = Modal::stand_in();
    MODAL.set(Some(own.window.clone().into_super()));

    let refused = page.app.perform(button, &Action::Click);
    assert_eq!(refused, Err(ActionError::Disabled));
    assert!(click(), "the event was taken");
    assert!(context_menu::take_opened().is_empty());
    // A window that works then, and the modal window itself, can be used.
    for (works, modal) in [(true, &own.window), (false, &around.window)] {
        WORKS_WHEN_MODAL.set(works);
        MODAL.set(Some(modal.clone().into_super()));
        page.app.perform(button, &Action::Click).unwrap();
        wait_for("the click", || page.clicked.take() == [button]);
        assert!(!click(), "the event went on");
        assert_eq!(context_menu::take_opened(), [["Open"]]);
    }
    // Also behind a Dialog over the page.
    let (dialog, in_dialog) = page.dialog("Over it");
    wait_for("the Dialog", || page.is_over(dialog, &around.window));
    wait_for("it is seen", || page.observe(in_dialog).is_some());
    MODAL.set(Some(own.window.clone().into_super()));
    let refused = page.app.perform(in_dialog, &Action::Click);
    assert_eq!(refused, Err(ActionError::Disabled));
}

/// A page with a Dialog over it, whose `closed` is counted like that of the Window.
fn page_with(kind: WidgetKind) -> (Page, Around, Rc<Cell<u32>>) {
    let page = page();
    let around = Around::new();
    around.put(&page);
    around.show();
    page.settle();
    let node = page.app.create(kind).unwrap();
    page.set(node, PropertyId::Title, "Over it");
    let closed = Rc::new(Cell::new(0));
    let count = Rc::clone(&closed);
    if kind == WidgetKind::Dialog {
        handled(page.app.set_handler(node, EventKind::Closed, move |_| {
            count.set(count.get() + 1);
        }));
    }
    page.app.open(node, page.window).unwrap();
    wait_for("it is there", || {
        let sheet = around.window.attachedSheet();
        sheet.is_some_and(|sheet| sheet.isVisible())
    });
    (page, around, closed)
}

fn the_application_ends_with_a_dialog_open() {
    let (page, around, closed) = page_with(WidgetKind::Dialog);
    page.running.quit();
    assert!(!page.running.is_running());
    assert_eq!((page.closed.get(), closed.get()), (1, 1));
    wait_for("the sheet goes", || around.window.attachedSheet().is_none());
}

fn the_application_ends_with_a_panel_open() {
    // As for all tests with panels.
    in_its_own_process("quit_with_a_panel", true);
}

fn quit_with_a_panel() {
    let (page, around, _) = page_with(WidgetKind::OpenDialog);
    page.running.quit();
    assert!(!page.running.is_running());
    assert_eq!(page.closed.get(), 1);
    wait_for("the panel goes", || around.window.attachedSheet().is_none());
}

/// A page whose context menu is opened with a right click, and `step` runs while it is there.
/// A menu of AppKit itself would come up in front of whoever runs the tests.
fn open_a_menu_of(
    running: &RefCell<Option<Running>>,
    step: impl FnMut(&NSMenu) -> bool + 'static,
) -> (Page, Around) {
    context_menu::stand_in();
    let page = page();
    let around = Around::new();
    let label = page.add(WidgetKind::Label, "Text");
    let menu = page.app.create(WidgetKind::Menu).unwrap();
    page.node(menu, WidgetKind::MenuItem, "Open");
    page.app.set_context_menu(label, Some(menu)).unwrap();
    around.put(&page);
    around.show();
    page.settle();
    running.replace(Some(page.running.clone()));
    let native = page.running.appkit().view(label).unwrap();
    let place = native.convertPoint_toView(NSPoint::new(5.0, 5.0), None);
    let number = around.window.windowNumber();
    let none = NSEventModifierFlags::empty();
    let event = click_event(number, NSEventType::RightMouseDown, place, none, 1);
    let _noted = context_menu::while_open(step);
    assert!(!passes(&event), "the event went on");
    assert_eq!(context_menu::take_opened(), [["Open"]]);
    (page, around)
}

fn the_application_ends_with_a_context_menu_open() {
    let running = Rc::<RefCell<Option<Running>>>::default();
    let quits = Rc::new(Cell::new(0));
    let (own, count) = (Rc::clone(&running), Rc::clone(&quits));
    // The step runs in the loop of the menu, and the application is made before the click.
    let (page, _around) = open_a_menu_of(&running, move |_| {
        count.set(count.get() + 1);
        if let Some(running) = own.borrow().as_ref() {
            running.quit();
        }
        // The menu is closed by the backend, not by the step.
        false
    });
    assert_eq!(quits.get(), 1);
    assert!(!page.running.is_running());
    assert_eq!(page.closed.get(), 1);
}

fn terminate_in_a_handler_ends_the_process() {
    in_its_own_process("terminate_in_a_handler", true);
}

fn terminate_with_a_dialog_open() {
    in_its_own_process("terminate_with_a_dialog", true);
}

fn terminate_with_a_panel_open() {
    in_its_own_process("terminate_with_a_panel", true);
}

fn terminate_with_a_context_menu_open() {
    in_its_own_process("terminate_with_a_menu", true);
}

/// Nothing runs after a handler that has called `terminate`, also not `closed`.
fn terminate_in_a_handler() {
    let page = page();
    let around = Around::new();
    around.put(&page);
    around.show();
    let abort = |_: &nativane_core::Event| std::process::abort();
    handled(page.app.set_handler(page.window, EventKind::Closed, abort));
    let button = page.add(WidgetKind::Button, "End");
    let end = |_: &nativane_core::Event| {
        println!("{}", crate::support::DONE);
        platform().terminate(None);
        std::process::abort();
    };
    handled(page.app.set_handler(button, EventKind::Click, end));
    page.settle();
    page.app.perform(button, &Action::Click).unwrap();
    wait_for("the end of the process", || false);
}

fn print_when_closed(page: &Page) {
    let print = |_: &nativane_core::Event| println!("{}", crate::support::DONE);
    handled(page.app.set_handler(page.window, EventKind::Closed, print));
}

/// AppKit refuses `terminate` while a sheet is open, as it does for "Quit".
fn terminate_with_a_dialog() {
    let (page, around, closed) = page_with(WidgetKind::Dialog);
    platform().terminate(None);
    turn_loop();
    assert!(page.running.is_running());
    assert!(around.window.attachedSheet().is_some());
    assert_eq!((page.closed.get(), closed.get()), (0, 0));
}

/// A panel for files does not keep the process.
fn terminate_with_a_panel() {
    let (page, _around, _) = page_with(WidgetKind::OpenDialog);
    print_when_closed(&page);
    platform().terminate(None);
    // The process is still there, so it was refused.
    std::process::abort();
}

fn terminate_with_a_menu() {
    let running = Rc::<RefCell<Option<Running>>>::default();
    let own = Rc::clone(&running);
    open_a_menu_of(&running, move |_| {
        let running = own.borrow();
        let running = running.as_ref().expect("the application");
        running.at_end(|| println!("{}", crate::support::DONE));
        platform().terminate(None);
        std::process::abort();
    });
}
