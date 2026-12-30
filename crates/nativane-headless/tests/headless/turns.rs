//! What a turn and the sink's functions lay out, and how the headless backend
//! behaves as a platform.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::PropertyId::{Height, Padding, Text, Value, Visible, Width};
use nativane_core::{
    Action, ActionError, Application, CaptureError, EventKind, InputError, Insets, NodeId, Op,
    Poster, PropertyId, TurnError, WidgetKind,
};
use nativane_headless::HeadlessBackend;

use crate::support::{Sabotage, Ui, px, size, text};

/// A window of 200 x 100 with a column that holds a button.
fn form() -> (Ui, NodeId, NodeId, NodeId) {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let button = ui.add(column, WidgetKind::Button, &[text("ok")]);
    ui.run();
    (ui, window, column, button)
}

fn frames_sent(ui: &Ui) -> Vec<NodeId> {
    let batches = ui.tap.batches.take();
    let ops = batches.into_iter().flatten();
    ops.filter_map(|op| match op {
        Op::SetFrame { node, .. } => Some(node),
        _ => None,
    })
    .collect()
}

#[test]
fn only_changed_frames_are_sent() {
    let (ui, _, column, button) = form();
    let below = ui.add(column, WidgetKind::Label, &[text("below")]);
    ui.run();
    ui.tap.batches.take();
    ui.headless.change_fonts();
    ui.run();
    assert_eq!(frames_sent(&ui), []);

    ui.set(button, Text, "wider");
    ui.run();
    assert_eq!(frames_sent(&ui), [button]);

    ui.set(button, PropertyId::AccessibleLabel, "no size");
    ui.run();
    assert_eq!(frames_sent(&ui), []);
    assert_eq!(ui.frame(below), [0., 24., 40., 16.]);
}

