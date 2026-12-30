//! ScrollViews: where their content is, how far it may reach, what scrolls it, and
//! what becomes of a control that moves into or out of one.

use std::cell::Cell;

use nativane_core::{Action, Align, EventKind, NodeId, PropertyId, ScrollAxis, Value, WidgetKind};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, Imp, Sel};
use objc2::{ClassType, sel};
use objc2_app_kit::{
    NSAccessibility, NSEventModifierFlags, NSEventType,
    NSPreferredScrollerStyleDidChangeNotification, NSScrollView, NSScroller, NSScrollerStyle,
    NSSlider, NSView,
};
use objc2_foundation::{NSNotificationCenter, NSPoint};

use crate::input::outline;
use crate::native_host::{parent, two_fields};
use crate::slider::{DOWN, END, HOME, PAGE_DOWN, PAGE_UP, UP};
use crate::support::{
    BACK_TAB, BEGAN, CHANGED, ENDED, Key, MAY_BEGIN, TAB, Ui, handled, is_tracking, platform,
    swipe, tilted_wheel,
};
use crate::text_input::{change, compose, composed, insert, select, selection, shown, undo};

crate::tests![
    the_content_is_where_it_is_scrolled_to,
    the_bar_follows_the_axis_and_the_setting,
    the_content_can_be_far_larger_than_any_window,
    a_node_is_shown_as_soon_as_it_is_made,
    views_in_views_scroll_each_and_cut_off,
    the_wheel_goes_to_the_view_around_where_there_is_no_way,
    each_movement_of_the_fingers_finds_its_own_view,
    tab_shows_what_gets_the_focus,
    the_keys_scroll_where_no_control_takes_them,
    a_control_that_moves_into_a_view_or_out_of_it_keeps_its_state,
    a_composition_ends_as_the_field_gets_into_a_view,
    a_hosted_view_keeps_the_focus_as_its_host_moves,
    a_drag_of_a_slider_ends_when_it_gets_into_a_view,
    a_disabled_view_scrolls_and_a_covered_control_is_not_clicked,
    a_disabled_view_keeps_the_focus,
    a_picture_is_the_same_after_scrolling_there_and_back,
    a_screen_reader_finds_groups_in_a_view,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;

fn px(pixels: f64) -> Value {
    nativane_core::Length::px(pixels).unwrap().into()
}

fn column(ui: &Ui) -> NodeId {
    let align = [(PropertyId::Align, Align::Stretch.into())];
    ui.node(WidgetKind::Column, &align)
}

/// A Window of 300 x 200 that a ScrollView fills, with a Column of Buttons, each 50
/// high.
struct List {
    window: NodeId,
    view: NodeId,
    column: NodeId,
    buttons: Vec<NodeId>,
}

fn list(ui: &Ui, count: usize) -> List {
    let view = ui.node(WidgetKind::ScrollView, &[]);
    let column = column(ui);
    let buttons = (0..count).map(|index| {
        let button = ui.text(WidgetKind::Button, &format!("Button {index}"));
        ui.set(button, PropertyId::Height, px(50.0));
        handled(ui.app.append(column, button));
        button
    });
    let buttons = buttons.collect();
    handled(ui.app.append(view, column));
    let window = window_of(ui, view);
    List {
        window,
        view,
        column,
        buttons,
    }
}

/// A Window of 300 x 200 that a node fills.
fn window_of(ui: &Ui, node: NodeId) -> NodeId {
    let size = [
        (PropertyId::Width, px(300.0)),
        (PropertyId::Height, px(200.0)),
    ];
    let window = ui.node(WidgetKind::Window, &size);
    handled(ui.app.append(window, node));
    window
}

fn native(ui: &Ui, view: NodeId) -> Retained<NSScrollView> {
    ui.view(view).downcast().unwrap()
}

/// How far a ScrollView is scrolled, for AppKit.
fn place(ui: &Ui, view: NodeId) -> NSPoint {
    native(ui, view).contentView().bounds().origin
}

fn position(ui: &Ui, view: NodeId) -> f64 {
    place(ui, view).y
}

/// Scrolls as AppKit does for the user.
fn scroll(ui: &Ui, view: NodeId, x: f64, y: f64) {
    let view = native(ui, view);
    let clip = view.contentView();
    clip.scrollToPoint(NSPoint::new(x, y));
    view.reflectScrolledClipView(&clip);
}

fn top(ui: &Ui, node: NodeId) -> f64 {
    ui.observe(node).window_frame.y
}

/// Where AppKit has a view in the content area of its window, from the top.
fn native_top(ui: &Ui, node: NodeId, window: NodeId) -> f64 {
    let view = ui.view(node);
    let area = view.alignmentRectForFrame(view.frame());
    let content = ui.native(window).contentView().unwrap();
    let around = parent(&view).unwrap();
    around.convertPoint_toView(area.origin, Some(&content)).y
}

/// The node whose control a click at this place of the content area would reach.
fn under(ui: &Ui, window: NodeId, x: f64, y: f64, nodes: &[NodeId]) -> Option<NodeId> {
    let content = ui.native(window).contentView().unwrap();
    let around = parent(&content).unwrap();
    let place = content.convertPoint_toView(NSPoint::new(x, y), Some(&around));
    let hit = content.hitTest(place)?;
    let mut nodes = nodes.iter().copied();
    nodes.find(|node| hit.isDescendantOf(&ui.view(*node)))
}

fn the_content_is_where_it_is_scrolled_to() {
    let ui = Ui::new();
    let List {
        window,
        view,
        column,
        buttons,
    } = list(&ui, 20);
    ui.settle();
    let clip = native(&ui, view).contentView().bounds().size;
    let frame = ui.observe(column).frame;
    // What the bar takes, the layout knows.
    assert_eq!((frame.width, frame.height), (clip.width, 1000.0));
    let show = |node| {
        ui.app.perform(node, &Action::ScrollTo).unwrap();
        ui.settle();
    };
    show(buttons[7]);
    assert_eq!(position(&ui, view), 200.0);
    let seen = ui.observe(buttons[7]);
    assert_eq!((seen.frame.y, seen.window_frame.y), (350.0, 150.0));
    assert_eq!(native_top(&ui, buttons[7], window), 150.0);
    assert_eq!(top(&ui, buttons[19]), 750.0);
    assert!(ui.app.is_out_of_view(buttons[3]).unwrap());
    assert!(!ui.app.is_out_of_view(buttons[4]).unwrap());
    assert_eq!(under(&ui, window, 100.0, 25.0, &buttons), Some(buttons[4]));
    assert_eq!(under(&ui, window, 100.0, 175.0, &buttons), Some(buttons[7]));

    // The position stays while there is something, and else goes to the end.
    ui.length(buttons[19], PropertyId::Height, 500.0);
    ui.settle();
    assert_eq!(position(&ui, view), 200.0);
    for button in &buttons[6..] {
        handled(ui.app.destroy(*button));
    }
    ui.settle();
    assert_eq!(position(&ui, view), 100.0);
    assert_eq!(top(&ui, buttons[2]), 0.0);
    // Hidden and shown again, and in another place of the tree.
    ui.set(view, PropertyId::Visible, false);
    ui.settle();
    ui.set(view, PropertyId::Visible, true);
    ui.settle();
    assert_eq!(position(&ui, view), 100.0);
    handled(ui.app.detach(view));
    ui.settle();
    let around = self::column(&ui);
    ui.set(view, PropertyId::Grow, 1.0);
    handled(ui.app.append(around, view));
    handled(ui.app.append(window, around));
    ui.settle();
    assert_eq!(position(&ui, view), 100.0);
    assert_eq!(native_top(&ui, buttons[2], window), 0.0);
    // Other content begins at the top.
    handled(ui.app.destroy(column));
    let short = ui.text(WidgetKind::Label, "Short");
    handled(ui.app.append(view, short));
    ui.settle();
    assert_eq!(top(&ui, short), 0.0);
    assert_eq!(position(&ui, view), 0.0);
}

thread_local! {
    static STYLE: Cell<NSScrollerStyle> = const { Cell::new(NSScrollerStyle::Overlay) };
}

extern "C-unwind" fn chosen_style(_: &AnyClass, _: Sel) -> isize {
    STYLE.get().0
}

/// Has this process see another setting of the user for the bars, while it lives.
pub struct Bars {
    before: Imp,
}

impl Bars {
    fn method() -> &'static objc2::runtime::Method {
        let class = NSScroller::class().metaclass();
        let method = class.instance_method(sel!(preferredScrollerStyle));
        method.expect("a method of the class")
    }

    pub fn new() -> Bars {
        let own: extern "C-unwind" fn(&'static AnyClass, Sel) -> isize = chosen_style;
        // SAFETY: a function with the signature of the method, which keeps nothing.
        let before = unsafe {
            Bars::method().set_implementation(std::mem::transmute::<
                extern "C-unwind" fn(&'static AnyClass, Sel) -> isize,
                Imp,
            >(own))
        };
        // Whatever a test before has left.
        STYLE.set(NSScrollerStyle::Overlay);
        Bars { before }
    }

    pub fn choose(&self, style: NSScrollerStyle) {
        STYLE.set(style);
        // SAFETY: what AppKit posts when the user has changed it.
        unsafe {
            NSNotificationCenter::defaultCenter()
                .postNotificationName_object(NSPreferredScrollerStyleDidChangeNotification, None);
        }
    }
}

impl Drop for Bars {
    fn drop(&mut self) {
        // SAFETY: the function that was there before.
        unsafe { Bars::method().set_implementation(self.before) };
    }
}

fn the_bar_follows_the_axis_and_the_setting() {
    let bars = Bars::new();
    let ui = Ui::new();
    let List {
        view,
        column,
        buttons,
        ..
    } = list(&ui, 2);
    ui.settle();
    let scrolled = native(&ui, view);
    let clip = || {
        let size = scrolled.contentView().frame().size;
        (size.width, size.height)
    };
    let width = || ui.observe(column).frame.width;
    assert_eq!((clip(), width()), ((300.0, 200.0), 300.0));
    // One that takes room does so also if there is nothing to scroll.
    bars.choose(NSScrollerStyle::Legacy);
    ui.settle();
    let room = 300.0 - width();
    assert!((10.0..=20.0).contains(&room), "{room}");
    assert_eq!(clip(), (300.0 - room, 200.0));
    ui.length(buttons[0], PropertyId::Height, 500.0);
    ui.settle();
    assert_eq!(clip(), (300.0 - room, 200.0));
    ui.app.perform(buttons[1], &Action::ScrollTo).unwrap();
    assert_eq!(top(&ui, buttons[1]), 150.0);

    ui.set(view, PropertyId::Axis, ScrollAxis::Horizontal);
    ui.length(column, PropertyId::Width, 900.0);
    ui.length(buttons[0], PropertyId::Height, 50.0);
    ui.settle();
    assert!(scrolled.hasHorizontalScroller() && !scrolled.hasVerticalScroller());
    assert_eq!(clip(), (300.0, 200.0 - room));
    let frame = ui.observe(column).window_frame;
    assert_eq!((frame.x, frame.y), (0.0, 0.0));
    assert_eq!((frame.width, frame.height), (900.0, 200.0 - room));
    scroll(&ui, view, 600.0, 0.0);
    assert_eq!(ui.observe(column).window_frame.x, -600.0);
    bars.choose(NSScrollerStyle::Overlay);
    ui.settle();
    assert_eq!(ui.observe(column).frame.height, 200.0);
    assert_eq!(ui.observe(column).window_frame.x, -600.0);
}

fn the_content_can_be_far_larger_than_any_window() {
    let ui = Ui::new();
    let first = ui.text(WidgetKind::Button, "First");
    let gap = ui.node(WidgetKind::Row, &[(PropertyId::Height, px(16_000_000.0))]);
    let last = ui.text(WidgetKind::Button, "Last");
    let column = ui.node(WidgetKind::Column, &[]);
    for node in [first, gap, last] {
        handled(ui.app.append(column, node));
    }
    let view = ui.node(WidgetKind::ScrollView, &[]);
    handled(ui.app.append(view, column));
    let window = window_of(&ui, view);
    let clicks = ui.clicks(&[last]);
    ui.settle();
    let height = ui.observe(first).frame.height;
    assert_eq!(top(&ui, last), 16_000_000.0 + height);
    handled(ui.app.scroll_into_view(last));
    ui.settle();
    assert_eq!(top(&ui, last), 200.0 - height);
    assert_eq!(native_top(&ui, last, window), 200.0 - height);
    let background = ui.picture(window)[10][10];
    let picture = ui.picture(last);
    let is_ink = |pixel: &&[u8; 3]| crate::support::is_ink(**pixel, background);
    assert!(picture.iter().flatten().filter(is_ink).count() > 20);
    for node in [view, column] {
        assert!(!ui.app.capture(node).unwrap().png.is_empty());
    }
    assert!(ui.app.capture(first).is_err());
    ui.wait_for_mouse(window);
    let middle = ui.middle(last);
    ui.mouse(window, NSEventType::LeftMouseDown, middle);
    ui.mouse(window, NSEventType::LeftMouseUp, middle);
    ui.wait_for("the click", || clicks.are(&[0]));
}

fn a_node_is_shown_as_soon_as_it_is_made() {
    let ui = Ui::new();
    let list = list(&ui, 20);
    // Before the window is on the screen.
    handled(ui.app.scroll_into_view(list.buttons[10]));
    ui.settle();
    assert_eq!(position(&ui, list.view), 350.0);
    let last = ui.node(WidgetKind::TextInput, &[(PropertyId::Height, px(50.0))]);
    handled(ui.app.append(list.column, last));
    handled(ui.app.focus(last));
    ui.settle();
    assert_eq!(position(&ui, list.view), 850.0);
    // Together with a change of the size of all that is above.
    ui.length(list.buttons[0], PropertyId::Height, 400.0);
    handled(ui.app.scroll_into_view(list.buttons[19]));
    handled(ui.app.scroll_into_view(list.buttons[1]));
    ui.settle();
    assert_eq!(top(&ui, list.buttons[1]), 0.0);
    assert_eq!(position(&ui, list.view), 400.0);
}

fn views_in_views_scroll_each_and_cut_off() {
    let ui = Ui::new();
    let outer = list(&ui, 10);
    let column = ui.node(WidgetKind::Column, &[]);
    let inner = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(100.0))]);
    let buttons = [(); 6].map(|()| {
        let button = ui.node(WidgetKind::Button, &[(PropertyId::Height, px(40.0))]);
        handled(ui.app.append(column, button));
        button
    });
    handled(ui.app.append(inner, column));
    handled(ui.app.append(outer.column, inner));
    ui.settle();
    handled(ui.app.scroll_into_view(buttons[5]));
    ui.settle();
    assert_eq!(position(&ui, inner), 140.0);
    assert_eq!(position(&ui, outer.view), 400.0);
    let last = ui.observe(buttons[5]);
    assert_eq!((last.window_frame.y, last.frame.y), (160.0, 200.0));
    assert_eq!(native_top(&ui, buttons[5], outer.window), 160.0);
    // What is partly in view is cut off, also in its picture.
    let half = ui.picture(buttons[3]);
    let scale = ui.native(outer.window).backingScaleFactor() as usize;
    assert_eq!((top(&ui, buttons[3]), half.len()), (80.0, 20 * scale));
    let hit = |y: f64| under(&ui, outer.window, 8.0, y, &buttons);
    assert_eq!(hit(110.0), Some(buttons[3]));
    assert_eq!(hit(90.0), None);
}

