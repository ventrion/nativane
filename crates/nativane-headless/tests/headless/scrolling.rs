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

/// Also without `grow`, a ScrollView scrolls however deep it is in Columns and
/// Rows, and does not make the window larger.
#[test]
fn the_containers_around_a_view_give_way_with_it() {
    let ui = Ui::new();
    let window = ui.window(300., 200.);
    let column = ui.add(window, WidgetKind::Column, &[stretch()]);
    ui.add(column, WidgetKind::Label, &[text("top")]);
    let row = ui.add(column, WidgetKind::Row, &[number(Grow, 1.), stretch()]);
    ui.add(row, WidgetKind::Label, &[text("side")]);
    let inner = ui.add(row, WidgetKind::Column, &[number(Grow, 1.), stretch()]);
    let view = ui.add(inner, WidgetKind::ScrollView, &[]);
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

/// Two panels in one Column, of which one has much more to show: each keeps its
/// title and its button, and the views share what is left.
#[test]
fn views_that_grow_share_the_room_whatever_is_in_them() {
    let ui = Ui::new();
    let window = ui.window(640., 480.);
    let column = ui.add(window, WidgetKind::Column, &[stretch()]);
    ui.add(column, WidgetKind::Button, &[text("toolbar")]);
    let panel = |lines_in_it| {
        let panel = ui.add(column, WidgetKind::Column, &[number(Grow, 1.), stretch()]);
        ui.add(panel, WidgetKind::Label, &[text("title")]);
        let view = ui.add(panel, WidgetKind::ScrollView, &[number(Grow, 1.)]);
        let (content, _) = lines(&ui, view, lines_in_it);
        (panel, view, content)
    };
    let (top, top_view, content) = panel(200);
    let (log, log_view, _) = panel(5);
    let button = ui.add(log, WidgetKind::Button, &[text("clear")]);
    let status = ui.add(column, WidgetKind::Label, &[text("status")]);
    ui.run();
    // 24 + 16 for the ends, 16 + 100 and 16 + 100 + 24 for the panels: 184 are left.
    let check = || {
        assert_eq!(ui.frame(window), [0., 0., 640., 480.]);
        assert_eq!(ui.frame(top), [0., 24., 640., 208.]);
        assert_eq!(ui.frame(log), [0., 232., 640., 232.]);
        assert_eq!(ui.frame(top_view), [0., 16., 640., 192.]);
        assert_eq!(ui.frame(log_view), [0., 16., 640., 192.]);
        assert_eq!(ui.frame(button), [0., 208., 640., 24.]);
        assert_eq!(ui.frame(status), [0., 464., 640., 16.]);
        let min = ui.headless.control(window).unwrap().min_size;
        assert_eq!(min.height, 296.);
    };
    check();
    ui.set(content, Height, px(4_000_000.));
    ui.run();
    check();

    // At the smallest height nothing sticks out, and there is something to see.
    ui.headless.resize(window, size(640., 10.)).unwrap();
    ui.run();
    assert_eq!(ui.frame(window), [0., 0., 640., 296.]);
    assert_eq!(ui.frame(top_view), [0., 16., 640., 100.]);
    assert_eq!(ui.frame(log_view), [0., 16., 640., 100.]);
    assert_eq!(ui.frame(status), [0., 280., 640., 16.]);
}

/// Between a toolbar and buttons, a view takes what is left with `grow`, and
/// without it what it needs of that.
#[test]
fn a_view_between_others_takes_what_they_leave() {
    let ui = Ui::new();
    let window = ui.window(200., 300.);
    let column = ui.add(window, WidgetKind::Column, &[stretch()]);
    ui.add(column, WidgetKind::Button, &[text("toolbar")]);
    let view = ui.add(column, WidgetKind::ScrollView, &[]);
    let buttons = ui.add(column, WidgetKind::Button, &[text("ok")]);
    let (content, _) = lines(&ui, view, 2);
    let least = || ui.headless.control(window).unwrap().min_size.height;

    ui.run();
    assert_eq!(ui.frame(view), [0., 24., 200., 32.]);
    assert_eq!(ui.frame(buttons), [0., 56., 200., 24.]);
    assert_eq!(least(), 48.);
    ui.set(view, Grow, 1.);
    ui.run();
    assert_eq!(ui.frame(view), [0., 24., 200., 252.]);
    assert_eq!(least(), 148.);
    ui.set(content, Height, px(5000.));
    ui.run();
    assert_eq!(ui.frame(view), [0., 24., 200., 252.]);
    assert_eq!(ui.frame(buttons), [0., 276., 200., 24.]);
    assert_eq!(least(), 148.);
    ui.set(view, Grow, 0.);
    ui.run();
    assert_eq!(ui.frame(view), [0., 24., 200., 252.]);
    assert_eq!(least(), 48.);

    // Its own height and limits come first, and it still gets lower than that
    // in a container that is.
    ui.set(view, Grow, 1.);
    ui.set(view, MinHeight, px(130.));
    ui.run();
    assert_eq!(least(), 178.);
    ui.set(view, MinHeight, nativane_core::Length::AUTO);
    ui.set(view, Height, px(40.));
    ui.run();
    assert_eq!(least(), 88.);
    ui.set(view, Height, nativane_core::Length::AUTO);
    ui.set(column, Height, px(60.));
    ui.run();
    assert_eq!(ui.frame(view), [0., 24., 200., 12.]);
}

/// In a Row, `grow` is about the width, and `stretch` makes a view as high as the
/// Row. How much is in it says nothing about how high that is.
#[test]
fn views_in_a_row_are_as_high_as_the_row() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let column = ui.add(window, WidgetKind::Column, &[stretch()]);
    let row = ui.add(column, WidgetKind::Row, &[number(Grow, 1.), stretch()]);
    let side = ui.add(row, WidgetKind::Column, &[]);
    ui.add(side, WidgetKind::Label, &[text("side")]);
    let view = ui.add(row, WidgetKind::ScrollView, &[number(Grow, 1.)]);
    lines(&ui, view, 100);
    let status = ui.add(column, WidgetKind::Label, &[text("status")]);
    let least = || ui.headless.control(window).unwrap().min_size.height;
    ui.run();
    assert_eq!(ui.frame(row), [0., 0., 400., 284.]);
    assert_eq!(ui.frame(view), [32., 0., 368., 284.]);
    assert_eq!(ui.frame(status), [0., 284., 400., 16.]);
    assert_eq!(least(), 116.);

    // Two next to each other, and the same below them.
    let other = ui.add(row, WidgetKind::ScrollView, &[number(Grow, 1.)]);
    lines(&ui, other, 3);
    let below = ui.add(column, WidgetKind::Row, &[number(Grow, 1.), stretch()]);
    let third = ui.add(below, WidgetKind::ScrollView, &[number(Grow, 1.)]);
    lines(&ui, third, 1);
    ui.run();
    assert_eq!(ui.frame(view), [32., 0., 184., 142.]);
    assert_eq!(ui.frame(other), [216., 0., 184., 142.]);
    assert_eq!(ui.frame(third), [0., 0., 400., 142.]);
    assert_eq!(least(), 216.);

    // Without `stretch` it does not take the height of the Row, and is as high as
    // its content like any other child.
    ui.set(third, Own, AlignSelf::Start);
    ui.run();
    assert_eq!(ui.frame(third), [0., 0., 400., 16.]);
    ui.set(third, Own, AlignSelf::Auto);
    ui.set(below, PropertyId::Align, Align::Start);
    ui.run();
    assert_eq!(ui.frame(third), [0., 0., 400., 16.]);
    ui.set(below, PropertyId::Align, Align::Stretch);
    ui.run();
    assert_eq!(ui.frame(third), [0., 0., 400., 142.]);
}

