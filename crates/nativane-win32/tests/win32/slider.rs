//! The trackbar of a Slider and the progress bar.

use nativane_core::{Action, ActionError, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::RECT;
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationLegacyIAccessiblePattern,
    UIA_LegacyIAccessiblePatternId, UIA_ProgressBarControlTypeId, UIA_SliderControlTypeId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::support::{Seen, Ui, outer, send};
use crate::user::{bring_to_front, drag, move_the_pointer_away, press};

const TBM_GETPOS: u32 = wm::WM_USER;
const TBM_GETTHUMBRECT: u32 = wm::WM_USER + 25;
const PBM_GETPOS: u32 = wm::WM_USER + 8;
const PBS_MARQUEE: isize = 0x8;

fn numbers(node: NodeId, values: &[f64]) -> Vec<Seen> {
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

/// A shown Slider of this width, which has the focus.
fn slider(ui: &Ui, width: f64) -> (NodeId, NodeId) {
    let slider = ui.node(WidgetKind::Slider, &[]);
    ui.length(slider, PropertyId::Width, width);
    let (window, _) = ui.window(&[slider]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    bring_to_front(ui, window);
    ui.app.perform(slider, &Action::Focus).unwrap();
    (slider, window)
}

fn position(ui: &Ui, node: NodeId) -> isize {
    send(ui.handle(node), TBM_GETPOS, 0, 0)
}

#[test]
fn the_keys_move_a_slider_by_steps_by_tenths_and_to_its_limits() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Number, 30.0);
    ui.settle();
    assert!(ui.is_focused(node));
    let keys = [
        VK_RIGHT, VK_UP, VK_LEFT, VK_DOWN, VK_PRIOR, VK_NEXT, VK_END, VK_RIGHT, VK_HOME, VK_NEXT,
    ];
    for key in keys {
        press(&[], key);
    }
    let expected = [31.0, 32.0, 31.0, 30.0, 40.0, 30.0, 100.0, 0.0];
    assert_eq!(ui.events(expected.len()), numbers(node, &expected));
    assert_eq!(position(&ui, node), 0);
}

#[test]
fn a_slider_goes_by_its_step_and_to_a_maximum_between_two_steps() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Step, 0.3);
    ui.set(node, PropertyId::Maximum, 1.0);
    ui.settle();
    for key in [VK_RIGHT, VK_RIGHT, VK_RIGHT, VK_RIGHT, VK_LEFT] {
        press(&[], key);
    }
    let expected = [0.3, 0.6, 0.9, 1.0, 0.9];
    assert_eq!(ui.events(expected.len()), numbers(node, &expected));
    // Without steps a key moves by a hundredth of the range, exactly.
    ui.set(node, PropertyId::Step, 0.0);
    ui.set(node, PropertyId::Number, 0.333);
    ui.settle();
    press(&[], VK_RIGHT);
    assert_eq!(values(&ui.events(1)), [0.343]);
}

#[test]
fn dragging_the_thumb_reports_each_value_it_passes() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 300.0);
    move_the_pointer_away();
    let place = outer(ui.handle(node));
    // The thumb is at the left end. The trackbar keeps the distance between the
    // pointer and the middle of the thumb, so the drag begins there.
    let mut thumb = RECT::default();
    send(
        ui.handle(node),
        TBM_GETTHUMBRECT,
        0,
        &raw mut thumb as isize,
    );
    let first = (thumb.left + thumb.right) / 2;
    let way = f64::from(place.right - place.left - 2 * first);
    let at = |part: f64| place.left + first + (way * part) as i32;
    let y = (place.top + place.bottom) / 2;
    let ways = [at(0.0), at(0.25), at(0.5), at(0.75), at(1.0) + 40, at(0.5)];
    let trackbar = ui.handle(node);
    let wanted = [0, 25, 50, 75, 100, 50];
    drag(&ui, &ways.map(|x| (x, y)), |index| {
        // The pointer is at whole pixels, so a value is only roughly there.
        ui.wait_for("the drag", || match index {
            // SAFETY: takes nothing.
            0 => trackbar == unsafe { GetCapture() },
            _ => position(&ui, node).abs_diff(wanted[index]) <= 2,
        });
    });
    let seen = values(&ui.take_events());
    let top = seen.iter().position(|value| *value == 100.0);
    let top = top.unwrap_or_else(|| panic!("never at the end: {seen:?}"));
    assert!(seen[..=top].is_sorted(), "{seen:?}");
    assert!(seen[top..].iter().rev().is_sorted(), "{seen:?}");
    assert!(top >= 2, "{seen:?}");
    let last = seen[seen.len() - 1];
    assert!((48.0..=52.0).contains(&last), "{seen:?}");
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(last));
    assert_eq!(position(&ui, node), last as isize);
}