/// A view of macOS does not scroll while the screen is locked, so this looks at where
/// the events go.
fn the_wheel_goes_to_the_view_around_where_there_is_no_way() {
    let ui = Ui::new();
    let List { window, view, .. } = list(&ui, 20);
    ui.settle();
    let scrolled = native(&ui, view);
    let reached = |down: i32, right: i32| {
        let around = crate::slider::Around::new();
        let next = unsafe { scrolled.nextResponder() };
        // SAFETY: both live until it is put back.
        unsafe { scrolled.setNextResponder(Some(&around)) };
        for unit in [0, 1] {
            scrolled.scrollWheel(&tilted_wheel(unit, down, right));
        }
        // SAFETY: as above.
        unsafe { scrolled.setNextResponder(next.as_deref()) };
        around.count() == 2
    };
    // Along the other axis, whatever is around.
    assert!(reached(0, -3));
    assert!(!reached(-3, 0));
    // At the end it springs back, unless there is a view around.
    assert!(!reached(3, 0));
    let outer = ui.node(WidgetKind::ScrollView, &[]);
    let column = column(&ui);
    ui.length(view, PropertyId::Height, 150.0);
    handled(ui.app.append(column, view));
    let gap = ui.node(WidgetKind::Row, &[(PropertyId::Height, px(500.0))]);
    handled(ui.app.append(column, gap));
    handled(ui.app.append(outer, column));
    handled(ui.app.append(window, outer));
    ui.settle();
    scroll(&ui, view, 0.0, 0.0);
    assert!(reached(3, 0));
    assert!(!reached(-3, 0));
    scroll(&ui, view, 0.0, 850.0);
    assert!(reached(-3, 0));
    assert!(!reached(3, 0));
}