#[test]
fn a_changed_text_is_measured_and_nothing_else() {
    let ui = Ui::new();
    let window = ui.window(400., 20_000.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let mut labels = Vec::new();
    for _ in 0..50 {
        let row = ui.add(column, WidgetKind::Row, &[]);
        for _ in 0..10 {
            labels.push(ui.add(row, WidgetKind::Label, &[text("abc")]));
        }
    }
    // In a window of its own, where nothing depends on the labels.
    let other = ui.window(400., 100.);
    let input = ui.add(other, WidgetKind::TextInput, &[]);
    ui.run();
    assert!(ui.tap.measured.take().len() >= 501);

    ui.set(labels[105], Text, "abcdefgh");
    ui.run();
    let measured = ui.tap.measured.take();
    assert!(!measured.is_empty());
    assert!(
        measured.iter().all(|node| *node == labels[105]),
        "{measured:?}"
    );

    // Neither what the application sets nor what the user types.
    ui.set(input, Value, "content");
    ui.set(input, PropertyId::Placeholder, "hint");
    ui.run();
    ui.app
        .perform(input, &Action::SetValue("typed".into()))
        .unwrap();
    ui.run();
    ui.set(column, Padding, Insets::uniform(0.).unwrap());
    ui.set(labels[0], Visible, false);
    ui.run();
    ui.set(labels[0], Visible, true);
    ui.run();
    assert_eq!(ui.tap.measured.take(), []);
}

/// Also those of other threads. Before, 500 of them were 500 layouts.
#[test]
fn a_text_that_posted_callbacks_change_is_measured_once_for_a_turn() {
    const CALLBACKS: usize = 500;
    let (ui, _, _, button) = form();
    ui.tap.measured.take();
    ui.set(button, Text, "longer");
    ui.app.run_turn().unwrap();
    let for_a_change = ui.tap.measured.take().len();
    for number in 0..CALLBACKS {
        let change = move |app: &Application| {
            app.set(button, Text, format!("longer {number}")).unwrap();
        };
        ui.app.poster().post(change).unwrap();
    }
    let mut turns = 0;
    while ui.app.is_turn_requested() {
        ui.app.run_turn().unwrap();
        turns += 1;
    }
    let measured = ui.tap.measured.take().len();
    assert!(
        measured <= turns * for_a_change,
        "{measured} in {turns} turns"
    );
    let last = ui.app.property(button, Text).unwrap();
    assert_eq!(last, format!("longer {}", CALLBACKS - 1).into());
    let width = 8. * format!("longer {}", CALLBACKS - 1).len() as f64;
    assert!(ui.size(button)[0] >= width);
}

#[test]
fn what_an_invisible_subtree_changed_is_laid_out_when_it_shows() {
    let (ui, _, column, button) = form();
    let row = ui.add(column, WidgetKind::Row, &[]);
    let inner = ui.add(row, WidgetKind::Column, &[]);
    let label = ui.add(inner, WidgetKind::Label, &[text("a")]);
    ui.run();
    ui.set(row, Visible, false);
    ui.run();
    ui.set(label, Text, "abc");
    ui.add(inner, WidgetKind::Label, &[text("abcde")]);
    ui.run();
    ui.set(row, Visible, true);
    ui.run();
    assert_eq!(ui.frame(row), [0., 24., 40., 32.]);
    assert_eq!(ui.size(label), [24., 16.]);
    assert_eq!(ui.size(button), [32., 24.]);
}

#[test]
fn what_is_hidden_is_not_measured_until_it_shows() {
    let (ui, _, column, _) = form();
    let hidden = (Visible, false.into());
    let label = ui.add(column, WidgetKind::Label, &[hidden.clone(), text("abc")]);
    let row = ui.add(column, WidgetKind::Row, std::slice::from_ref(&hidden));
    let below = ui.add(row, WidgetKind::Label, &[text("abcde")]);
    // A hidden window covers what it contains.
    let window = ui.app.create(WidgetKind::Window).unwrap();
    ui.set(window, Visible, false);
    let inside = ui.add(window, WidgetKind::Label, &[text("a")]);
    let unseen = [label, below, inside];
    let measured_unseen = || {
        let measured = ui.tap.measured.take();
        measured.into_iter().filter(|node| unseen.contains(node))
    };
    ui.run();
    assert_eq!(measured_unseen().next(), None);
    // Nor after a change of what is hidden, or of the fonts.
    ui.set(below, Text, "ab");
    ui.headless.change_fonts();
    ui.run();
    assert_eq!(measured_unseen().next(), None);

    ui.set(label, Visible, true);
    ui.set(row, Visible, true);
    ui.set(window, Visible, true);
    ui.run();
    assert_eq!(ui.frame(label), [0., 24., 24., 16.]);
    assert_eq!(ui.frame(row), [0., 40., 16., 16.]);
    assert_eq!(ui.size(below), [16., 16.]);
    assert_eq!(ui.size(window), [8., 16.]);
}

#[test]
fn moving_and_destroying_nodes_lays_out_both_places() {
    let (ui, _, column, button) = form();
    let row = ui.add(column, WidgetKind::Row, &[]);
    let label = ui.add(column, WidgetKind::Label, &[text("ab")]);
    ui.run();
    ui.app.insert(row, button, 0).unwrap();
    ui.run();
    assert_eq!(ui.frame(row), [0., 0., 32., 24.]);
    assert_eq!(ui.frame(label), [0., 24., 16., 16.]);
    ui.app.destroy(button).unwrap();
    ui.run();
    assert_eq!(ui.frame(label), [0., 0., 16., 16.]);
}

#[test]
fn resizing_outside_a_turn_applies_the_frames_at_once() {
    let (ui, window, column, _) = form();
    ui.tap.batches.take();
    ui.headless.resize(window, size(300., 150.)).unwrap();
    assert_eq!(ui.size(column), [300., 150.]);
    // The window's own size came from the backend and is not sent back.
    assert_eq!(frames_sent(&ui), [column]);
    ui.run();
    assert_eq!(frames_sent(&ui), []);
}

#[test]
fn resizing_during_a_turn_is_laid_out_by_the_turn() {
    let (ui, window, column, button) = form();
    let seen = Rc::new(RefCell::new(None));
    let (headless, log) = (ui.headless.clone(), Rc::clone(&seen));
    let handler = move |_: &nativane_core::Event| {
        headless.resize(window, size(300., 150.)).unwrap();
        *log.borrow_mut() = Some(headless.control(column).unwrap().frame.width);
    };
    ui.app
        .set_handler(button, EventKind::Click, handler)
        .unwrap();
    ui.run();
    ui.app.perform(button, &Action::Click).unwrap();
    ui.run();
    assert_eq!(*seen.borrow(), Some(200.), "nothing is applied inside");
    assert_eq!(ui.size(column), [300., 150.]);
}

#[test]
fn the_size_of_a_window_follows_the_platform_until_the_application_asks() {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    let label = ui.add(window, WidgetKind::Label, &[text("aaaa bbbb")]);
    ui.run();
    assert_eq!(ui.size(window), [72., 16.]);
    // The content changes, the window does not.
    ui.set(label, Text, "a");
    ui.run();
    assert_eq!(ui.size(window), [72., 16.]);
    ui.headless.resize(window, size(200., 90.)).unwrap();
    ui.run();
    ui.set(window, Width, px(120.));
    ui.run();
    assert_eq!(ui.size(window), [120., 90.]);
    ui.set(window, Height, px(30.));
    ui.run();
    assert_eq!(ui.size(window), [120., 30.]);
    // Back to the natural width.
    ui.set(window, Width, nativane_core::Length::AUTO);
    ui.run();
    assert_eq!(ui.size(window), [8., 30.]);
}

#[test]
fn a_window_does_not_get_smaller_than_its_content() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let label = ui.add(window, WidgetKind::Label, &[text("aaaa bbbb cccc")]);
    ui.run();
    let min = |ui: &Ui| ui.headless.control(window).unwrap().min_size;
    assert_eq!(min(&ui), size(32., 16.));
    // At the width of the longest word the text has three lines.
    ui.headless.resize(window, size(10., 10.)).unwrap();
    ui.run();
    assert_eq!(min(&ui), size(32., 48.));
    assert_eq!(ui.size(window), [32., 48.]);
    assert_eq!(ui.size(label), [32., 48.]);
    // Longer words make the window grow.
    ui.set(label, Text, "aaaaaaaa");
    ui.run();
    assert_eq!(ui.size(window), [64., 48.]);
}