#[test]
fn a_value_outside_the_limits_is_shown_as_the_nearest_and_not_reported() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Number, 250.0);
    ui.settle();
    assert_eq!(position(&ui, node), 100);
    ui.set(node, PropertyId::Maximum, 300.0);
    ui.settle();
    assert_eq!(position(&ui, node), 250);
    ui.set(node, PropertyId::Minimum, 400.0);
    ui.settle();
    assert_eq!(position(&ui, node), 0);
    press(&[], VK_RIGHT);
    press(&[], VK_LEFT);
    ui.settle();
    assert_eq!(ui.take_events(), []);
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(250.0));
}

#[test]
fn set_value_takes_a_number_to_the_next_step_and_refuses_one_outside() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    let choose = |value: f64| ui.app.perform(node, &Action::SetValue(Value::F64(value)));
    choose(41.6).unwrap();
    assert_eq!(ui.events(1), numbers(node, &[42.0]));
    assert_eq!(position(&ui, node), 42);
    choose(42.0).unwrap();
    assert!(matches!(choose(101.0), Err(ActionError::Failed(_))));
    ui.set(node, PropertyId::Enabled, false);
    ui.settle();
    assert!(choose(1.0).is_err());
    assert_eq!(ui.take_events(), []);
}

#[test]
fn ui_automation_has_the_name_and_the_value_of_a_slider() {
    let ui = Ui::new();
    let properties = [
        (PropertyId::AccessibleLabel, "Volume".into()),
        (PropertyId::Maximum, Value::F64(1.0)),
        (PropertyId::Step, Value::F64(0.1)),
        (PropertyId::Number, Value::F64(0.3)),
    ];
    let slider = ui.node(WidgetKind::Slider, &properties);
    let bar = ui.node(
        WidgetKind::ProgressBar,
        &[(PropertyId::AccessibleLabel, "Done".into())],
    );
    ui.window(&[slider, bar]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    // SAFETY: the class is that of the interface.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let find = |node| {
        // SAFETY: calls of an interface that is there.
        unsafe {
            let element = automation.ElementFromHandle(ui.handle(node)).unwrap();
            let name = String::from_utf16_lossy(&element.CurrentName().unwrap());
            (element.clone(), name, element.CurrentControlType().unwrap())
        }
    };
    let value = || {
        let (element, name, kind) = find(slider);
        assert_eq!((name.as_str(), kind), ("Volume", UIA_SliderControlTypeId));
        // SAFETY: as above.
        unsafe {
            let legacy: IUIAutomationLegacyIAccessiblePattern = element
                .GetCurrentPatternAs(UIA_LegacyIAccessiblePatternId)
                .unwrap();
            String::from_utf16_lossy(&legacy.CurrentValue().unwrap())
        }
    };
    assert_eq!(value(), "0.3");
    ui.app
        .perform(slider, &Action::SetValue(Value::F64(0.7)))
        .unwrap();
    ui.events(1);
    assert_eq!(value(), "0.7");
    let (_, name, kind) = find(bar);
    assert_eq!(
        (name.as_str(), kind),
        ("Done", UIA_ProgressBarControlTypeId)
    );
}