fn each_movement_of_the_fingers_finds_its_own_view() {
    let ui = Ui::new();
    let List { view, .. } = list(&ui, 20);
    ui.settle();
    let scrolled = native(&ui, view);
    let around = crate::slider::Around::new();
    let next = unsafe { scrolled.nextResponder() };
    // SAFETY: both live until it is put back.
    unsafe { scrolled.setNextResponder(Some(&around)) };
    // Which of the events of a movement go to what is around.
    let passed = |events: &[(i64, i32, i32)]| {
        let passed = events.iter().map(|&(phase, down, right)| {
            let before = around.count();
            scrolled.scrollWheel(&swipe(phase, down, right));
            around.count() > before
        });
        passed.collect::<Vec<_>>()
    };
    let across = [(BEGAN, 0, -30), (CHANGED, 0, -30), (ENDED, 0, 0)];
    assert_eq!(passed(&across), [true; 3]);
    // One whose beginning does not say yet where it goes: the one before says
    // nothing about it.
    let along = [(BEGAN, 0, 0), (CHANGED, -30, 0), (ENDED, 0, 0)];
    assert_eq!(passed(&along), [false; 3]);
    let across = [
        (MAY_BEGIN, 0, 0),
        (BEGAN, 0, 0),
        (CHANGED, 0, -30),
        (CHANGED, -30, 0),
    ];
    assert_eq!(passed(&across), [false, false, true, true]);
    // SAFETY: as above.
    unsafe { scrolled.setNextResponder(next.as_deref()) };
}

