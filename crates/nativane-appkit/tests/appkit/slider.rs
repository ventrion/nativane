//! The slider of a Slider and the bar of a ProgressBar.

use std::cell::{Cell, RefCell};

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSEvent, NSEventModifierFlags, NSEventType, NSProgressIndicator, NSSlider,
    NSView,
};
use nativane_core::{Action, ActionError, EventKind, NodeId, PropertyId, Value, WidgetKind};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSSize, NSString};

use crate::support::{Key, Seen, Ui, handled, is_tracking, main_thread, release_the_button, wheel};

crate::tests![
    the_keys_move_a_slider_by_steps_by_tenths_and_to_its_limits,
    a_slider_goes_by_its_step_and_to_a_maximum_between_two_steps,
    dragging_the_knob_reports_each_value_it_passes,
    a_value_outside_the_limits_is_shown_as_the_nearest_and_not_reported,
    set_value_takes_a_number_to_the_next_step_and_refuses_one_outside,
    a_slider_keeps_what_the_user_chose_when_something_beside_it_changes,
    a_drag_ends_where_the_slider_is_disabled_hidden_or_destroyed,
    a_value_can_be_corrected_during_a_drag,
    a_slider_is_moved_after_a_click_somewhere_else,
    the_wheel_does_not_move_a_slider_but_goes_to_what_it_is_in,
    a_screen_reader_has_the_name_and_value_of_a_slider_and_moves_it,
    a_progress_bar_shows_its_part_or_that_it_goes_on,
    a_progress_bar_moves_only_while_it_can_be_seen,
    both_are_160_wide_and_keep_the_frame_they_are_given,
];

// The characters and codes of the keys that AppKit has.
pub const LEFT: Key = Key("\u{f702}", 123);
pub const RIGHT: Key = Key("\u{f703}", 124);
pub const DOWN: Key = Key("\u{f701}", 125);
pub const UP: Key = Key("\u{f700}", 126);
pub const HOME: Key = Key("\u{f729}", 115);
pub const END: Key = Key("\u{f72b}", 119);
pub const PAGE_UP: Key = Key("\u{f72c}", 116);
pub const PAGE_DOWN: Key = Key("\u{f72d}", 121);

fn changes(node: NodeId, values: &[f64]) -> Vec<Seen> {
    let change = |value: &f64| (node, EventKind::Change, Some(Value::F64(*value)));
    values.iter().map(change).collect()
}

fn values(events: &[Seen]) -> Vec<f64> {
    let value = |(_, _, value): &Seen| match value {
        Some(Value::F64(value)) => *value,
        other => panic!("no number: {other:?}"),
    };
    events.iter().map(value).collect()
}

fn view(ui: &Ui, node: NodeId) -> Retained<NSSlider> {
    ui.view(node).downcast::<NSSlider>().unwrap()
}

/// A shown Slider of this width, with something above and below it.
fn slider(ui: &Ui, width: f64) -> (NodeId, NodeId) {
    let slider = ui.node(WidgetKind::Slider, &[]);
    ui.length(slider, PropertyId::Width, width);
    let [above, below] = ["Volume", "Saved"].map(|text| ui.text(WidgetKind::Label, text));
    let (window, _) = ui.window(&[above, slider, below]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    (slider, window)
}

fn press(ui: &Ui, window: NodeId, key: Key) {
    ui.press(window, NSEventModifierFlags::empty(), key);
}

fn the_keys_move_a_slider_by_steps_by_tenths_and_to_its_limits() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Number, 30.0);
    handled(ui.app.focus(node));
    ui.settle();
    assert!(ui.is_focused(node));
    let keys = [
        RIGHT, UP, LEFT, DOWN, PAGE_UP, PAGE_DOWN, END, RIGHT, HOME, PAGE_DOWN,
    ];
    for key in keys {
        press(&ui, window, key);
    }
    let expected = [31.0, 32.0, 31.0, 30.0, 40.0, 30.0, 100.0, 0.0];
    assert_eq!(ui.events(expected.len()), changes(node, &expected));
    assert_eq!(view(&ui, node).doubleValue(), 0.0);
}

fn a_slider_goes_by_its_step_and_to_a_maximum_between_two_steps() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Step, 0.3);
    ui.set(node, PropertyId::Maximum, 1.0);
    handled(ui.app.focus(node));
    ui.settle();
    for key in [RIGHT, RIGHT, RIGHT, RIGHT, LEFT] {
        press(&ui, window, key);
    }
    let expected = [0.3, 0.6, 0.9, 1.0, 0.9];
    assert_eq!(ui.events(expected.len()), changes(node, &expected));
}