#[test]
fn another_root_is_laid_out_in_the_size_the_backend_reports() {
    let ui = Ui::new();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    let label = ui.add(column, WidgetKind::Label, &[text("abc")]);
    ui.run();
    assert_eq!(ui.app.observe(column).unwrap(), None);
    ui.app.add_root(column).unwrap();
    ui.run();
    assert_eq!(ui.size(column), [24., 16.]);
    ui.headless.resize(column, size(90., 40.)).unwrap();
    ui.run();
    assert_eq!(ui.size(column), [90., 40.]);
    ui.set(column, Height, px(30.));
    ui.run();
    assert_eq!(ui.size(column), [90., 30.]);
    assert_eq!(ui.size(label), [24., 16.]);
    // Detached and a root again, it starts anew.
    ui.app.detach(column).unwrap();
    ui.app.add_root(column).unwrap();
    ui.run();
}

#[test]
fn invalidated_measurements_are_taken_again() {
    let (ui, _, column, button) = form();
    let label = ui.add(column, WidgetKind::Label, &[text("a")]);
    ui.run();
    ui.tap.measured.take();
    ui.tap.answer.set(Some((label, size(50., 40.))));
    ui.run();
    assert_eq!(ui.tap.measured.take(), []);
    ui.headless.change_fonts();
    ui.run();
    let measured = ui.tap.measured.take();
    assert!(measured.contains(&button) && measured.contains(&label));
    assert_eq!(ui.size(label), [50., 40.]);
}

#[test]
fn an_impossible_measurement_is_an_error_and_counts_as_zero() {
    for bad in [size(f64::NAN, 1.), size(1., f64::INFINITY), size(-1., 1.)] {
        let (ui, _, column, button) = form();
        let label = ui.app.create(WidgetKind::Label).unwrap();
        ui.tap.answer.set(Some((label, bad)));
        ui.app.append(column, label).unwrap();
        let result = ui.headless.run();
        assert!(
            matches!(result, Err(TurnError::InvalidSize { node, .. }) if node == label),
            "{result:?}"
        );
        ui.run();
        assert_eq!(ui.frame(label), [0., 24., 0., 0.]);
        assert_eq!(ui.size(button), [32., 24.]);
    }
    let (ui, window, _, _) = form();
    let result = ui.headless.resize(window, size(f64::NAN, 1.));
    assert!(matches!(result, Err(TurnError::InvalidSize { .. })));
}

/// The check of the other tests: a tap between the core and the backend
/// refuses a frame the backend has already, and a lost frame shows.
#[test]
fn a_repeated_or_forgotten_frame_is_noticed() {
    let (ui, _, _, button) = form();
    ui.tap.sabotage.set(Some(Sabotage::Repeat));
    ui.set(button, Text, "wider");
    let result = ui.headless.run();
    assert!(
        matches!(&result, Err(TurnError::Apply(error)) if error.to_string().starts_with("unchanged")),
        "{result:?}"
    );

    let (ui, _, _, button) = form();
    ui.tap.sabotage.set(Some(Sabotage::Forget(button)));
    ui.set(button, Text, "wider");
    ui.run();
    // Not the 56 of a layout from scratch.
    assert_eq!(ui.size(button), [32., 24.]);
}