fn tab_shows_what_gets_the_focus() {
    let ui = Ui::new();
    let view = ui.node(WidgetKind::ScrollView, &[]);
    let column = column(&ui);
    // Tab goes to these on every Mac.
    let inputs = [(); 10].map(|()| {
        let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Height, px(50.0))]);
        handled(ui.app.append(column, input));
        input
    });
    let (around, fields) = two_fields();
    fields[1].setFrameOrigin(NSPoint::new(0.0, 800.0));
    let host = ui.node(WidgetKind::NativeHost, &[(PropertyId::Height, px(900.0))]);
    handled(ui.app.append(column, host));
    handled(ui.app.append(view, column));
    nativane_appkit::attach(&ui.app, host, &around).unwrap();
    let window = window_of(&ui, view);
    ui.settle();
    handled(ui.app.focus(inputs[3]));
    ui.settle();
    assert_eq!(position(&ui, view), 0.0);
    ui.press(window, NONE, TAB);
    assert!(ui.is_focused(inputs[4]));
    assert_eq!(position(&ui, view), 50.0);
    ui.press(window, SHIFT, BACK_TAB);
    assert!(ui.is_focused(inputs[3]));
    assert_eq!(position(&ui, view), 50.0);
    ui.app.perform(inputs[9], &Action::Focus).unwrap();
    assert_eq!(position(&ui, view), 300.0);
    // To the field that has it in a host, not to the host. The view of the application
    // counts from the bottom.
    let bottom = |field: &NSView| {
        let place = field.convertRect_toView(field.bounds(), Some(&ui.view(host)));
        500.0 + place.origin.y + place.size.height
    };
    let top = |field: &NSView| {
        let place = field.convertRect_toView(field.bounds(), Some(&ui.view(host)));
        500.0 + place.origin.y
    };
    for field in &fields {
        ui.press(window, NONE, TAB);
        assert!(field.currentEditor().is_some());
        let at = position(&ui, view);
        assert!(
            at <= top(field) + 4.0 && bottom(field) <= at + 204.0,
            "{at}"
        );
    }

    // The focus that a moved node keeps does not scroll.
    ui.app.perform(inputs[9], &Action::Focus).unwrap();
    scroll(&ui, view, 0.0, 0.0);
    handled(ui.app.insert(column, inputs[9], 8));
    ui.settle();
    assert!(ui.is_focused(inputs[9]));
    assert_eq!(position(&ui, view), 0.0);
}

