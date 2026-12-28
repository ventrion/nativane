//! The trackbar of a Slider and the progress bar.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nativane_core::{Action, ActionError, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{
    E_INVALIDARG, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
};
use nativane_win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use nativane_win32::windows::Win32::System::Variant::VARIANT;
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationElement6,
    IUIAutomationFocusChangedEventHandler, IUIAutomationFocusChangedEventHandler_Impl,
    IUIAutomationPropertyChangedEventHandler, IUIAutomationPropertyChangedEventHandler_Impl,
    IUIAutomationRangeValuePattern, OrientationType_Horizontal, TreeScope_Element,
    UIA_E_INVALIDOPERATION, UIA_PROPERTY_ID, UIA_ProgressBarControlTypeId,
    UIA_RangeValueMaximumPropertyId, UIA_RangeValuePatternId, UIA_RangeValueValuePropertyId,
    UIA_SliderControlTypeId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{HRESULT, Interface, Ref, Result};
use windows_core::implement;

use crate::layout::rescale;
use crate::support::{Seen, Ui, outer, send};
use crate::toggle::system;
use crate::user::{bring_to_front, click, drag, move_the_pointer_away, press, turn_wheel_over};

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

/// Where the middle of the thumb is for parts of the range, from the thumb being
/// at the left end now.
fn track(ui: &Ui, node: NodeId) -> impl Fn(f64) -> (i32, i32) + use<> {
    let control = ui.handle(node);
    let place = outer(control);
    let mut thumb = RECT::default();
    send(control, TBM_GETTHUMBRECT, 0, &raw mut thumb as isize);
    let first = (thumb.left + thumb.right) / 2;
    let way = f64::from(place.right - place.left - 2 * first);
    let y = (place.top + place.bottom) / 2;
    move |part| (place.left + first + (way * part) as i32, y)
}

#[test]
fn a_drag_ends_where_the_slider_is_disabled_hidden_or_destroyed() {
    for how in ["disabled", "hidden", "destroyed"] {
        let ui = Ui::new();
        let node = ui.node(WidgetKind::Slider, &[(PropertyId::Step, 25.0.into())]);
        ui.length(node, PropertyId::Width, 300.0);
        let button = ui.text(WidgetKind::Button, "Beside");
        let (window, _) = ui.window(&[node, button]);
        ui.listen(node, EventKind::Change);
        ui.listen(button, EventKind::Click);
        ui.settle();
        bring_to_front(&ui, window);
        let at = track(&ui, node);
        let trackbar = ui.handle(node);
        let change = |value| (node, EventKind::Change, Some(Value::F64(value)));
        drag(&ui, &[0.0, 0.5, 0.75, 1.0].map(at), |index| match index {
            // SAFETY: takes nothing.
            0 => ui.wait_for("the drag", || trackbar == unsafe { GetCapture() }),
            1 => {
                ui.wait_for("the middle", || position(&ui, node) == 2);
                ui.settle();
                match how {
                    "disabled" => ui.set(node, PropertyId::Enabled, false),
                    "hidden" => ui.set(node, PropertyId::Visible, false),
                    _ => ui.app.destroy(node).unwrap(),
                }
                ui.settle();
            }
            _ => ui.settle(),
        });
        assert_eq!(ui.take_events(), [change(50.0)], "{how}");
        // This click comes after all that the mouse did before.
        click(ui.handle(button), 1);
        assert_eq!(ui.events(1), [(button, EventKind::Click, None)], "{how}");
        if how == "destroyed" {
            continue;
        }
        assert_eq!(ui.value(node, PropertyId::Number), Value::F64(50.0));
        assert_eq!(position(&ui, node), 2, "{how}");
        ui.set(node, PropertyId::Enabled, true);
        ui.set(node, PropertyId::Visible, true);
        ui.settle();
        ui.app.perform(node, &Action::Focus).unwrap();
        press(&[], VK_RIGHT);
        assert_eq!(ui.events(1), [change(75.0)], "{how}");
    }
}