#[test]
fn actions_change_the_controls_like_a_user() {
    let ui = Ui::new();
    let window = ui.window(300., 200.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let checkbox = ui.add(column, WidgetKind::Checkbox, &[]);
    let input = ui.add(column, WidgetKind::TextInput, &[]);
    let changes = Rc::new(RefCell::new(Vec::new()));
    for node in [checkbox, input] {
        let log = Rc::clone(&changes);
        let handler =
            move |event: &nativane_core::Event| log.borrow_mut().push(event.value.clone());
        ui.app
            .set_handler(node, EventKind::Change, handler)
            .unwrap();
    }
    ui.run();
    let state = |node| ui.headless.control(node).unwrap();

    ui.app.perform(checkbox, &Action::Toggle).unwrap();
    ui.run();
    ui.app
        .perform(input, &Action::SetValue("hi".into()))
        .unwrap();
    assert_eq!(state(input).value(Value), Some(&"hi".into()));
    ui.run();
    assert_eq!(*changes.borrow(), [Some(true.into()), Some("hi".into())]);
    assert_eq!(ui.app.property(input, Value), Ok("hi".into()));

    ui.app.perform(input, &Action::Focus).unwrap();
    assert!(state(input).focused);
    assert!(ui.app.observe(input).unwrap().unwrap().focused);
    ui.set(column, PropertyId::Enabled, false);
    ui.run();
    assert!(!state(input).focused && !state(input).enabled && state(input).visible);
    assert_eq!(
        ui.app.perform(input, &Action::Focus),
        Err(ActionError::Disabled)
    );

    ui.set(column, PropertyId::Enabled, true);
    ui.run();
    assert_eq!(
        ui.app.perform(column, &Action::Click),
        Err(ActionError::Unsupported)
    );
    assert_eq!(ui.app.capture(window), Err(CaptureError::Unsupported));
    ui.app.perform(window, &Action::Close).unwrap();
    ui.run();
    assert!(ui.app.is_finished());
}

#[test]
fn an_echo_of_a_careless_backend_is_refused() {
    let ui = Ui::new();
    let window = ui.window(300., 200.);
    let input = ui.add(window, WidgetKind::TextInput, &[]);
    ui.run();
    ui.set(input, Value, "filtered");
    ui.run();
    ui.headless.send_echoes(true);
    ui.set(input, Value, "echoed");
    let result = ui.headless.run();
    assert!(
        matches!(result, Err(TurnError::Input(InputError::Echo { .. }))),
        "{result:?}"
    );
}

#[test]
fn width_and_height_of_another_node_are_not_the_windows() {
    let (ui, window, _, button) = form();
    ui.set(button, Width, px(64.));
    ui.run();
    assert_eq!(ui.size(window), [200., 100.]);
    assert_eq!(ui.size(button), [64., 24.]);
}

/// What `auto` means is decided when the window gets its first frame.
#[test]
fn a_hidden_window_opens_with_the_size_of_what_it_shows_then() {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    ui.set(window, Visible, false);
    ui.run();
    let label = ui.add(window, WidgetKind::Label, &[text("aaaa bbbb")]);
    ui.run();
    ui.set(label, Text, "aaaa bbbb cccc");
    ui.run();
    assert_eq!(frames_sent(&ui), []);
    ui.set(window, Visible, true);
    ui.run();
    assert_eq!(ui.size(window), [112., 16.]);

    // Later the platform decides, and only a new request changes the size.
    ui.set(window, Visible, false);
    ui.set(label, Text, "aaaa");
    ui.run();
    ui.set(window, Visible, true);
    ui.run();
    assert_eq!(ui.size(window), [112., 16.]);
    ui.set(window, Visible, false);
    ui.set(window, Width, px(200.));
    ui.run();
    ui.set(window, Width, nativane_core::Length::AUTO);
    ui.run();
    ui.set(label, Text, "aaaaaa");
    ui.set(window, Visible, true);
    ui.run();
    assert_eq!(ui.size(window), [48., 16.]);
}

/// Only the first frame says what `auto` means: a size the backend reports
/// before it, for a hidden window say, is not one the user chose.
#[test]
fn a_size_reported_for_a_window_before_its_first_frame_is_ignored() {
    // The second one is the size the window opens with anyway.
    for reported in [size(600., 400.), size(32., 16.)] {
        let ui = Ui::new();
        let window = ui.app.create(WidgetKind::Window).unwrap();
        ui.set(window, Visible, false);
        ui.add(window, WidgetKind::Label, &[text("aaaa")]);
        ui.run();
        ui.headless.resize(window, reported).unwrap();
        ui.run();
        assert_eq!(frames_sent(&ui), []);
        ui.set(window, Visible, true);
        ui.run();
        assert_eq!(frames_sent(&ui)[0], window);
        assert_eq!(ui.size(window), [32., 16.]);
    }
}

/// Every root gets a first frame, also one of the size it has already.
#[test]
fn a_size_reported_before_add_root_is_used() {
    for own in [None, Some(40.)] {
        for reported in [size(24., 16.), size(90., 40.)] {
            let ui = Ui::new();
            let column = ui.app.create(WidgetKind::Column).unwrap();
            ui.add(column, WidgetKind::Label, &[text("abc")]);
            if let Some(width) = own {
                ui.set(column, Width, px(width));
            }
            ui.run();
            ui.headless.resize(column, reported).unwrap();
            ui.run();
            assert_eq!(frames_sent(&ui), []);
            ui.app.add_root(column).unwrap();
            ui.run();
            assert_eq!(frames_sent(&ui)[0], column);
            let expected = [own.unwrap_or(reported.width), reported.height];
            assert_eq!(ui.size(column), expected);
            let observed = ui.app.observe(column).unwrap().unwrap();
            assert_eq!(observed.frame.height, reported.height);
        }
    }
}

/// A host may know the size of its area before the first turn.
#[test]
fn a_size_reported_before_the_control_exists_is_used() {
    let (mut handle, mut resize) = (None, None);
    let app = Application::new(|sink| {
        resize = Some(sink.clone());
        let (backend, headless) = HeadlessBackend::new(sink);
        handle = Some(headless);
        Ok(backend)
    })
    .unwrap();
    let headless = handle.unwrap();
    let column = app.create(WidgetKind::Column).unwrap();
    resize.unwrap().resize(column, size(90., 40.)).unwrap();
    app.add_root(column).unwrap();
    headless.run().unwrap();
    let frame = headless.control(column).unwrap().frame;
    assert_eq!([frame.width, frame.height], [90., 40.]);
}

#[test]
fn a_child_that_becomes_a_root_gets_a_first_frame() {
    let (ui, _, column, _) = form();
    let row = ui.add(column, WidgetKind::Row, &[]);
    ui.add(row, WidgetKind::Label, &[text("abc")]);
    ui.run();
    ui.tap.batches.take();
    ui.app.detach(row).unwrap();
    ui.app.add_root(row).unwrap();
    ui.run();
    assert_eq!(frames_sent(&ui)[0], row);
    assert_eq!(ui.frame(row), [0., 0., 24., 16.]);
}

/// The smallest width is the CSS `min-content`, in which an item that does not
/// shrink may still overflow.
#[test]
fn the_minimum_size_is_the_min_content_size() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let row = ui.add(window, WidgetKind::Row, &[]);
    let rigid = [text("aaaa bbbb"), (PropertyId::Shrink, 0.0.into())];
    let label = ui.add(row, WidgetKind::Label, &rigid);
    ui.run();
    ui.headless.resize(window, size(10., 100.)).unwrap();
    ui.run();
    let state = ui.headless.control(window).unwrap();
    assert_eq!(state.min_size, size(32., 16.));
    assert_eq!(ui.size(window), [32., 100.]);
    assert_eq!(ui.size(label), [72., 16.]);
}