fn dragging_the_knob_reports_each_value_it_passes() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.wait_for_mouse(window);
    let middle = ui.middle(node);
    let at = |from_middle: f64| NSPoint::new(middle.x + from_middle, middle.y);
    let value = || view(&ui, node).doubleValue();
    // On the knob at the left end.
    ui.mouse(window, NSEventType::LeftMouseDown, at(-92.0));
    // Beyond the end, and back.
    let way = [
        (-50.0, 15.0, 30.0),
        (0.0, 45.0, 55.0),
        (120.0, 100.0, 100.0),
        (0.0, 45.0, 55.0),
    ];
    ui.drag(window, at(way[0].0));
    let mut step = 0;
    // Up to macOS 26 AppKit has a loop of its own for the whole drag.
    ui.wait_for("the end of the drag", || {
        if let Some((_, at_least, at_most)) = way.get(step)
            && (at_least..=at_most).contains(&&value())
        {
            step += 1;
            match way.get(step) {
                Some((from_middle, ..)) => ui.drag(window, at(*from_middle)),
                None => ui.mouse(window, NSEventType::LeftMouseUp, at(0.0)),
            }
        }
        step == way.len() && !is_tracking()
    });
    ui.settle();
    let seen = values(&ui.take_events());
    let top = seen.iter().position(|value| *value == 100.0);
    let top = top.unwrap_or_else(|| panic!("never at the end: {seen:?}"));
    assert!(top >= 2, "{seen:?}");
    assert!(seen[..=top].is_sorted(), "{seen:?}");
    assert!(seen[top..].iter().rev().is_sorted(), "{seen:?}");
    // Each a step, and none twice in a row.
    assert!(seen.iter().all(|value| value.fract() == 0.0), "{seen:?}");
    assert!(seen.windows(2).all(|pair| pair[0] != pair[1]), "{seen:?}");
    assert_eq!(Some(&value()), seen.last());
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(value()));
}

fn a_value_outside_the_limits_is_shown_as_the_nearest_and_not_reported() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    handled(ui.app.focus(node));
    ui.set(node, PropertyId::Number, 250.0);
    ui.settle();
    assert_eq!(view(&ui, node).doubleValue(), 100.0);
    ui.set(node, PropertyId::Maximum, 300.0);
    ui.settle();
    assert_eq!(view(&ui, node).doubleValue(), 250.0);
    ui.set(node, PropertyId::Minimum, 400.0);
    ui.settle();
    assert_eq!(view(&ui, node).doubleValue(), 400.0);
    press(&ui, window, RIGHT);
    press(&ui, window, LEFT);
    ui.pass();
    assert_eq!(ui.take_events(), []);
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(250.0));
}

fn set_value_takes_a_number_to_the_next_step_and_refuses_one_outside() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    let choose = |value: f64| ui.app.perform(node, &Action::SetValue(Value::F64(value)));
    choose(41.6).unwrap();
    assert_eq!(ui.events(1), changes(node, &[42.0]));
    assert_eq!(view(&ui, node).doubleValue(), 42.0);
    choose(42.0).unwrap();
    assert!(matches!(choose(101.0), Err(ActionError::Failed(_))));
    ui.set(node, PropertyId::Enabled, false);
    ui.settle();
    assert!(choose(1.0).is_err());
    ui.pass();
    assert_eq!(ui.take_events(), []);
}

