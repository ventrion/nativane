//! Real controls at the core's frames, measured by GTK.

use gtk4::prelude::*;
use nativane_core::{Align, AlignSelf, PropertyId, Value, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};

fn padding(all: f64) -> Value {
    Value::Insets(nativane_core::Insets::uniform(all).unwrap())
}

#[test]
fn every_kind_is_a_gtk_control_at_the_frame_of_the_core() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let column = ui.add(
            window,
            WidgetKind::Column,
            &[
                (PropertyId::Padding, padding(10.0)),
                (PropertyId::Gap, 5.0.into()),
            ],
        );
        let label = ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Text, text("Name"))],
        );
        let row = ui.add(column, WidgetKind::Row, &[(PropertyId::Gap, 8.0.into())]);
        let entry = ui.add(row, WidgetKind::TextInput, &[]);
        let button = ui.add(row, WidgetKind::Button, &[(PropertyId::Text, text("Add"))]);
        let check = ui.add(
            column,
            WidgetKind::Checkbox,
            &[(PropertyId::Text, text("Keep"))],
        );
        let host = ui.add(column, WidgetKind::NativeHost, &[]);
        ui.settle();

        ui.gtk_window(window);
        ui.widget::<gtk4::Label>(label);
        ui.widget::<gtk4::Entry>(entry);
        ui.widget::<gtk4::Button>(button);
        ui.widget::<gtk4::CheckButton>(check);
        assert_eq!(ui.content_size(window), [400, 300]);
        ui.assert_placed(window, &[column, label, row, entry, button, check]);
        assert_eq!(ui.core_place(host)[2..], [0.0, 0.0]);

        // The natural sizes are those of gtk_widget_measure.
        for node in [label, entry, button, check] {
            let widget: gtk4::Widget = ui.widget(node);
            let natural = widget.measure(gtk4::Orientation::Horizontal, -1).1;
            let [_, _, width, height] = ui.place(window, node);
            assert_eq!(width, f64::from(natural));
            let tall = widget.measure(gtk4::Orientation::Vertical, natural).1;
            assert!(height >= f64::from(tall));
        }
        // No margin outside a control.
        assert_eq!(ui.place(window, label)[..2], [10.0, 10.0]);
        let [_, y, _, height] = ui.place(window, label);
        assert_eq!(ui.place(window, row)[1], y + height + 5.0);
    });
}

#[test]
fn edges_are_rounded_so_that_neighbours_meet() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(100.0, 100.0);
        let stretch = (PropertyId::Align, Value::from(Align::Stretch));
        let outer = ui.add(
            window,
            WidgetKind::Column,
            &[(PropertyId::Padding, padding(0.4)), stretch],
        );
        let row = ui.add(outer, WidgetKind::Row, &[(PropertyId::Height, px(31.3))]);
        let cells: Vec<_> = (0..3)
            .map(|_| {
                let grow = [(PropertyId::Grow, 1.0.into()), (PropertyId::Width, px(0.0))];
                ui.add(row, WidgetKind::Column, &grow)
            })
            .collect();
        let inner: Vec<_> = cells
            .iter()
            .map(|&cell| ui.add(cell, WidgetKind::Column, &[(PropertyId::Height, px(10.7))]))
            .collect();
        ui.settle();

        ui.assert_placed(window, &cells);
        ui.assert_placed(window, &inner);
        for pair in cells.windows(2) {
            let [x, _, width, _] = ui.place(window, pair[0]);
            assert_eq!(x + width, ui.place(window, pair[1])[0]);
        }
        let [x, _, width, _] = ui.place(window, cells[2]);
        assert_eq!(x + width, 100.0);
    });
}

#[test]
fn a_text_that_wraps_gets_the_height_for_its_width() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(600.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let words = "one two three four five six seven eight nine ten eleven twelve";
        let label = ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Text, text(words))],
        );
        let below = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Below"))],
        );
        ui.settle();
        let [_, _, _, one_line] = ui.place(window, label);

        ui.resize(window, 120, 300);
        wait_until("the narrow window", || ui.content_size(window)[0] == 120);
        ui.settle();
        let [_, _, width, height] = ui.place(window, label);
        assert_eq!(width, 120.0);
        assert!(
            height >= 3.0 * one_line - 4.0,
            "{height} is not several lines"
        );
        let widget: gtk4::Label = ui.widget(label);
        let needed = widget.measure(gtk4::Orientation::Vertical, 120).1;
        assert_eq!(height, f64::from(needed));
        assert_eq!(ui.place(window, below)[1], height);
        ui.assert_placed(window, &[label, below]);
    });
}