#[test]
fn a_value_can_be_corrected_during_a_drag() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 300.0);
    ui.set(node, PropertyId::Step, 25.0);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (app, own) = (ui.app.clone(), Rc::clone(&seen));
    let handler = move |event: &nativane_core::Event| {
        if let Some(Value::F64(value)) = event.value {
            own.borrow_mut().push(value);
            app.set(node, PropertyId::Number, value.min(50.0)).unwrap();
        }
    };
    ui.app
        .set_handler(node, EventKind::Change, handler)
        .unwrap();
    ui.settle();
    let at = track(&ui, node);
    let trackbar = ui.handle(node);
    drag(&ui, &[0.0, 0.25, 1.0, 0.75].map(at), |index| {
        ui.wait_for("the drag", || match index {
            // SAFETY: takes nothing.
            0 => trackbar == unsafe { GetCapture() },
            1 => *seen.borrow() == [25.0],
            2 => seen.borrow().last() == Some(&100.0),
            _ => seen.borrow().last() == Some(&75.0),
        });
        ui.settle();
        assert_eq!(position(&ui, node), [0, 1, 2, 2][index]);
    });
    ui.settle();
    assert_eq!(position(&ui, node), 2);
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(50.0));
}

/// Counts a message that a window gets, in the number that `data` points to.
unsafe extern "system" fn count_messages(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    counted: usize,
    data: usize,
) -> LRESULT {
    if message as usize == counted {
        COUNTS.with_borrow_mut(|counts| counts[data] += 1);
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

thread_local! {
    static COUNTS: RefCell<[usize; 2]> = const { RefCell::new([0; 2]) };
}

/// Counts a message of a window at a place of the counts, from 0 on.
fn count(window: HWND, message: u32, place: usize) {
    COUNTS.with_borrow_mut(|counts| counts[place] = 0);
    // SAFETY: the procedure is a function that keeps nothing.
    let is_set =
        unsafe { SetWindowSubclass(window, Some(count_messages), message as usize, place) };
    assert!(is_set.as_bool());
}

fn counted() -> [usize; 2] {
    COUNTS.with_borrow(|counts| *counts)
}

#[test]
fn the_wheel_over_a_slider_goes_to_the_window_around_it() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Number, 30.0);
    ui.settle();
    count(ui.handle(window), wm::WM_MOUSEWHEEL, 0);
    turn_wheel_over(ui.handle(node));
    let mut since = Instant::now();
    ui.wait_for("the wheel", || {
        // On the CI runner one gets lost now and then, as a click does.
        if since.elapsed() > Duration::from_secs(1) {
            turn_wheel_over(ui.handle(node));
            since = Instant::now();
        }
        counted()[0] > 0
    });
    ui.settle();
    assert_eq!(position(&ui, node), 30);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn what_the_user_chose_stays_when_something_else_changes() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    press(&[], VK_END);
    assert_eq!(ui.events(1), numbers(node, &[100.0]));
    ui.length(node, PropertyId::Width, 150.0);
    ui.set(node, PropertyId::Maximum, 200.0);
    ui.settle();
    assert_eq!(position(&ui, node), 100);
    ui.set(node, PropertyId::Minimum, -50.0);
    ui.settle();
    assert_eq!(position(&ui, node), 150);
    assert_eq!(ui.take_events(), []);
}