fn the_keys_scroll_where_no_control_takes_them() {
    let ui = Ui::new();
    let List {
        window,
        view,
        column,
        buttons,
    } = list(&ui, 20);
    ui.settle();
    handled(ui.app.focus(buttons[0]));
    ui.settle();
    let press = |key: Key| {
        ui.press(window, NONE, key);
        ui.pass();
        position(&ui, view)
    };
    let scrolled = |what: &str, key: Key, is_so: &dyn Fn(f64) -> bool| {
        press(key);
        ui.wait_for(what, || is_so(position(&ui, view)));
    };
    scrolled("a page", PAGE_DOWN, &|at| at > 100.0 && at <= 200.0);
    scrolled("back", PAGE_UP, &|at| at == 0.0);
    scrolled("the end", END, &|at| at == 800.0);
    scrolled("the start", HOME, &|at| at == 0.0);
    assert!(ui.is_focused(buttons[0]));
    scrolled("a line", DOWN, &|at| at > 0.0 && at < 50.0);
    // Of a TextInput those for a page.
    let field = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "Text".into())]);
    handled(ui.app.insert(column, field, 0));
    handled(ui.app.focus(field));
    ui.settle();
    scrolled("a page", PAGE_DOWN, &|at| at > 100.0 && at <= 200.0);
    scrolled("back", PAGE_UP, &|at| at == 0.0);
    assert!(ui.is_focused(field));
    assert_eq!(shown(&ui, field), "Text");

    // With nothing in it that takes the focus, Tab goes to the view itself, with the
    // setting for it.
    let input = ui.node(WidgetKind::TextInput, &[]);
    let around = self::column(&ui);
    ui.set(view, PropertyId::Grow, 1.0);
    handled(ui.app.append(around, input));
    handled(ui.app.append(around, view));
    handled(ui.app.append(window, around));
    ui.set(column, PropertyId::Enabled, false);
    handled(ui.app.focus(input));
    ui.settle();
    ui.press(window, NONE, TAB);
    if platform().isFullKeyboardAccessEnabled() {
        assert!(!ui.is_focused(input) && ui.is_focused(view));
        scrolled("a line", DOWN, &|at| at > 0.0 && at < 50.0);
        scrolled("the top", UP, &|at| at == 0.0);
        ui.press(window, NONE, TAB);
    }
    assert!(ui.is_focused(input));
}