/// A view at the side has a width and no `grow`, which would be about that. As it
/// fills the height of the Row, its content does not count either.
#[test]
fn a_view_at_the_side_of_a_row_does_not_push_the_next_row_away() {
    let ui = Ui::new();
    let window = ui.window(640., 480.);
    let column = ui.add(window, WidgetKind::Column, &[stretch()]);
    ui.add(column, WidgetKind::Button, &[text("toolbar")]);
    let panel = |lines_at_the_side| {
        let row = ui.add(column, WidgetKind::Row, &[number(Grow, 1.), stretch()]);
        let side = ui.add(row, WidgetKind::ScrollView, &[length(Width, 200.)]);
        lines(&ui, side, lines_at_the_side);
        let main = ui.add(row, WidgetKind::Column, &[number(Grow, 1.), stretch()]);
        ui.add(main, WidgetKind::Label, &[text("title")]);
        let view = ui.add(main, WidgetKind::ScrollView, &[number(Grow, 1.)]);
        lines(&ui, view, 50);
        let button = ui.add(main, WidgetKind::Button, &[text("ok")]);
        (row, side, view, button)
    };
    let panels = [panel(200), panel(5)];
    let status = ui.add(column, WidgetKind::Label, &[text("status")]);
    ui.run();
    for (index, (row, side, view, button)) in panels.into_iter().enumerate() {
        let top = 24. + 220. * index as f64;
        assert_eq!(ui.frame(row), [0., top, 640., 220.]);
        assert_eq!(ui.frame(side), [0., 0., 200., 220.]);
        assert_eq!(ui.frame(view), [0., 16., 440., 180.]);
        assert_eq!(ui.frame(button), [0., 196., 440., 24.]);
    }
    assert_eq!(ui.frame(status), [0., 464., 640., 16.]);
    let min = ui.headless.control(window).unwrap().min_size;
    assert_eq!(min.height, 24. + 2. * 140. + 16.);
}