#[test]
fn a_progress_bar_runs_only_while_it_can_be_seen() {
    let ui = Ui::new();
    let [bar, other] = [(); 2].map(|()| {
        ui.node(
            WidgetKind::ProgressBar,
            &[(PropertyId::Indeterminate, true.into())],
        )
    });
    let (window, _) = ui.window(&[bar]);
    // In a window of its own, whose timer says that time has passed.
    ui.window(&[other]);
    ui.settle();
    count(ui.handle(bar), wm::WM_TIMER, 0);
    count(ui.handle(other), wm::WM_TIMER, 1);
    let passed = |is_running: bool, when: &str| {
        ui.settle();
        let before = counted();
        ui.wait_for(when, || {
            let now = counted();
            now[1] >= before[1] + 5 && (now[0] >= before[0] + 5 || !is_running)
        });
        assert_eq!(counted()[0] > before[0], is_running, "{when}");
    };
    passed(true, "it runs");
    for node in [bar, window] {
        ui.set(node, PropertyId::Visible, false);
        passed(false, "it is hidden");
        ui.set(node, PropertyId::Visible, true);
        passed(true, "it is shown again");
    }
    ui.set(bar, PropertyId::Indeterminate, false);
    passed(false, "it has a value");
    ui.set(bar, PropertyId::Indeterminate, true);
    passed(true, "it has none again");
    let handle = ui.handle(bar);
    ui.app.destroy(bar).unwrap();
    passed(false, "it is gone");
    // SAFETY: takes a handle, valid or not.
    assert!(!unsafe { wm::IsWindow(Some(handle)) }.as_bool());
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

/// COM on a thread that a tool would have.
struct Com;

impl Com {
    fn new() -> Com {
        // SAFETY: takes a constant.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
        Com
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: goes with the call in `new`.
        unsafe { CoUninitialize() };
    }
}

/// Does something with UI Automation while the application runs, as a tool does it
/// that is another program. It gets the element of a control.
#[track_caller]
fn with_a_tool<T: Send + 'static>(
    ui: &Ui,
    node: NodeId,
    work: impl FnOnce(&IUIAutomation, IUIAutomationElement) -> T + Send + 'static,
) -> T {
    let control = ui.handle(node).0 as isize;
    let tool = std::thread::spawn(move || {
        let _com = Com::new();
        // SAFETY: the class is that of the interface, and the handle is one.
        unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let element = automation.ElementFromHandle(HWND(control as *mut _));
            work(&automation, element.unwrap())
        }
    });
    ui.wait_for("the tool is done", || tool.is_finished());
    ui.settle();
    tool.join().unwrap()
}

fn range_of(element: &IUIAutomationElement) -> IUIAutomationRangeValuePattern {
    // SAFETY: a call of an interface that is there.
    unsafe { element.GetCurrentPatternAs(UIA_RangeValuePatternId) }.unwrap()
}

/// The value, the limits, what an arrow and what a page moves by.
fn numbers_of(element: &IUIAutomationElement) -> [f64; 5] {
    let range = range_of(element);
    // SAFETY: calls of an interface that is there.
    unsafe {
        [
            range.CurrentValue(),
            range.CurrentMinimum(),
            range.CurrentMaximum(),
            range.CurrentSmallChange(),
            range.CurrentLargeChange(),
        ]
    }
    .map(Result::unwrap)
}

