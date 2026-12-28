//! ScrollViews: their layout, calculated by hand, and what is in view. The bar
//! takes 12, a character is 8 wide, a line 16 high.

use nativane_core::PropertyId::{
    AlignSelf as Own, Axis, Grow, Height, MaxHeight, MaxWidth, MinHeight, Padding, Shrink, Visible,
    Width,
};
use nativane_core::{
    Action, ActionError, Align, AlignSelf, CaptureError, Insets, NodeId, PropertyId, ScrollAxis,
    UsageError, Value, WidgetKind,
};

use crate::support::{Ui, length, number, px, size, text};

fn stretch() -> (PropertyId, Value) {
    (PropertyId::Align, Align::Stretch.into())
}

fn sideways() -> (PropertyId, Value) {
    (Axis, ScrollAxis::Horizontal.into())
}

/// A column with this many lines, each 32 x 16.
fn lines(ui: &Ui, parent: NodeId, count: usize) -> (NodeId, Vec<NodeId>) {
    let column = ui.add(parent, WidgetKind::Column, &[]);
    let labels = (0..count).map(|_| ui.add(column, WidgetKind::Label, &[text("abcd")]));
    (column, labels.collect())
}

/// Where the node is in the window.
fn shown_at(ui: &Ui, node: NodeId) -> (f64, f64) {
    let frame = ui.app.observe(node).unwrap().unwrap().window_frame;
    (frame.x, frame.y)
}

#[test]
fn the_content_fills_the_view_and_may_be_larger_on_the_axis() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let (column, labels) = lines(&ui, view, 3);
    ui.run();
    // Across, all but the bar; along, all that the content leaves.
    assert_eq!(ui.frame(view), [0., 0., 200., 100.]);
    assert_eq!(ui.frame(column), [0., 0., 188., 100.]);
    for _ in 0..7 {
        ui.add(column, WidgetKind::Label, &[text("abcd")]);
    }
    ui.run();
    assert_eq!(ui.frame(view), [0., 0., 200., 100.]);
    assert_eq!(ui.frame(column), [0., 0., 188., 160.]);
    assert_eq!(ui.frame(labels[2]), [0., 32., 32., 16.]);

    // Sideways it is the other way round, and nothing can be lower than what it
    // needs across.
    ui.set(view, Axis, ScrollAxis::Horizontal);
    ui.set(column, Width, px(300.));
    ui.run();
    assert_eq!(ui.frame(window), [0., 0., 200., 172.]);
    assert_eq!(ui.frame(column), [0., 0., 300., 160.]);
    ui.set(column, Width, nativane_core::Length::AUTO);
    ui.run();
    assert_eq!(ui.frame(column), [0., 0., 200., 160.]);
}

#[test]
fn what_grows_in_the_content_takes_what_is_left_of_the_view() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let (column, labels) = lines(&ui, view, 2);
    ui.set(labels[0], Grow, 1.);
    ui.run();
    assert_eq!(ui.frame(labels[0]), [0., 0., 32., 84.]);
    assert_eq!(ui.frame(labels[1]), [0., 84., 32., 16.]);
    // Neither these nor its place in the ScrollView make it smaller.
    ui.set(column, Shrink, 5.);
    ui.set(column, Own, AlignSelf::End);
    ui.run();
    assert_eq!(ui.frame(column), [0., 0., 188., 100.]);
    // Its size and limits do.
    ui.set(column, MaxHeight, px(50.));
    ui.set(column, MaxWidth, px(40.));
    ui.run();
    assert_eq!(ui.frame(column), [0., 0., 40., 50.]);
}

#[test]
fn a_text_in_it_wraps_at_the_width_of_the_view() {
    let ui = Ui::new();
    let window = ui.window(92., 100.);
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let label = ui.add(view, WidgetKind::Label, &[text("aaaa bbbb cccc")]);
    ui.run();
    // 80 are left beside the bar: "aaaa bbbb" is 72.
    assert_eq!(ui.frame(label), [0., 0., 80., 100.]);
    ui.set(view, Axis, ScrollAxis::Horizontal);
    ui.run();
    // On the axis nothing limits it.
    assert_eq!(ui.frame(label), [0., 0., 112., 88.]);
}