fn a_slider_keeps_what_the_user_chose_when_something_beside_it_changes() {
    let ui = Ui::new();
    let slider = ui.node(WidgetKind::Slider, &[(PropertyId::Number, 30.0.into())]);
    ui.set(slider, PropertyId::Grow, 1.0);
    let beside = ui.text(WidgetKind::Label, "On");
    let row = ui.app.create(WidgetKind::Row).unwrap();
    for node in [slider, beside] {
        ui.app.append(row, node).unwrap();
    }
    ui.length(row, PropertyId::Width, 300.0);
    ui.window(&[row]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    let choose = |value: f64| ui.app.perform(slider, &Action::SetValue(Value::F64(value)));
    choose(75.0).unwrap();
    assert_eq!(ui.events(1), changes(slider, &[75.0]));
    let width = view(&ui, slider).frame().size.width;
    ui.set(beside, PropertyId::Text, "Many more words");
    ui.settle();
    assert!(view(&ui, slider).frame().size.width < width);
    assert_eq!(view(&ui, slider).doubleValue(), 75.0);
    for (property, value) in [
        (PropertyId::Maximum, 200.0),
        (PropertyId::Minimum, -50.0),
        (PropertyId::Step, 5.0),
    ] {
        ui.set(slider, property, value);
        ui.settle();
        assert_eq!(view(&ui, slider).doubleValue(), 75.0, "{property:?}");
    }
    // What the application says still counts, also if it said that before.
    ui.set(slider, PropertyId::Number, 30.0);
    ui.settle();
    assert_eq!(view(&ui, slider).doubleValue(), 30.0);
    assert_eq!(ui.take_events(), []);
}

fn a_drag_ends_where_the_slider_is_disabled_hidden_or_destroyed() {
    for how in ["disabled", "hidden", "destroyed"] {
        let ui = Ui::new();
        let (node, window) = slider(&ui, 200.0);
        ui.wait_for_mouse(window);
        let middle = ui.middle(node);
        let at = |from_middle: f64| NSPoint::new(middle.x + from_middle, middle.y);
        let control = view(&ui, node);
        let value = || control.doubleValue();
        ui.mouse(window, NSEventType::LeftMouseDown, at(-92.0));
        ui.drag(window, at(0.0));
        let (mut step, mut calls, mut last) = (0, 0, 0.0);
        ui.wait_for("the end of the drag", || {
            let is_done = !ui.app.is_turn_requested();
            if step == 0 && is_done && (45.0..=55.0).contains(&value()) {
                step = 1;
                match how {
                    "disabled" => ui.set(node, PropertyId::Enabled, false),
                    "hidden" => ui.set(node, PropertyId::Visible, false),
                    _ => handled(ui.app.destroy(node)),
                }
            } else if step == 1
                && is_done
                && (!control.isEnabled() || control.isHidden() || ui.appkit.view(node).is_none())
            {
                step = 2;
                last = value();
                ui.drag(window, at(70.0));
            } else if step == 2 {
                // The mouse is moved again and again, for as many times as the
                // first move took and more.
                calls += 1;
                if calls == 30 {
                    step = 3;
                    ui.mouse(window, NSEventType::LeftMouseUp, at(70.0));
                }
            }
            step == 3 && !is_tracking()
        });
        ui.settle();
        let seen = values(&ui.take_events());
        assert_eq!(seen.last(), Some(&last), "{how}: {seen:?}");
        if how == "destroyed" {
            continue;
        }
        assert_eq!(value(), last, "{how}");
        assert_eq!(ui.value(node, PropertyId::Number), Value::F64(last));
        // It works again afterwards.
        ui.set(node, PropertyId::Enabled, true);
        ui.set(node, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(value(), last, "{how}");
        // Also while the event of AppKit is the end of a drag.
        release_the_button();
        let choose = Action::SetValue(Value::F64(10.0));
        ui.app.perform(node, &choose).unwrap();
        assert_eq!(ui.events(1), changes(node, &[10.0]));
    }
}

/// A screen reader and the inspection move a slider while the event of AppKit is still
/// the button of an earlier click being let go.
fn a_slider_is_moved_after_a_click_somewhere_else() {
    let ui = Ui::new();
    release_the_button();
    let (node, _) = slider(&ui, 200.0);
    release_the_button();
    let choose = Action::SetValue(Value::F64(10.0));
    ui.app.perform(node, &choose).unwrap();
    assert_eq!(ui.events(1), changes(node, &[10.0]));
    view(&ui, node)
        .cell()
        .unwrap()
        .accessibilityPerformIncrement();
    assert_eq!(ui.events(1), changes(node, &[11.0]));
}

fn a_value_can_be_corrected_during_a_drag() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    let seen = std::rc::Rc::new(RefCell::new(Vec::new()));
    let (app, own) = (ui.app.clone(), std::rc::Rc::clone(&seen));
    let handler = move |event: &nativane_core::Event| {
        if let Some(Value::F64(value)) = event.value {
            own.borrow_mut().push(value);
            handled(app.set(node, PropertyId::Number, value.min(50.0)));
        }
    };
    handled(ui.app.set_handler(node, EventKind::Change, handler));
    ui.wait_for_mouse(window);
    let middle = ui.middle(node);
    let at = |from_middle: f64| NSPoint::new(middle.x + from_middle, middle.y);
    ui.mouse(window, NSEventType::LeftMouseDown, at(-92.0));
    let mut step = 0;
    ui.drag(window, at(40.0));
    ui.wait_for("the end of the drag", || {
        let is_above = seen.borrow().last().is_some_and(|value| *value > 60.0);
        if step == 0 && is_above && !ui.app.is_turn_requested() {
            step = 1;
            ui.mouse(window, NSEventType::LeftMouseUp, at(40.0));
        }
        step == 1 && !is_tracking()
    });
    ui.settle();
    ui.pass();
    assert_eq!(view(&ui, node).doubleValue(), 50.0, "{seen:?}");
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(50.0));
}