#[test]
fn the_text_of_a_label_breaks_as_the_architecture_says() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(600.0, 400.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let label = |content: &str| {
            ui.add(
                column,
                WidgetKind::Label,
                &[(PropertyId::Text, text(content))],
            )
        };
        let empty = label("");
        let single = label("a b");
        let spaces = label("a    b");
        let lines = label("a\nb");
        let trailing = label("a b\n");
        let fixed = ui.add(
            column,
            WidgetKind::Label,
            &[
                (
                    PropertyId::Text,
                    text("a long text that does not wrap at all\nsecond"),
                ),
                (PropertyId::Wrap, false.into()),
                (PropertyId::Width, px(40.0)),
            ],
        );
        let word = ui.add(
            column,
            WidgetKind::Label,
            &[
                (
                    PropertyId::Text,
                    text("one two three four Donaudampfschifffahrtsgesellschaft"),
                ),
                (PropertyId::Width, px(40.0)),
            ],
        );
        let below = label("below");
        ui.settle();
        let size = |node| {
            let [_, _, width, height] = ui.core_place(node);
            (width, height)
        };
        let line = size(single).1;
        assert!(line > 10.0);
        assert_eq!(size(empty), (0.0, line));
        assert!(size(spaces).0 > size(single).0, "every space counts");
        assert!(size(lines).1 >= 2.0 * line - 4.0);
        assert!(size(trailing).1 >= 2.0 * line - 4.0);
        assert!(size(fixed).1 < 3.0 * line, "two lines only");
        // The long word overflows: it is not broken. The frame, narrower than
        // the word, is as high as what GTK draws in it.
        let drawn = ui.widget::<gtk4::Label>(word).layout();
        assert_eq!(drawn.line_count(), 5);
        let drawn = f64::from(drawn.pixel_size().1);
        assert_eq!(size(word), (40.0, drawn));
        assert_eq!(ui.core_place(below)[1], ui.core_place(word)[1] + drawn);
        ui.assert_placed(window, &[word, fixed, below]);
        let observed = ui.app.observe(word).unwrap().unwrap();
        assert!(observed.content_size.width > 200.0);
        assert_eq!(observed.content_size.height, drawn);
        let observed = ui.app.observe(single).unwrap().unwrap();
        assert_eq!(observed.content_size.height, line);
    });
}

#[test]
fn a_frame_smaller_than_the_control_is_overflowed() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let small = [(PropertyId::Width, px(5.0)), (PropertyId::Height, px(5.0))];
        let nodes = [
            WidgetKind::Button,
            WidgetKind::TextInput,
            WidgetKind::Checkbox,
        ]
        .map(|kind| ui.add(column, kind, &small));
        ui.settle();
        for node in nodes {
            let observed = ui.app.observe(node).unwrap().unwrap();
            assert!(observed.frame.width >= 5.0);
            assert!(observed.content_size.width > 5.0);
        }
    });
}

#[test]
fn a_resized_window_is_laid_out_again() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let row = ui.add(column, WidgetKind::Row, &[(PropertyId::Width, px(200.0))]);
        let grows = ui.add(
            column,
            WidgetKind::Column,
            &[(PropertyId::Grow, 1.0.into())],
        );
        let right = ui.add(
            column,
            WidgetKind::Button,
            &[
                (PropertyId::Text, text("End")),
                (PropertyId::AlignSelf, AlignSelf::End.into()),
            ],
        );
        ui.settle();
        let [x, _, width, _] = ui.place(window, right);
        assert_eq!(x + width, 300.0);

        ui.resize(window, 500, 350);
        wait_until("the new size", || ui.content_size(window) == [500, 350]);
        ui.settle();
        let [x, y, width, height] = ui.place(window, right);
        assert_eq!((x + width, y + height), (500.0, 350.0));
        ui.assert_placed(window, &[row, grows, right]);
    });
}