fn a_control_that_moves_into_a_view_or_out_of_it_keeps_its_state() {
    let ui = Ui::new();
    let input = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::Value, "Hello".into())],
    );
    let row = ui.node(WidgetKind::Row, &[]);
    handled(ui.app.append(row, input));
    let views = [(); 2].map(|()| {
        let view = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(60.0))]);
        let column = ui.node(WidgetKind::Column, &[]);
        let gap = ui.node(WidgetKind::Row, &[(PropertyId::Height, px(300.0))]);
        handled(ui.app.append(column, gap));
        handled(ui.app.append(view, column));
        (view, column)
    });
    let (window, column) = ui.window(&[row, views[0].0, views[1].0]);
    ui.listen(input, EventKind::Change);
    handled(ui.app.focus(input));
    ui.settle();
    select(&ui, input, 5..5);
    insert(&ui, input, " you");
    assert_eq!(ui.events(1), [change(input, "Hello you")]);
    // Into one, into another, and out again; its Row with it.
    let places = [
        (row, views[0].1),
        (input, views[1].1),
        (input, column),
        (views[1].0, views[0].1),
        (input, views[1].1),
        (views[1].0, column),
    ];
    let control = ui.view(input);
    select(&ui, input, 2..7);
    for (index, (node, into)) in places.into_iter().enumerate() {
        handled(ui.app.append(into, node));
        ui.settle();
        assert!(std::ptr::eq(&*ui.view(input), &*control), "{index}");
        assert!(ui.is_focused(input), "{index}");
        assert_eq!(selection(&ui, input), 2..7, "{index}");
        assert_eq!(shown(&ui, input), "Hello you", "{index}");
        // Nobody has asked to see it.
        assert_eq!(position(&ui, views[0].0), 0.0, "{index}");
        assert_eq!(position(&ui, views[1].0), 0.0, "{index}");
    }
    assert_eq!(ui.take_events(), []);
    // The user goes on.
    insert(&ui, input, "y");
    assert_eq!(ui.events(1), [change(input, "Heyou")]);
    undo(&ui, input);
    assert_eq!(ui.events(1), [change(input, "Hello you")]);
    // A text that comes with the move finds the caret.
    select(&ui, input, 2..2);
    handled(ui.app.append(views[0].1, input));
    ui.set(input, PropertyId::Value, "Hexllo");
    ui.settle();
    assert_eq!(shown(&ui, input), "Hexllo");
    assert_eq!(selection(&ui, input), 2..2);

    // One that has not the focus does not take it.
    let button = ui.text(WidgetKind::Button, "Button");
    handled(ui.app.append(views[0].1, button));
    ui.settle();
    assert!(ui.is_focused(input));
    handled(ui.app.focus(button));
    ui.settle();
    handled(ui.app.append(column, button));
    ui.settle();
    assert!(ui.is_focused(button));
    let _ = window;
    assert_eq!(ui.take_events(), []);
}