define_class!(
    /// Counts the turns of the wheel that reach it, as a view that scrolls gets them.
    /// One of macOS would not scroll while the screen is locked.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<u32>]
    pub struct Around;

    impl Around {
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, _: &NSEvent) {
            self.ivars().set(self.ivars().get() + 1);
        }
    }
);

impl Around {
    pub fn new() -> Retained<Around> {
        let around = Around::alloc(main_thread()).set_ivars(Cell::new(0));
        // SAFETY: the initializer of `NSView`.
        unsafe { msg_send![super(around), initWithFrame: NSRect::ZERO] }
    }

    pub fn count(&self) -> u32 {
        self.ivars().get()
    }
}

fn the_wheel_does_not_move_a_slider_but_goes_to_what_it_is_in() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Number, 50.0);
    handled(ui.app.focus(node));
    ui.settle();
    let control = view(&ui, node);
    let area = NSRect::new(NSPoint::ZERO, NSSize::new(200.0, 100.0));
    let around = Around::new();
    around.setFrame(area);
    let content = ui.native(window).contentView().unwrap();
    content.addSubview(&around);
    around.addSubview(&control);
    // In the pixels of a trackpad and in the lines of a wheel.
    for unit in [0, 1] {
        control.scrollWheel(&wheel(unit, -3));
    }
    ui.wait_for("the wheel", || around.count() == 2);
    ui.pass();
    assert_eq!(control.doubleValue(), 50.0);
    assert_eq!(ui.take_events(), []);
    content.addSubview(&control);
    around.removeFromSuperview();
}

fn a_screen_reader_has_the_name_and_value_of_a_slider_and_moves_it() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    ui.set(node, PropertyId::AccessibleLabel, "Volume");
    ui.set(node, PropertyId::Number, 30.0);
    ui.settle();
    let cell = view(&ui, node).cell().unwrap();
    let name = cell.accessibilityLabel().map(|name| name.to_string());
    assert_eq!(name.as_deref(), Some("Volume"));
    let value = cell.accessibilityValue();
    let value = value.and_then(|value| value.downcast::<NSNumber>().ok());
    assert_eq!(value.map(|value| value.doubleValue()), Some(30.0));
    // AppKit answers `false` also where it has moved the slider.
    cell.accessibilityPerformIncrement();
    assert_eq!(ui.events(1), changes(node, &[31.0]));
    cell.accessibilityPerformDecrement();
    assert_eq!(ui.events(1), changes(node, &[30.0]));
}

fn a_progress_bar_shows_its_part_or_that_it_goes_on() {
    let ui = Ui::new();
    let bar = ui.node(
        WidgetKind::ProgressBar,
        &[(PropertyId::Number, Value::F64(60.0))],
    );
    ui.set(bar, PropertyId::AccessibleLabel, "Done");
    ui.window(&[bar]);
    ui.settle();
    let view = ui.view(bar).downcast::<NSProgressIndicator>().unwrap();
    assert!(!view.isIndeterminate());
    assert_eq!(view.doubleValue(), 0.6);
    let name = view.accessibilityLabel().map(|name| name.to_string());
    assert_eq!(name, Some(NSString::from_str("Done").to_string()));
    ui.set(bar, PropertyId::Maximum, 30.0);
    ui.settle();
    assert_eq!(view.doubleValue(), 1.0);
    ui.set(bar, PropertyId::Maximum, 0.0);
    ui.settle();
    assert_eq!(view.doubleValue(), 0.0);
    // It settles while it goes on.
    ui.set(bar, PropertyId::Indeterminate, true);
    ui.settle();
    assert!(view.isIndeterminate());
    ui.set(bar, PropertyId::Indeterminate, false);
    ui.set(bar, PropertyId::Maximum, 100.0);
    ui.settle();
    assert_eq!(view.doubleValue(), 0.6);
}