#[test]
fn a_view_is_as_large_as_its_content_and_gives_way() {
    let ui = Ui::new();
    let window = ui.window(200., 200.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let view = ui.add(column, WidgetKind::ScrollView, &[]);
    let button = ui.add(column, WidgetKind::Button, &[text("ok")]);
    let (_, labels) = lines(&ui, view, 5);
    ui.run();
    assert_eq!(ui.frame(view), [0., 0., 44., 80.]);
    assert_eq!(ui.frame(button), [0., 80., 32., 24.]);
    for _ in 0..20 {
        ui.add(
            ui.app.parent(labels[0]).unwrap().unwrap(),
            WidgetKind::Label,
            &[text("abcd")],
        );
    }
    ui.run();
    assert_eq!(ui.frame(view), [0., 0., 44., 176.]);
    assert_eq!(ui.frame(button), [0., 176., 32., 24.]);
}

/// Without a word about it by the application, a ScrollView scrolls however deep
/// it is in Columns and Rows, and does not make the window larger.
#[test]
fn the_containers_around_a_view_give_way_with_it() {
    let ui = Ui::new();
    let window = ui.window(300., 200.);
    let column = ui.add(window, WidgetKind::Column, &[stretch()]);
    ui.add(column, WidgetKind::Label, &[text("top")]);
    let row = ui.add(column, WidgetKind::Row, &[number(Grow, 1.), stretch()]);
    ui.add(row, WidgetKind::Label, &[text("side")]);
    let inner = ui.add(row, WidgetKind::Column, &[number(Grow, 1.), stretch()]);
    let view = ui.add(inner, WidgetKind::ScrollView, &[number(Grow, 1.)]);
    let button = ui.add(inner, WidgetKind::Button, &[text("ok")]);
    lines(&ui, view, 100);
    ui.run();
    assert_eq!(ui.frame(window), [0., 0., 300., 200.]);
    assert_eq!(ui.frame(row), [0., 16., 300., 184.]);
    assert_eq!(ui.frame(view), [0., 0., 268., 160.]);
    assert_eq!(ui.frame(button), [0., 160., 268., 24.]);
    // The label, and the button in the row: the view can be flat.
    assert_eq!(
        ui.headless.control(window).unwrap().min_size,
        size(32. + 44., 16. + 24.)
    );

    ui.set(view, MinHeight, px(50.));
    ui.run();
    assert_eq!(
        ui.headless.control(window).unwrap().min_size,
        size(76., 90.)
    );
    // At the smallest size nothing sticks out.
    ui.headless.resize(window, size(76., 10.)).unwrap();
    ui.run();
    assert_eq!(ui.frame(window), [0., 0., 76., 90.]);
    assert_eq!(ui.frame(view), [0., 0., 44., 50.]);
    assert_eq!(ui.frame(button), [0., 50., 44., 24.]);

    // One that cannot give way counts with all of its content.
    ui.set(view, Shrink, 0.);
    ui.run();
    assert_eq!(
        ui.headless.control(window).unwrap().min_size,
        size(76., 16. + 1600. + 24.)
    );
    ui.set(view, Visible, false);
    ui.run();
    assert_eq!(
        ui.headless.control(window).unwrap().min_size,
        size(64., 40.)
    );
}

#[test]
fn a_horizontal_view_can_be_narrower_than_its_content() {
    let ui = Ui::new();
    let window = ui.window(100., 100.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let view = ui.add(column, WidgetKind::ScrollView, &[sideways()]);
    let row = ui.add(view, WidgetKind::Row, &[]);
    for _ in 0..10 {
        ui.add(row, WidgetKind::Button, &[text("ok")]);
    }
    ui.run();
    assert_eq!(ui.frame(view), [0., 0., 100., 36.]);
    assert_eq!(ui.frame(row), [0., 0., 320., 24.]);
    assert_eq!(ui.headless.control(window).unwrap().min_size, size(0., 36.));
}

#[test]
fn the_position_goes_as_far_as_the_content_and_stays() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let (column, labels) = lines(&ui, view, 20);
    ui.run();
    let position = || ui.headless.control(view).unwrap().scrolled;
    ui.headless.scroll(view, 1000.);
    assert_eq!(position(), 220.);
    // The frame does not change by scrolling.
    assert_eq!(ui.frame(labels[19]), [0., 304., 32., 16.]);
    assert_eq!(shown_at(&ui, labels[19]), (0., 84.));
    assert_eq!(shown_at(&ui, column), (0., -220.));
    assert!(ui.app.is_out_of_view(labels[0]).unwrap());
    assert!(!ui.app.is_out_of_view(labels[19]).unwrap());
    assert!(!ui.app.is_out_of_view(view).unwrap());

    for label in &labels[10..] {
        ui.app.destroy(*label).unwrap();
    }
    ui.run();
    assert_eq!(position(), 60.);
    ui.add(column, WidgetKind::Label, &[text("abcd")]);
    ui.run();
    assert_eq!(position(), 60.);
    // On the other axis it begins anew.
    ui.set(view, Axis, ScrollAxis::Horizontal);
    ui.set(column, Width, px(900.));
    ui.run();
    assert_eq!(position(), 0.);
}

#[test]
fn a_node_is_scrolled_into_view_at_the_end_of_the_turn() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let (column, labels) = lines(&ui, view, 20);
    // Before the first turn, and the last call counts.
    ui.app.scroll_into_view(labels[2]).unwrap();
    ui.app.scroll_into_view(labels[10]).unwrap();
    ui.run();
    let position = || ui.headless.control(view).unwrap().scrolled;
    assert_eq!(position(), 11. * 16. - 100.);
    ui.app.scroll_into_view(labels[8]).unwrap();
    ui.run();
    assert_eq!(position(), 76.);
    ui.app.scroll_into_view(labels[1]).unwrap();
    ui.run();
    assert_eq!(position(), 16.);

    // One that is as new as the call, and one that is disabled.
    let last = ui.add(column, WidgetKind::Button, &[text("ok")]);
    ui.set(last, PropertyId::Enabled, false);
    ui.app.scroll_into_view(last).unwrap();
    ui.run();
    assert_eq!(position(), 20. * 16. + 24. - 100.);

    // Nothing to do for these, which is no error.
    ui.app.scroll_into_view(view).unwrap();
    ui.set(labels[0], Visible, false);
    ui.app.scroll_into_view(labels[0]).unwrap();
    ui.run();
    assert_eq!(position(), 228.);
    ui.app.scroll_into_view(labels[1]).unwrap();
    ui.app.destroy(labels[1]).unwrap();
    ui.run();
    assert_eq!(
        ui.app.scroll_into_view(window),
        Err(UsageError::AlwaysRoot(WidgetKind::Window))
    );
}