#[test]
fn ui_automation_has_the_numbers_of_a_slider() {
    let ui = Ui::new();
    let tenths = [
        (PropertyId::Maximum, Value::F64(1.0)),
        (PropertyId::Step, Value::F64(0.1)),
        (PropertyId::Number, Value::F64(0.3)),
    ];
    let slider = ui.node(WidgetKind::Slider, &tenths);
    ui.window(&[slider]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    let numbers = || with_a_tool(&ui, slider, |_, element| numbers_of(&element));
    assert_eq!(numbers(), [0.3, 0.0, 1.0, 0.1, 0.1]);
    let choose = Action::SetValue(Value::F64(0.7));
    ui.app.perform(slider, &choose).unwrap();
    assert_eq!(numbers()[0], 0.7);
    ui.take_events();

    // A tool moves it as the user does, to an allowed number.
    let set = |value: f64| {
        with_a_tool(&ui, slider, move |_, element| {
            // SAFETY: a call of an interface that is there.
            unsafe { range_of(&element).SetValue(value) }
        })
    };
    set(0.42).unwrap();
    assert_eq!(ui.take_events(), self::numbers(slider, &[0.4]));
    assert_eq!(numbers()[0], 0.4);
    assert_eq!(position(&ui, slider), 4);
    assert_eq!(set(1.5).unwrap_err().code(), E_INVALIDARG);
    ui.set(slider, PropertyId::Enabled, false);
    ui.settle();
    // UI Automation says no before it asks: such a one is only to be read.
    let refused = HRESULT(UIA_E_INVALIDOPERATION.cast_signed());
    assert_eq!(set(0.9).unwrap_err().code(), refused);
    assert_eq!(ui.take_events(), []);
    assert_eq!(numbers()[0], 0.4);

    // Without steps, and with a value that is not allowed.
    ui.set(slider, PropertyId::Step, 0.0);
    ui.set(slider, PropertyId::Minimum, -100.0);
    ui.set(slider, PropertyId::Maximum, 100.0);
    ui.set(slider, PropertyId::Number, 500.0);
    ui.settle();
    assert_eq!(numbers(), [100.0, -100.0, 100.0, 2.0, 20.0]);
}

#[test]
fn ui_automation_has_the_names_the_kinds_and_the_focus() {
    let ui = Ui::new();
    let words = |name: &str, more: &str| {
        [
            (PropertyId::AccessibleLabel, name.into()),
            (PropertyId::AccessibleDescription, more.into()),
        ]
    };
    let slider = ui.node(WidgetKind::Slider, &words("Volume", "Of the music"));
    let plain = ui.node(WidgetKind::Slider, &[]);
    let bar = ui.node(WidgetKind::ProgressBar, &words("Done", "So far"));
    let (window, _) = ui.window(&[slider, plain, bar]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(slider, &Action::Focus).unwrap();
    ui.settle();
    let look = |node| {
        with_a_tool(&ui, node, |automation, element| {
            // SAFETY: calls of interfaces that are there.
            unsafe {
                let more: IUIAutomationElement6 = element.cast().unwrap();
                let focused = automation.GetFocusedElement().unwrap();
                (
                    String::from_utf16_lossy(&element.CurrentName().unwrap()),
                    String::from_utf16_lossy(&more.CurrentFullDescription().unwrap()),
                    element.CurrentControlType().unwrap(),
                    element.CurrentIsKeyboardFocusable().unwrap().as_bool(),
                    element.CurrentHasKeyboardFocus().unwrap().as_bool(),
                    element.CurrentIsEnabled().unwrap().as_bool(),
                    focused.CurrentNativeWindowHandle().unwrap()
                        == element.CurrentNativeWindowHandle().unwrap(),
                )
            }
        })
    };
    let kind = UIA_SliderControlTypeId;
    let expected = |name: &str, more: &str, has_focus, is_enabled| {
        let (name, more) = (name.to_owned(), more.to_owned());
        (name, more, kind, true, has_focus, is_enabled, has_focus)
    };
    assert_eq!(look(slider), expected("Volume", "Of the music", true, true));
    assert_eq!(look(plain), expected("", "", false, true));
    let (name, more, kind, ..) = look(bar);
    let done = ("Done", "So far", UIA_ProgressBarControlTypeId);
    assert_eq!((name.as_str(), more.as_str(), kind), done);
    ui.set(slider, PropertyId::AccessibleLabel, "Loudness");
    ui.set(plain, PropertyId::Enabled, false);
    ui.settle();
    assert_eq!(look(slider).0, "Loudness");
    assert!(!look(plain).5);

    // A tool can move the focus, and sees where the control is.
    let place = outer(ui.handle(slider));
    ui.set(plain, PropertyId::Enabled, true);
    ui.settle();
    with_a_tool(&ui, plain, |_, element| {
        // SAFETY: a call of an interface that is there.
        unsafe { element.SetFocus() }.unwrap();
    });
    assert!(ui.is_focused(plain));
    let (seen, orientation) = with_a_tool(&ui, slider, |_, element| {
        // SAFETY: calls of an interface that is there.
        unsafe {
            let orientation = element.CurrentOrientation().unwrap();
            (element.CurrentBoundingRectangle().unwrap(), orientation)
        }
    });
    assert_eq!((seen, orientation), (place, OrientationType_Horizontal));
}

/// What a tool is told, in its order.
type Told<T> = Arc<Mutex<Vec<T>>>;

#[implement(IUIAutomationPropertyChangedEventHandler)]
struct Changes(Told<(UIA_PROPERTY_ID, f64)>);

impl IUIAutomationPropertyChangedEventHandler_Impl for Changes_Impl {
    fn HandlePropertyChangedEvent(
        &self,
        _: Ref<IUIAutomationElement>,
        property: UIA_PROPERTY_ID,
        value: &VARIANT,
    ) -> Result<()> {
        let value = f64::try_from(value).unwrap_or(f64::NAN);
        self.0.lock().unwrap().push((property, value));
        Ok(())
    }
}

#[implement(IUIAutomationFocusChangedEventHandler)]
struct Focuses(Told<isize>);

impl IUIAutomationFocusChangedEventHandler_Impl for Focuses_Impl {
    fn HandleFocusChangedEvent(&self, element: Ref<IUIAutomationElement>) -> Result<()> {
        // SAFETY: a call of an interface that is there.
        let window = unsafe { element.ok()?.CurrentNativeWindowHandle() }?;
        self.0.lock().unwrap().push(window.0 as isize);
        Ok(())
    }
}

#[test]
fn ui_automation_is_told_of_each_value_and_of_the_focus() {
    let ui = Ui::new();
    let slider = ui.node(WidgetKind::Slider, &[(PropertyId::Number, 30.0.into())]);
    let button = ui.text(WidgetKind::Button, "Beside");
    let (window, _) = ui.window(&[button, slider]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(button, &Action::Focus).unwrap();
    ui.settle();
    let (changes, focuses): (Told<(UIA_PROPERTY_ID, f64)>, Told<isize>) = Default::default();
    let (ready, is_ready): (Sender<()>, Receiver<()>) = channel();
    let (_open, end): (Sender<()>, Receiver<()>) = channel();
    let handlers = (Changes(Arc::clone(&changes)), Focuses(Arc::clone(&focuses)));
    let control = ui.handle(slider).0 as isize;
    let tool = std::thread::spawn(move || {
        let _com = Com::new();
        let changes: IUIAutomationPropertyChangedEventHandler = handlers.0.into();
        let focuses: IUIAutomationFocusChangedEventHandler = handlers.1.into();
        let properties = [
            UIA_RangeValueValuePropertyId,
            UIA_RangeValueMaximumPropertyId,
        ];
        // SAFETY: calls of interfaces that are there.
        unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let element = automation
                .ElementFromHandle(HWND(control as *mut _))
                .unwrap();
            let scope = TreeScope_Element;
            automation
                .AddPropertyChangedEventHandlerNativeArray(
                    &element,
                    scope,
                    None,
                    &changes,
                    &properties,
                )
                .unwrap();
            automation
                .AddFocusChangedEventHandler(None, &focuses)
                .unwrap();
            ready.send(()).unwrap();
            // Until the test is over, or has failed.
            let _ = end.recv_timeout(Duration::from_secs(60));
            automation.RemoveAllEventHandlers().unwrap();
        }
    });
    ui.wait_for("the tool listens", || is_ready.try_recv().is_ok());
    ui.app.perform(slider, &Action::Focus).unwrap();
    ui.wait_for("the focus", || focuses.lock().unwrap().contains(&control));
    for key in [VK_RIGHT, VK_END] {
        press(&[], key);
    }
    let value = |value: f64| (UIA_RangeValueValuePropertyId, value);
    let told = |all: &[(UIA_PROPERTY_ID, f64)]| {
        ui.wait_for("what the tool is told", || {
            changes.lock().unwrap().len() >= all.len()
        });
        ui.settle();
        assert_eq!(std::mem::take(&mut *changes.lock().unwrap()), all);
    };
    told(&[value(31.0), value(100.0)]);
    // By the application, and where the limits decide.
    ui.set(slider, PropertyId::Number, 40.0);
    ui.settle();
    told(&[value(40.0)]);
    ui.set(slider, PropertyId::Maximum, 20.0);
    ui.settle();
    told(&[(UIA_RangeValueMaximumPropertyId, 20.0), value(20.0)]);
    let seen = focuses.lock().unwrap().clone();
    let count = seen.iter().filter(|window| **window == control).count();
    assert_eq!(count, 1, "{seen:?}");
    // The Slider goes while the tool still has it.
    ui.app.destroy(slider).unwrap();
    ui.settle();
    drop(_open);
    ui.wait_for("the tool ends", || tool.is_finished());
    tool.join().unwrap();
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

type Picture = Vec<Vec<[u8; 3]>>;

/// How far two colours are apart in the channel that differs most.
fn apart(one: [u8; 3], other: [u8; 3]) -> u8 {
    let pairs = one.iter().zip(other);
    pairs.map(|(one, other)| one.abs_diff(other)).max().unwrap()
}

/// The channel, in the right half of the control, and the thumb, in the middle, at
/// a value in the middle.
fn channel_and_thumb(picture: &Picture) -> ([u8; 3], [u8; 3]) {
    let row = &picture[picture.len() / 2];
    (row[row.len() * 3 / 4], row[row.len() / 2])
}

/// How many pixels of a picture have about this colour.
fn count_near(picture: &Picture, color: [u8; 3]) -> usize {
    let pixels = picture.iter().flatten();
    pixels.filter(|pixel| apart(**pixel, color) <= 8).count()
}

/// Two Sliders, of which the second is disabled, and a bar, each half full.
fn samples(ui: &Ui) -> ([NodeId; 3], NodeId) {
    let half = [(PropertyId::Number, Value::F64(50.0))];
    let kinds = [
        WidgetKind::Slider,
        WidgetKind::Slider,
        WidgetKind::ProgressBar,
    ];
    let all = kinds.map(|kind| ui.node(kind, &half));
    ui.set(all[1], PropertyId::Enabled, false);
    for node in all {
        ui.length(node, PropertyId::Width, 200.0);
    }
    let (window, _) = ui.window(&all);
    ui.settle();
    move_the_pointer_away();
    (all, window)
}

#[test]
fn a_slider_and_a_progress_bar_can_be_seen_light_and_dark() {
    for is_dark in [false, true] {
        let ui = if is_dark { Ui::dark() } else { Ui::new() };
        let ([slider, disabled, bar], _) = samples(&ui);
        let [slider, disabled] = [slider, disabled].map(|node| ui.picture(node));
        let behind = slider[0][0];
        let (channel, thumb) = channel_and_thumb(&slider);
        let (dim_channel, dim_thumb) = channel_and_thumb(&disabled);
        let seen = format!(
            "dark {is_dark}: on {behind:?} the channel {channel:?} and the thumb {thumb:?}, \
             disabled {dim_channel:?} and {dim_thumb:?}"
        );
        assert!(apart(thumb, behind) > 40, "{seen}");
        assert!(apart(dim_thumb, behind) > 20, "{seen}");
        assert!(apart(dim_thumb, behind) < apart(thumb, behind), "{seen}");
        if is_dark {
            // As the switch of a Toggle has them, off and disabled.
            assert_eq!(channel, [0x9a; 3], "{seen}");
            assert_eq!((dim_channel, dim_thumb), ([0x45; 3], [0x5c; 3]), "{seen}");
        }

        let picture = ui.picture(bar);
        let (height, width) = (picture.len(), picture[0].len());
        let row = &picture[height / 2];
        let (filled, empty) = (row[width / 4], row[width * 3 / 4]);
        assert!(
            apart(filled, empty) > 40,
            "dark {is_dark}: {filled:?}, {empty:?}"
        );
        // What is not filled is as dark as the window, and so is its edge.
        let edge = [
            picture[0][width * 3 / 4],
            picture[height - 1][width * 3 / 4],
            row[width - 1],
        ];
        for color in edge.into_iter().chain([empty]) {
            let is_dark_too = color.iter().all(|channel| *channel < 100);
            assert_eq!(is_dark_too, is_dark, "{edge:?} {empty:?}");
        }
    }
}

#[test]
fn the_look_follows_what_the_user_chooses_meanwhile() {
    let ui = Ui::dark();
    let (nodes, _) = samples(&ui);
    let pictures = |nodes: [NodeId; 3]| nodes.map(|node| ui.picture(node));
    // Not at once, as Windows has a bar run up to its value.
    let expect = |nodes: [NodeId; 3], expected: &[Picture; 3], when: &str| {
        for (node, expected) in nodes.into_iter().zip(expected) {
            let since = Instant::now();
            let differing = || {
                let picture = ui.picture(node);
                let pixels = picture.iter().flatten().zip(expected.iter().flatten());
                let differing = pixels.filter(|(one, other)| one != other);
                let first = differing.clone().next().map(|(one, other)| (*one, *other));
                (differing.count(), first)
            };
            ui.wait_for(when, || {
                differing().0 == 0 || since.elapsed() > Duration::from_secs(5)
            });
            assert_eq!(differing(), (0, None), "{when}, {:?}", ui.app.kind(node));
        }
    };
    let dark = pictures(nodes);
    ui.choose_dark(false);
    let light = pictures(nodes);
    assert!(light.iter().zip(&dark).all(|(one, other)| one != other));
    // The same as if they had been made now.
    let (new, _) = samples(&ui);
    expect(new, &light, "light, as if made now");
    ui.choose_dark(true);
    expect(nodes, &dark, "dark again");
    expect(new, &dark, "dark later");

    ui.choose_contrast(true);
    let [slider, disabled, bar] = nodes.map(|node| ui.picture(node));
    let [mark, text, gray] = [COLOR_HIGHLIGHT, COLOR_BTNTEXT, COLOR_GRAYTEXT].map(system);
    let parts = [&slider, &disabled].map(channel_and_thumb);
    assert_eq!(parts, [(text, mark), (gray, gray)]);
    let row = &bar[bar.len() / 2];
    assert_eq!(row[row.len() / 4], mark);
    // Its edge says where an empty one is.
    assert_ne!(bar[0][0], slider[0][0]);
    let (later, _) = samples(&ui);
    expect(later, &[slider, disabled, bar], "contrast, as if made now");
    ui.choose_contrast(false);
    // Windows may also take back the choice of dark applications with the theme.
    ui.choose_dark(true);
    expect(nodes, &dark, "dark after the theme");
}

#[test]
fn both_have_the_colours_of_a_contrast_theme_at_each_scale() {
    let ui = Ui::high_contrast();
    let (nodes, window) = samples(&ui);
    let [mark, text, gray] = [COLOR_HIGHLIGHT, COLOR_BTNTEXT, COLOR_GRAYTEXT].map(system);
    let look = || {
        let [slider, disabled, bar] = nodes.map(|node| ui.picture(node));
        let parts = [&slider, &disabled].map(channel_and_thumb);
        let seen = format!("{parts:?}; mark {mark:?}, text {text:?}, gray {gray:?}");
        assert_eq!(parts, [(text, mark), (gray, gray)], "{seen}");
        let row = &bar[bar.len() / 2];
        let (filled, empty) = (row[row.len() / 4], row[row.len() * 3 / 4]);
        assert_eq!(filled, mark, "{empty:?}, {seen}");
        assert!(apart(filled, empty) > 40, "{filled:?} and {empty:?}");
        (count_near(&slider, mark), count_near(&bar, mark))
    };
    let small = look();
    rescale(&ui, window, 192);
    ui.settle();
    let large = look();
    assert!(large.0 > 3 * small.0, "{small:?} {large:?}");
    assert!(large.1 > 3 * small.1, "{small:?} {large:?}");
}

#[test]
fn both_grow_with_the_scale_in_dark_mode() {
    let ui = Ui::dark();
    let (nodes, window) = samples(&ui);
    let thumb = || count_near(&ui.picture(nodes[1]), [0x5c; 3]);
    let small = thumb();
    rescale(&ui, window, 192);
    ui.settle();
    let large = thumb();
    assert!(small > 100 && large > 3 * small, "{small} {large}");
    let bar = ui.picture(nodes[2]);
    assert_eq!((bar.len(), bar[0].len()), (30, 400));
}