#[test]
fn a_progress_bar_shows_its_value_or_runs() {
    let ui = Ui::new();
    let bar = ui.node(
        WidgetKind::ProgressBar,
        &[(PropertyId::Number, Value::F64(60.0))],
    );
    ui.length(bar, PropertyId::Width, 200.0);
    ui.window(&[bar]);
    ui.settle();
    let filled = || send(ui.handle(bar), PBM_GETPOS, 0, 0);
    let is_marquee = || {
        // SAFETY: takes a handle and a number.
        let style = unsafe { wm::GetWindowLongPtrW(ui.handle(bar), wm::GWL_STYLE) };
        style & PBS_MARQUEE != 0
    };
    assert_eq!((filled(), is_marquee()), (6000, false));
    ui.set(bar, PropertyId::Maximum, 30.0);
    ui.settle();
    assert_eq!(filled(), 10_000);
    ui.set(bar, PropertyId::Maximum, 0.0);
    ui.settle();
    assert_eq!(filled(), 0);
    ui.set(bar, PropertyId::Maximum, 100.0);
    ui.set(bar, PropertyId::Indeterminate, true);
    // The settled application stays so while the bar moves.
    ui.settle();
    assert!(is_marquee());
    let first = ui.picture(bar);
    ui.wait_for("it moves", || ui.picture(bar) != first);
    ui.set(bar, PropertyId::Visible, false);
    ui.settle();
    ui.set(bar, PropertyId::Visible, true);
    ui.settle();
    let again = ui.picture(bar);
    ui.wait_for("it moves once more", || ui.picture(bar) != again);
    ui.set(bar, PropertyId::Indeterminate, false);
    ui.settle();
    assert_eq!((filled(), is_marquee()), (6000, false));
}

#[test]
fn both_are_160_wide_and_in_the_middle_of_a_higher_frame() {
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
    assert_eq!(size(slider), (160.0, 23.0));
    assert_eq!(size(bar), (160.0, 15.0));
    assert_eq!((size(narrow), size(thin)), ((40.0, 61.0), (40.0, 61.0)));
    let height = |node| {
        let place = outer(ui.handle(node));
        place.bottom - place.top
    };
    let scale = height(slider);
    assert_eq!(height(narrow), scale);
    assert_eq!(height(thin), height(bar));
}

#[test]
fn a_slider_and_a_progress_bar_can_be_seen_light_and_dark() {
    for is_dark in [false, true] {
        let ui = if is_dark { Ui::dark() } else { Ui::new() };
        let slider = ui.node(WidgetKind::Slider, &[]);
        ui.set(slider, PropertyId::Number, 50.0);
        let bar = ui.node(WidgetKind::ProgressBar, &[]);
        ui.set(bar, PropertyId::Number, 50.0);
        ui.window(&[slider, bar]);
        ui.settle();
        move_the_pointer_away();

        // The thumb stands out against what is at the corner, which is the window.
        let picture = ui.picture(slider);
        let (height, width) = (picture.len(), picture[0].len());
        let behind = picture[0][0];
        let apart = |one: [u8; 3], other: [u8; 3]| {
            let pairs = one.iter().zip(other);
            pairs.map(|(one, other)| one.abs_diff(other)).max().unwrap()
        };
        let row = &picture[height / 2];
        let thumb = &row[width / 2 - 3..=width / 2 + 3];
        assert!(
            thumb.iter().any(|pixel| apart(*pixel, behind) > 40),
            "dark {is_dark}: {thumb:?} on {behind:?}"
        );

        let picture = ui.picture(bar);
        let (height, width) = (picture.len(), picture[0].len());
        let row = &picture[height / 2];
        let (filled, empty) = (row[width / 4], row[width * 3 / 4]);
        assert!(
            apart(filled, empty) > 40,
            "dark {is_dark}: {filled:?}, {empty:?}"
        );
        // What is not filled is as dark as the window.
        let is_dark_too = empty.iter().all(|channel| *channel < 100);
        assert_eq!(is_dark_too, is_dark, "{empty:?}");
    }
}