#[test]
fn the_loop_waits_for_requests_and_ends_with_the_last_window() {
    let (app, headless) = nativane_headless::application().unwrap();
    let window = app.create(WidgetKind::Window).unwrap();
    let poster = app.poster();
    let other = std::thread::spawn(move || {
        poster.post(|_| {}).unwrap();
        poster.post(move |app| app.close(window).unwrap()).unwrap();
    });
    headless.run_until_finished().unwrap();
    other.join().unwrap();
    assert!(app.is_finished());
}

/// There may be more of it than turns that a test waits for.
#[test]
fn everything_that_was_posted_runs_however_long_it_takes() {
    const CALLBACKS: usize = 120;
    let (app, headless) = nativane_headless::application().unwrap();
    let (sender, runs) = std::sync::mpsc::channel();
    for number in 0..CALLBACKS {
        let sender = sender.clone();
        let slow = move |_: &Application| {
            let start = std::time::Instant::now();
            while start.elapsed() < nativane_core::POST_BUDGET {
                std::hint::spin_loop();
            }
            sender.send(number).unwrap();
        };
        app.poster().post(slow).unwrap();
    }
    headless.run().unwrap();
    assert!(runs.try_iter().eq(0..CALLBACKS));
}

/// There is always one of them left when the time of the turn is over.
#[test]
fn callbacks_that_post_themselves_for_ever_end_the_run() {
    fn again(app: &Application) {
        let start = std::time::Instant::now();
        while start.elapsed() < nativane_core::POST_BUDGET {
            std::hint::spin_loop();
        }
        // Ends the test if nothing else does.
        assert!(COUNT.fetch_add(1, Ordering::Relaxed) < 1000, "no end");
        app.poster().post(again).unwrap();
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let (app, headless) = nativane_headless::application().unwrap();
    for _ in 0..2 {
        app.poster().post(again).unwrap();
    }
    assert_eq!(headless.run(), Err(TurnError::Unsettled));
}

/// Whoever asks for a turn in every turn is no reason to stop, nor to miss the
/// end.
#[test]
fn the_loop_goes_on_for_as_long_as_turns_are_requested() {
    /// A callback that posts itself for ever, and closes the window at 1000.
    fn post(poster: Poster, window: NodeId, count: usize) {
        let next = poster.clone();
        let callback = move |app: &Application| {
            if count == 1000 {
                app.close(window).unwrap();
            }
            post(next, window, count + 1);
        };
        let _ = poster.post(callback);
    }
    let (app, headless) = nativane_headless::application().unwrap();
    let window = app.create(WidgetKind::Window).unwrap();
    post(app.poster(), window, 0);
    // This one has to come to an end.
    assert_eq!(headless.run(), Err(TurnError::Unsettled));
    assert_eq!(headless.run_until_finished(), Ok(()));
    assert!(app.is_finished());
}

#[test]
fn the_core_tells_the_frames_it_has_computed() {
    let (ui, window, column, button) = form();
    let label = ui.app.create(WidgetKind::Label).unwrap();
    ui.app.append(column, label).unwrap();
    assert_eq!(ui.app.computed_frame(label), Ok(None));
    ui.run();
    for node in [window, column, button, label] {
        let frame = ui.headless.control(node).unwrap().frame;
        assert_eq!(ui.app.computed_frame(node), Ok(Some(frame)));
    }
    ui.app.destroy(label).unwrap();
    assert!(ui.app.computed_frame(label).is_err());
}

/// A TextInput has one line: the core removes CR and LF, whoever sets the
/// value, and sends the control what it has stored.
#[test]
fn a_text_input_holds_no_line_breaks() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let input = ui.add(
        window,
        WidgetKind::TextInput,
        &[
            (Value, "a\r\nb".into()),
            (PropertyId::Placeholder, "c\nd\r".into()),
        ],
    );
    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&changes);
    let handler = move |event: &nativane_core::Event| seen.borrow_mut().push(event.value.clone());
    ui.app
        .set_handler(input, EventKind::Change, handler)
        .unwrap();
    ui.run();
    // What the core has and what the control shows.
    let both = |property| {
        let control = ui.headless.control(input).unwrap();
        let core = ui.app.property(input, property).unwrap();
        (core, control.value(property).cloned().unwrap())
    };
    let is = |text: &str| (text.into(), text.into());
    assert_eq!(both(Value), is("ab"));
    assert_eq!(both(PropertyId::Placeholder), is("cd"));

    let enter = |typed: &str| {
        let action = Action::SetValue(typed.into());
        ui.app.perform(input, &action).unwrap();
        ui.run();
        changes.take()
    };
    assert_eq!(enter("e\nf"), [Some("ef".into())]);
    assert_eq!(both(Value), is("ef"));
    // Nothing but line breaks added: no change, and the control loses them.
    assert_eq!(enter("e\r\nf\n"), []);
    assert_eq!(both(Value), is("ef"));
}