/// Across the direction of its container `stretch` decides, from the container or
/// the view, and also when it changes.
#[test]
fn a_view_that_is_stretched_on_its_axis_is_not_measured_by_its_content() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let outer = ui.add(window, WidgetKind::Column, &[]);
    let container = ui.add(outer, WidgetKind::Column, &[]);
    let view = ui.add(container, WidgetKind::ScrollView, &[sideways()]);
    let content = [length(Width, 5000.), length(Height, 50.)];
    let content = ui.add(view, WidgetKind::Column, &content);
    let min = || ui.headless.control(window).unwrap().min_size;
    let check = |frame: [f64; 4], least: [f64; 2]| {
        ui.run();
        assert_eq!(ui.frame(view), frame);
        assert_eq!(min(), size(least[0], least[1]));
    };
    let wide = ([0., 0., 400., 62.], [0., 62.]);
    let fixed = ([0., 0., 100., 62.], [100., 62.]);
    check(wide.0, wide.1);
    ui.set(container, PropertyId::Align, Align::Stretch);
    check(fixed.0, fixed.1);
    ui.set(view, Own, AlignSelf::Start);
    check(wide.0, wide.1);
    ui.set(container, PropertyId::Align, Align::Start);
    ui.set(view, Own, AlignSelf::Stretch);
    check(fixed.0, fixed.1);
    // Its width is not what `grow` is about here.
    ui.set(view, Own, AlignSelf::Auto);
    ui.set(view, Grow, 1.);
    check(wide.0, wide.1);
    // It fills a container that is wider, and its own width comes first.
    ui.set(container, PropertyId::Align, Align::Stretch);
    ui.set(container, Own, AlignSelf::Stretch);
    check([0., 0., 400., 62.], [100., 62.]);
    ui.set(view, Width, px(250.));
    check([0., 0., 250., 62.], [250., 62.]);

    // The same in a Row, for the height.
    ui.set(view, Width, nativane_core::Length::AUTO);
    ui.app.detach(view).unwrap();
    let row = ui.add(outer, WidgetKind::Row, &[]);
    ui.app.append(row, view).unwrap();
    ui.app.destroy(container).unwrap();
    ui.set(view, Axis, ScrollAxis::Vertical);
    ui.set(content, Width, px(50.));
    ui.set(content, Height, px(170.));
    check([0., 0., 62., 170.], [62., 170.]);
    ui.set(row, PropertyId::Align, Align::Stretch);
    check([0., 0., 62., 100.], [62., 100.]);
    ui.set(view, Own, AlignSelf::End);
    check([0., 0., 62., 170.], [62., 170.]);
}

/// The same sideways, where `grow` is about the axis of the view only in a Row.
#[test]
fn a_horizontal_view_that_grows_leaves_the_others_their_width() {
    let ui = Ui::new();
    let window = ui.window(400., 100.);
    let row = ui.add(window, WidgetKind::Row, &[]);
    let label = ui.add(row, WidgetKind::Label, &[text("aaaa bbbb")]);
    let view = ui.add(row, WidgetKind::ScrollView, &[sideways(), number(Grow, 1.)]);
    let content = ui.add(view, WidgetKind::Column, &[length(Width, 5000.)]);
    ui.run();
    assert_eq!(ui.frame(label), [0., 0., 72., 16.]);
    assert_eq!(ui.frame(view), [72., 0., 328., 12.]);
    let least = || ui.headless.control(window).unwrap().min_size.width;
    assert_eq!(least(), 32. + 100.);

    // In a Column its width does not follow from `grow`, and is that of its
    // content, as far as there is room.
    ui.app.destroy(row).unwrap();
    let column = ui.add(window, WidgetKind::Column, &[]);
    let view = ui.add(
        column,
        WidgetKind::ScrollView,
        &[sideways(), number(Grow, 1.)],
    );
    let content_2 = ui.add(view, WidgetKind::Column, &[length(Width, 5000.)]);
    ui.run();
    assert_eq!(ui.frame(view), [0., 0., 400., 100.]);
    ui.set(content_2, Width, px(150.));
    ui.run();
    assert_eq!(ui.frame(view), [0., 0., 150., 100.]);
    assert_eq!(least(), 0.);
    assert!(ui.app.parent(content).is_err());
}