fn a_composition_ends_as_the_field_gets_into_a_view() {
    let ui = Ui::new();
    let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "x".into())]);
    let view = ui.node(WidgetKind::ScrollView, &[]);
    let content = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(view, content));
    ui.window(&[input, view]);
    ui.listen(input, EventKind::Change);
    handled(ui.app.focus(input));
    ui.settle();
    select(&ui, input, 1..1);
    compose(&ui, input, "ni");
    ui.settle();
    assert_eq!(ui.take_events(), []);
    handled(ui.app.append(content, input));
    assert_eq!(ui.events(1), [change(input, "xni")]);
    assert!(ui.is_focused(input));
    assert_eq!(composed(&ui, input), None);
    assert_eq!(shown(&ui, input), "xni");
    assert_eq!(selection(&ui, input), 3..3);
}

fn a_hosted_view_keeps_the_focus_as_its_host_moves() {
    let ui = Ui::new();
    let (around, fields) = two_fields();
    let host = ui.node(WidgetKind::NativeHost, &[]);
    nativane_appkit::attach(&ui.app, host, &around).unwrap();
    let list = list(&ui, 3);
    handled(ui.app.insert(list.column, host, 0));
    ui.settle();
    ui.native(list.window).makeFirstResponder(Some(&fields[1]));
    assert!(ui.is_focused(host));
    let column = column(&ui);
    handled(ui.app.append(column, host));
    handled(ui.app.append(column, list.view));
    handled(ui.app.append(list.window, column));
    ui.settle();
    let around = parent(&around).unwrap();
    assert!(std::ptr::eq(&*around, &*ui.view(host)));
    assert!(ui.is_focused(host));
    assert!(fields[1].currentEditor().is_some());
}

fn a_drag_of_a_slider_ends_when_it_gets_into_a_view() {
    let ui = Ui::new();
    let slider = ui.node(WidgetKind::Slider, &[(PropertyId::Width, px(200.0))]);
    let view = ui.node(WidgetKind::ScrollView, &[(PropertyId::Height, px(60.0))]);
    let content = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(view, content));
    let (window, column) = ui.window(&[slider, view]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    ui.wait_for_mouse(window);
    let value = || {
        let slider: Retained<NSSlider> = ui.view(slider).downcast().unwrap();
        slider.doubleValue()
    };
    let drag = || {
        let middle = ui.middle(slider);
        let at = move |x: f64| NSPoint::new(middle.x + x, middle.y);
        ui.mouse(window, NSEventType::LeftMouseDown, at(-92.0));
        ui.drag(window, at(0.0));
        at
    };
    let is_there = || !ui.app.is_turn_requested() && (45.0..=55.0).contains(&value());
    let at = drag();
    let (mut step, mut calls, mut shown) = (0, 0, 0.0);
    ui.wait_for("the end of the drag", || {
        if step == 0 && is_there() {
            step = 1;
            handled(ui.app.append(content, slider));
        } else if step == 1
            && !ui.app.is_turn_requested()
            && parent(&ui.view(slider)).is_some_and(|around| around.enclosingScrollView().is_some())
        {
            step = 2;
            shown = value();
            ui.take_events();
            ui.drag(window, at(60.0));
        } else if step == 2 {
            // The mouse is moved again and again.
            calls += 1;
            if calls == 30 {
                step = 3;
                ui.mouse(window, NSEventType::LeftMouseUp, at(60.0));
            }
        }
        step == 3 && !is_tracking()
    });
    ui.settle();
    assert_eq!(value(), shown);
    assert_eq!(ui.take_events(), []);
    // The next one is one like any other.
    ui.set(slider, PropertyId::Number, 0.0);
    handled(ui.app.insert(column, slider, 0));
    ui.settle();
    let at = drag();
    let mut is_done = false;
    ui.wait_for("the end of the next drag", || {
        if !is_done && is_there() {
            is_done = true;
            ui.mouse(window, NSEventType::LeftMouseUp, at(0.0));
        }
        is_done && !is_tracking()
    });
    ui.settle();
    assert!(!ui.take_events().is_empty());
}