#[test]
fn nested_containers_that_keep_their_size_place_their_children_anew() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let outer = ui.add(
            column,
            WidgetKind::Column,
            &[
                (PropertyId::Width, px(200.0)),
                (PropertyId::Height, px(100.0)),
            ],
        );
        let inner = ui.add(
            outer,
            WidgetKind::Column,
            &[
                (PropertyId::Width, px(150.0)),
                (PropertyId::Height, px(50.0)),
            ],
        );
        let button = ui.add(inner, WidgetKind::Button, &[(PropertyId::Text, text("In"))]);
        ui.settle();

        ui.set(inner, PropertyId::Align, Align::End);
        ui.settle();
        let [x, _, width, _] = ui.place(window, button);
        assert_eq!(x + width, 150.0);

        // Only the outer padding moves what is inside.
        ui.set(column, PropertyId::Padding, padding(7.0));
        ui.settle();
        ui.assert_placed(window, &[outer, inner, button]);
        assert_eq!(ui.place(window, button)[1], 7.0);
    });
}

#[test]
fn a_move_by_a_fraction_reaches_down_to_the_rounding() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(100.0, 100.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let outer = ui.add(
            column,
            WidgetKind::Column,
            &[(PropertyId::Height, px(40.0))],
        );
        let top = nativane_core::Insets::new(10.3, 0.0, 0.0, 0.0).unwrap();
        let inner = ui.add(
            outer,
            WidgetKind::Column,
            &[(PropertyId::Padding, Value::Insets(top))],
        );
        let label = ui.add(inner, WidgetKind::Label, &[(PropertyId::Text, text("x"))]);
        ui.settle();
        assert_eq!(ui.place(window, label)[1], 10.0);
        // 10.3 is now 10.7, and only the outermost frames change.
        let top = nativane_core::Insets::new(0.4, 0.0, 0.0, 0.0).unwrap();
        ui.set(column, PropertyId::Padding, Value::Insets(top));
        ui.settle();
        assert_eq!(ui.place(window, label)[1], 11.0);
    });
}

#[test]
fn a_window_cannot_be_smaller_than_its_content() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let words = "several words and Donaudampfschifffahrt among them";
        ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Text, text(words))],
        );
        let button = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Go"))],
        );
        ui.settle();

        ui.resize(window, 10, 10);
        wait_until("a small window", || ui.content_size(window)[1] < 200);
        ui.settle();
        let [width, height] = ui.content_size(window);
        let min = ui.tap.min_sizes.borrow()[&window];
        assert!(min.width > 100.0, "the longest word");
        assert_eq!(f64::from(width), min.width.ceil());
        assert_eq!(f64::from(height), min.height.ceil());
        let [_, y, _, tall] = ui.place(window, button);
        assert!(y + tall <= f64::from(height), "nothing is cut off");
    });
}

#[test]
fn content_that_grows_makes_the_window_grow() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(100.0, 60.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let label = ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Text, text("short"))],
        );
        ui.settle();

        ui.set(
            label,
            PropertyId::Text,
            "Donaudampfschifffahrtsgesellschaftskapitän",
        );
        wait_until("a wider window", || ui.content_size(window)[0] > 250);
        ui.settle();
        ui.assert_placed(window, &[label]);
        // And it stops there.
        let layouts = ui.tap.layouts.get();
        ui.settle();
        assert_eq!(ui.tap.layouts.get(), layouts);
    });
}

#[test]
fn the_application_can_ask_for_another_window_size() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        ui.settle();
        for size in [[420, 120], [200, 250]] {
            ui.set(window, PropertyId::Width, px(size[0].into()));
            ui.set(window, PropertyId::Height, px(size[1].into()));
            wait_until("the size asked for", || ui.content_size(window) == size);
            ui.settle();
            assert_eq!(ui.core_place(column)[2..], size.map(f64::from));
        }
    });
}