#[test]
fn the_focus_comes_first_and_each_view_shows_its_last_node() {
    let ui = Ui::new();
    let window = ui.window(200., 200.);
    let row = ui.add(window, WidgetKind::Row, &[stretch()]);
    let views = [(); 2].map(|()| ui.add(row, WidgetKind::ScrollView, &[]));
    let [first, second] = views.map(|view| lines(&ui, view, 50));
    let input = ui.add(first.0, WidgetKind::Button, &[text("ok")]);
    let positions = || views.map(|view| ui.headless.control(view).unwrap().scrolled);
    ui.app.scroll_into_view(second.1[49]).unwrap();
    ui.app.focus(input).unwrap();
    ui.run();
    assert_eq!(positions(), [624., 600.]);
    assert!(ui.headless.control(input).unwrap().focused);

    ui.app.scroll_into_view(first.1[0]).unwrap();
    ui.app.focus(input).unwrap();
    ui.run();
    assert_eq!(positions(), [0., 600.]);
}

#[test]
fn nested_views_scroll_together() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let outer = ui.add(window, WidgetKind::ScrollView, &[]);
    let column = ui.add(outer, WidgetKind::Column, &[]);
    ui.add(column, WidgetKind::Label, &[length(Height, 300.)]);
    let set = [length(Height, 60.), length(Width, 150.), sideways()];
    let inner = ui.add(column, WidgetKind::ScrollView, &set);
    let row = ui.add(inner, WidgetKind::Row, &[]);
    let buttons: Vec<_> = (0..20)
        .map(|_| ui.add(row, WidgetKind::Button, &[text("ok")]))
        .collect();
    ui.run();
    assert!(ui.app.is_out_of_view(inner).unwrap());
    assert!(ui.app.is_out_of_view(buttons[0]).unwrap());
    ui.app.scroll_into_view(buttons[9]).unwrap();
    ui.run();
    let position = |view| ui.headless.control(view).unwrap().scrolled;
    assert_eq!((position(inner), position(outer)), (320. - 150., 224.));
    assert!(!ui.app.is_out_of_view(buttons[9]).unwrap());
    assert!(ui.app.is_out_of_view(buttons[0]).unwrap());
    assert_eq!(shown_at(&ui, buttons[9]), (118., 76.));
}

#[test]
fn an_action_scrolls_to_its_node_first() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let (column, labels) = lines(&ui, view, 20);
    let button = ui.add(column, WidgetKind::Button, &[text("ok")]);
    ui.run();
    let position = || ui.headless.control(view).unwrap().scrolled;
    ui.app.perform(button, &Action::Click).unwrap();
    assert_eq!(position(), 244.);
    ui.app.perform(labels[0], &Action::ScrollTo).unwrap();
    assert_eq!(position(), 0.);
    // What cannot be done does not move anything.
    ui.set(button, PropertyId::Enabled, false);
    ui.run();
    let refused = ui.app.perform(button, &Action::Click);
    assert_eq!((refused, position()), (Err(ActionError::Disabled), 0.));
    assert_eq!(
        ui.app.perform(view, &Action::ScrollTo),
        Err(ActionError::Unsupported)
    );
    assert!(matches!(
        ui.app.capture(button),
        Err(CaptureError::Failed(_))
    ));
    assert_eq!(ui.app.capture(view), Err(CaptureError::Unsupported));
}

#[test]
fn the_padding_of_the_content_scrolls_with_it() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let (column, labels) = lines(&ui, view, 20);
    ui.set(column, Padding, Insets::uniform(10.).unwrap());
    ui.headless.change_fonts();
    ui.run();
    assert_eq!(ui.frame(column), [0., 0., 188., 340.]);
    ui.app.scroll_into_view(labels[19]).unwrap();
    ui.run();
    assert_eq!(ui.headless.control(view).unwrap().scrolled, 230.);
}