/// A horizontal view can get narrow, and with a vertical one in it low as well.
#[test]
fn a_view_with_one_for_the_other_axis_gives_way_on_both() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let row = ui.add(column, WidgetKind::Row, &[length(Width, 60.), stretch()]);
    let outer = ui.add(row, WidgetKind::ScrollView, &[sideways(), number(Grow, 1.)]);
    let inner = ui.add(outer, WidgetKind::ScrollView, &[]);
    lines(&ui, inner, 100);
    ui.run();
    assert_eq!(ui.frame(row), [0., 0., 60., 300.]);
    assert_eq!(ui.frame(outer), [0., 0., 60., 300.]);
    assert_eq!(ui.frame(inner), [0., 0., 60., 288.]);
}

/// What is around a view that grows has the height it needs, whatever is in the
/// view: also another view, which does not grow.
#[test]
fn a_view_in_one_that_grows_changes_nothing_around_that() {
    let ui = Ui::new();
    let window = ui.window(200., 1000.);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let panel = ui.add(column, WidgetKind::Column, &[]);
    ui.add(panel, WidgetKind::Label, &[text("title")]);
    let view = ui.add(panel, WidgetKind::ScrollView, &[number(Grow, 1.)]);
    let content = ui.add(view, WidgetKind::Column, &[]);
    let inner = ui.add(content, WidgetKind::ScrollView, &[]);
    lines(&ui, inner, 100);
    ui.set(column, Height, px(50.));
    ui.run();
    assert_eq!(ui.frame(panel)[3], 116.);
    // It can be as low as nothing only while it does not grow.
    ui.set(view, Grow, 0.);
    ui.run();
    assert_eq!(ui.frame(panel)[3], 50.);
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
    // Nor what the control does not have.
    let input = ui.add(column, WidgetKind::TextInput, &[]);
    ui.run();
    for (node, action) in [
        (labels[19], Action::Click),
        (labels[19], Action::Focus),
        (labels[19], Action::SetValue("a".into())),
        (input, Action::Toggle),
        (input, Action::Close),
    ] {
        let refused = ui.app.perform(node, &action);
        assert_eq!(
            (refused, position()),
            (Err(ActionError::Unsupported), 0.),
            "{action:?}"
        );
    }
    let refused = ui.app.perform(input, &Action::SetValue(true.into()));
    assert!(matches!(refused, Err(ActionError::Failed(_))));
    assert_eq!(position(), 0.);
    assert!(matches!(
        ui.app.capture(button),
        Err(CaptureError::Failed(_))
    ));
    assert_eq!(ui.app.capture(view), Err(CaptureError::Unsupported));
}

#[test]
fn a_toggle_and_a_separator_scroll_as_other_nodes_do() {
    let ui = Ui::new();
    let window = ui.window(200., 100.);
    let column = ui.add(window, WidgetKind::Column, &[stretch()]);
    let view = ui.add(column, WidgetKind::ScrollView, &[number(Grow, 1.)]);
    let (content, labels) = lines(&ui, view, 20);
    let toggle = ui.add(content, WidgetKind::Toggle, &[]);
    let separator = ui.add(content, WidgetKind::Separator, &[]);
    // One beside the view, and one that is all that is in a view.
    let beside = ui.add(column, WidgetKind::Toggle, &[]);
    let other = ui.add(column, WidgetKind::ScrollView, &[length(Height, 20.)]);
    let alone = ui.add(other, WidgetKind::Separator, &[]);
    ui.run();
    let position = || ui.headless.control(view).unwrap().scrolled;
    // It lies across the view, which its child fills.
    assert_eq!(ui.frame(alone), [0., 0., 188., 20.]);
    assert!(ui.app.is_out_of_view(toggle).unwrap());
    assert!(ui.app.is_out_of_view(separator).unwrap());
    assert!(!ui.app.is_out_of_view(beside).unwrap());

    for action in [Action::Toggle, Action::Click] {
        ui.app.perform(labels[0], &Action::ScrollTo).unwrap();
        ui.app.perform(toggle, &action).unwrap();
        assert!(!ui.app.is_out_of_view(toggle).unwrap(), "{action:?}");
        ui.run();
    }
    assert_eq!(
        ui.app.property(toggle, PropertyId::Checked),
        Ok(false.into())
    );
    let before = position();
    ui.app.scroll_into_view(separator).unwrap();
    ui.run();
    assert!(position() > before);
    assert!(!ui.app.is_out_of_view(separator).unwrap());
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