#[test]
fn a_hidden_window_opens_with_the_size_asked_for_meanwhile() {
    gtk_test(|| {
        // The size the user gave the window, if any, the width and height
        // asked for while it is hidden, and the size it opens with.
        let cases = [
            (None, (Some(500), Some(350)), [500, 350]),
            (None, (Some(200), Some(100)), [200, 100]),
            (None, (Some(500), None), [500, 200]),
            (None, (None, Some(100)), [300, 100]),
            (Some((400, 250)), (None, Some(100)), [400, 100]),
        ];
        for (by_user, (width, height), expected) in cases {
            let case = (by_user, width, height);
            let ui = Ui::new();
            let window = ui.window(300.0, 200.0);
            let column = ui.add(window, WidgetKind::Column, &[]);
            ui.settle();
            if let Some((width, height)) = by_user {
                ui.resize(window, width, height);
                wait_until("the user's size", || {
                    ui.content_size(window) == [width, height]
                });
                ui.settle();
            }
            ui.set(window, PropertyId::Visible, false);
            ui.settle();
            if let Some(width) = width {
                ui.set(window, PropertyId::Width, px(width.into()));
            }
            if let Some(height) = height {
                ui.set(window, PropertyId::Height, px(height.into()));
            }
            ui.settle();
            ui.set(window, PropertyId::Visible, true);
            ui.settle();
            assert_eq!(ui.content_size(window), expected, "{case:?}");
            let laid_out = &ui.core_place(column)[2..];
            assert_eq!(laid_out, expected.map(f64::from), "{case:?}");
        }
    });
}

#[test]
fn a_window_without_a_size_opens_with_that_of_its_content() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.app.create(WidgetKind::Window).unwrap();
        let column = ui.add(
            window,
            WidgetKind::Column,
            &[(PropertyId::Padding, padding(20.0))],
        );
        let button = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Only"))],
        );
        ui.settle();
        let [_, _, width, height] = ui.place(window, button);
        let size = ui.content_size(window).map(f64::from);
        assert_eq!(size, [width + 40.0, height + 40.0]);
    });
}

#[test]
fn an_invisible_window_is_shown_when_the_application_says_so() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(200.0, 100.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let button = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Hi"))],
        );
        ui.set(window, PropertyId::Visible, false);
        ui.settle();
        assert!(!ui.gtk_window(window).is_visible());
        for visible in [true, false, true] {
            ui.set(window, PropertyId::Visible, visible);
            ui.settle();
            assert_eq!(ui.gtk_window(window).is_visible(), visible);
        }
        assert_eq!(ui.content_size(window), [200, 100]);
        ui.assert_placed(window, &[column, button]);
    });
}

#[test]
fn what_is_hidden_from_the_start_is_measured_once_it_shows() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let label = ui.add(
            column,
            WidgetKind::Label,
            &[
                (PropertyId::Text, text("Later")),
                (PropertyId::Visible, false.into()),
            ],
        );
        ui.settle();
        ui.set(label, PropertyId::Visible, true);
        ui.settle();
        let [_, _, width, height] = ui.place(window, label);
        assert!(width > 20.0 && height > 10.0, "{width} x {height}");
    });
}

#[test]
fn a_changed_font_is_measured_again() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let label = ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Text, text("Fonts"))],
        );
        ui.settle();
        let [_, _, width, height] = ui.core_place(label);

        let settings = gtk4::Settings::default().unwrap();
        let font = settings.gtk_font_name();
        settings.set_gtk_font_name(Some("DejaVu Sans 22"));
        wait_until("larger text", || ui.core_place(label)[3] > height);
        ui.settle();
        assert!(ui.core_place(label)[2] > width);
        ui.assert_placed(window, &[label]);
        settings.set_gtk_font_name(font.as_deref());
    });
}