/// The indicators that AppKit was told to move and not to stop since.
struct Moving {
    start: Imp,
    stop: Imp,
}

thread_local! {
    static MOVING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

type Call = unsafe extern "C-unwind" fn(&AnyObject, Sel, *const AnyObject);

extern "C-unwind" fn started(bar: &AnyObject, _: Sel, _: *const AnyObject) {
    MOVING.with_borrow_mut(|all| all.push(std::ptr::from_ref(bar) as usize));
}

extern "C-unwind" fn stopped(bar: &AnyObject, _: Sel, _: *const AnyObject) {
    MOVING.with_borrow_mut(|all| all.retain(|one| *one != std::ptr::from_ref(bar) as usize));
}

/// Puts these in the place of what starts and stops an indicator, and returns
/// what was there.
///
/// # Safety
///
/// Both have to be functions for these methods.
unsafe fn exchange(start: Imp, stop: Imp) -> (Imp, Imp) {
    let method = |name| NSProgressIndicator::class().instance_method(name).unwrap();
    // SAFETY: by the contract of this function.
    unsafe {
        (
            method(sel!(startAnimation:)).set_implementation(start),
            method(sel!(stopAnimation:)).set_implementation(stop),
        )
    }
}

impl Moving {
    /// AppKit does not say whether an indicator moves, so this listens to what it
    /// is told.
    fn watch() -> Moving {
        // SAFETY: both take what the methods take. A function has one size.
        let (start, stop) = unsafe {
            exchange(
                std::mem::transmute::<Call, Imp>(started),
                std::mem::transmute::<Call, Imp>(stopped),
            )
        };
        Moving { start, stop }
    }

    fn has(&self, bar: &NSProgressIndicator) -> bool {
        MOVING.with_borrow(|all| all.contains(&(std::ptr::from_ref(bar) as usize)))
    }
}

impl Drop for Moving {
    fn drop(&mut self) {
        // SAFETY: what was there before.
        unsafe { exchange(self.start, self.stop) };
    }
}

fn a_progress_bar_moves_only_while_it_can_be_seen() {
    let moving = Moving::watch();
    let ui = Ui::new();
    let [bar, other] = [(); 2].map(|()| {
        ui.node(
            WidgetKind::ProgressBar,
            &[(PropertyId::Indeterminate, true.into())],
        )
    });
    let (window, column) = ui.window(&[bar, other]);
    ui.settle();
    let view = |node| ui.view(node).downcast::<NSProgressIndicator>().unwrap();
    let (first, second) = (view(bar), view(other));
    let expect = |is_moving: [bool; 2], when: &str| {
        ui.settle();
        assert_eq!(
            [moving.has(&first), moving.has(&second)],
            is_moving,
            "{when}"
        );
    };
    expect([true, true], "shown");
    for (node, both) in [(bar, false), (column, true), (window, true)] {
        ui.set(node, PropertyId::Visible, false);
        expect([false, !both], "hidden");
        ui.set(node, PropertyId::Visible, true);
        expect([true, true], "shown again");
    }
    ui.set(bar, PropertyId::Indeterminate, false);
    expect([false, true], "no longer indeterminate");
    ui.set(bar, PropertyId::Indeterminate, true);
    expect([true, true], "indeterminate again");
    handled(ui.app.destroy(bar));
    expect([false, true], "destroyed");
    drop(ui);
    assert!(!moving.has(&second), "after the end of the application");
}

fn both_are_160_wide_and_keep_the_frame_they_are_given() {
    let ui = Ui::new();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.set(column, PropertyId::Align, nativane_core::Align::Start);
    let [slider, bar, narrow, thin] = [
        WidgetKind::Slider,
        WidgetKind::ProgressBar,
        WidgetKind::Slider,
        WidgetKind::ProgressBar,
    ]
    .map(|kind| {
        let node = ui.node(kind, &[]);
        ui.app.append(column, node).unwrap();
        node
    });
    for node in [narrow, thin] {
        ui.length(node, PropertyId::Width, 40.0);
        ui.length(node, PropertyId::Height, 61.0);
    }
    ui.window(&[column]);
    ui.settle();
    let size = |node| {
        let frame = ui.observe(node).frame;
        (frame.width, frame.height)
    };
    assert_eq!(size(slider).0, 160.0);
    assert_eq!(size(bar).0, 160.0);
    assert_eq!((size(narrow), size(thin)), ((40.0, 61.0), (40.0, 61.0)));
    assert!(!view(&ui, narrow).isVertical());
}