fn a_disabled_view_scrolls_and_a_covered_control_is_not_clicked() {
    let ui = Ui::new();
    let List {
        window,
        view,
        column,
        buttons,
    } = list(&ui, 20);
    ui.set(view, PropertyId::Enabled, false);
    ui.settle();
    ui.app.perform(buttons[7], &Action::ScrollTo).unwrap();
    assert_eq!(position(&ui, view), 200.0);
    ui.set(view, PropertyId::Enabled, true);
    let around = self::column(&ui);
    let below = ui.text(WidgetKind::Button, "Below");
    ui.length(view, PropertyId::Height, 100.0);
    ui.length(column, PropertyId::Width, 600.0);
    handled(ui.app.append(around, view));
    handled(ui.app.append(around, below));
    handled(ui.app.append(window, around));
    ui.settle();
    let mut all = buttons.clone();
    all.push(below);
    let place = ui.observe(below).window_frame;
    assert_eq!(place.y, 100.0);
    let hit = |y: f64| under(&ui, window, 40.0, y, &all);
    assert_eq!(hit(place.y + place.height / 2.0), Some(below));
    assert_eq!(hit(90.0), Some(buttons[5]));
}

fn a_disabled_view_keeps_the_focus() {
    let ui = Ui::new();
    let List { window, view, .. } = list(&ui, 20);
    ui.set(view, PropertyId::Enabled, false);
    ui.settle();
    // What Tab gives it, with the setting "Keyboard navigation", which not every
    // Mac has.
    let content = native(&ui, view).documentView().unwrap();
    let native = ui.native(window);
    assert!(native.makeFirstResponder(Some(&content)));
    let has_focus = || {
        let focus = native.firstResponder();
        focus.is_some_and(|focus| std::ptr::addr_eq(&*focus, &*content))
    };
    assert!(has_focus());
    // Any change of the interface.
    ui.set(window, PropertyId::Title, "Another");
    ui.settle();
    assert!(has_focus());
    ui.press(window, NONE, DOWN);
    ui.wait_for("a line", || position(&ui, view) > 0.0);
}

/// What leaves the view and comes back is drawn as it was, and nothing of it is left
/// behind.
fn a_picture_is_the_same_after_scrolling_there_and_back() {
    let ui = Ui::new();
    let List { view, buttons, .. } = list(&ui, 20);
    ui.settle();
    let before = ui.picture(view);
    ui.app.perform(buttons[9], &Action::ScrollTo).unwrap();
    ui.settle();
    assert!(ui.picture(view) != before);
    ui.app.perform(buttons[0], &Action::ScrollTo).unwrap();
    ui.settle();
    // Where AppKit shows a bar for a scroll of the application, it goes in a moment.
    ui.wait_for("it looks the same", || ui.picture(view) == before);
}

fn a_screen_reader_finds_groups_in_a_view() {
    let ui = Ui::new();
    let [one, two] = ["one", "two"].map(|text| ui.text(WidgetKind::Button, text));
    let view = ui.node(WidgetKind::ScrollView, &[]);
    let content = ui.node(WidgetKind::Column, &[]);
    let inner = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(inner, one));
    handled(ui.app.append(content, inner));
    handled(ui.app.append(content, two));
    handled(ui.app.append(view, content));
    let outer = ui.node(WidgetKind::Column, &[]);
    handled(ui.app.append(outer, view));
    let window = window_of(&ui, outer);
    ui.set(view, PropertyId::AccessibleLabel, "Lines");
    ui.settle();
    let content = ui.native(window).contentView().unwrap();
    let seen = || {
        // Without the bars, which are there for a while only.
        let seen = outline(&content);
        seen.replace(" ()", "").replace("()", "")
    };
    let plain = seen();
    assert!(plain.contains("Lines(one two"), "{plain}");
    ui.set(outer, PropertyId::AccessibleLabel, "Outer");
    ui.set(inner, PropertyId::AccessibleLabel, "Inner");
    ui.settle();
    let grouped = seen();
    assert!(grouped.contains("Outer(Lines(Inner(one) two"), "{grouped}");
    let label = native(&ui, view).accessibilityLabel();
    assert_eq!(
        label.map(|label| label.to_string()).as_deref(),
        Some("Lines")
    );
}