#[test]
fn a_window_and_its_controls_end_at_the_largest_size() {
    gtk_test(|| {
        const LIMIT: i32 = 8_192;
        let long = "word ".repeat(2000);
        let huge = (PropertyId::Width, px(100_000.0));
        let unwrapped = [
            (PropertyId::Text, text(&long)),
            (PropertyId::Wrap, false.into()),
        ];
        let tall = (PropertyId::Height, px(100_000.0));
        // A control and its properties, in a window of its natural size or of
        // a fixed one.
        let cases = [
            (WidgetKind::Label, unwrapped.to_vec(), None),
            (WidgetKind::Label, unwrapped.to_vec(), Some([300, 200])),
            (WidgetKind::Label, vec![huge.clone()], Some([300, 200])),
            (
                WidgetKind::Button,
                vec![(PropertyId::Text, text(&long))],
                None,
            ),
            (
                WidgetKind::Checkbox,
                vec![(PropertyId::Text, text(&long))],
                None,
            ),
            (WidgetKind::TextInput, vec![huge.clone()], Some([300, 200])),
            (WidgetKind::NativeHost, vec![tall.clone()], Some([300, 200])),
            (WidgetKind::Column, vec![huge.clone(), tall], None),
        ];
        for (kind, set, size) in cases {
            let ui = Ui::new();
            let window = match size {
                Some([width, height]) => ui.window(width.into(), height.into()),
                None => ui.app.create(WidgetKind::Window).unwrap(),
            };
            let column = ui.add(window, WidgetKind::Column, &[]);
            let node = ui.add(column, kind, &set);
            ui.settle();
            let [width, height] = ui.content_size(window);
            let case = format!("{kind:?} in {size:?}: {width}x{height}");
            assert_eq!(width.max(height), LIMIT, "{case}");
            let [.., width, height] = ui.place(window, node);
            assert!(width.max(height) <= f64::from(LIMIT), "{case}");
            // What the core computed stays.
            let [.., width, height] = ui.core_place(node);
            assert!(width.max(height) > f64::from(LIMIT), "{case}");

            // Also a size that the application asks for later.
            ui.set(window, PropertyId::Width, px(1_000_000.0));
            ui.set(window, PropertyId::Height, px(1_000_000.0));
            ui.settle();
            let [width, height] = ui.content_size(window);
            assert!(width.max(height) <= LIMIT, "{case}, then {width}x{height}");
        }

        // What follows something that large is beyond the window, not an
        // error.
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let row = ui.add(window, WidgetKind::Row, &[]);
        ui.add(row, WidgetKind::Column, &[huge]);
        let after = ui.add(row, WidgetKind::TextInput, &[]);
        ui.settle();
        assert_eq!(ui.content_size(window), [LIMIT, 200]);
        ui.widget::<gtk4::Entry>(after).grab_focus();
        ui.settle();
    });
}

#[test]
fn a_window_widened_and_flattened_at_once_gets_both() {
    gtk_test(|| {
        // Who resizes, and the height asked for: one that the content fits
        // into at the new width, and one that it does not.
        for (by_user, asked) in [(false, 40), (true, 40), (false, 5), (true, 5)] {
            let ui = Ui::new();
            let window = ui.window(100.0, 120.0);
            let column = ui.add(window, WidgetKind::Column, &[]);
            let words = "several words that take many lines in a narrow window";
            let label = ui.add(
                column,
                WidgetKind::Label,
                &[(PropertyId::Text, text(words))],
            );
            ui.settle();
            assert!(ui.tap.min_sizes.borrow()[&window].height > 40.0);

            if by_user {
                ui.resize(window, 600, asked);
            } else {
                ui.set(window, PropertyId::Width, px(600.0));
                ui.set(window, PropertyId::Height, px(asked.into()));
            }
            // The height of the text in one line, the minimum at the new width.
            let expected = [600, asked.max(18)];
            let case = format!("600x{asked}, by the user: {by_user}");
            wait_until(&case, || ui.content_size(window) == expected);
            ui.settle();
            ui.assert_placed(window, &[column, label]);
            // And it stops there.
            let layouts = ui.tap.layouts.get();
            ui.settle();
            assert_eq!(ui.tap.layouts.get(), layouts);
            assert_eq!(ui.content_size(window), expected, "{case}");
            assert_eq!(ui.tap.min_sizes.borrow()[&window].height.ceil(), 18.0);
        }
    });
}

#[test]
fn a_minimum_height_that_no_width_changes_holds_after_widening() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(100.0, 120.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        for label in ["One", "Two", "Three"] {
            let set = [(PropertyId::Text, text(label))];
            ui.add(column, WidgetKind::Button, &set);
        }
        ui.settle();
        let min = ui.tap.min_sizes.borrow()[&window].height.ceil() as i32;
        assert!(min > 40);

        // The core has nothing new to say about the minimum: GTK has to be
        // asked again without that.
        for [width, height] in [[600, 40], [600, 30], [500, 30]] {
            ui.resize(window, width, height);
            wait_until(&format!("{width}x{min}"), || {
                ui.content_size(window) == [width, min]
            });
            ui.settle();
        }
        // And it stops there.
        let layouts = ui.tap.layouts.get();
        ui.settle();
        assert_eq!(ui.tap.layouts.get(), layouts);
    });
}
