//! Where a ScrollView has to scroll to, so that all backends scroll alike.

use crate::{Insets, Rect, ScrollAxis};

/// A node around the one that is to be shown, for [`positions_to_show`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Around {
    /// Its frame, relative to its own parent.
    pub frame: Rect,
    /// What it is besides, if it is a ScrollView.
    pub view: Option<View>,
}

/// How a ScrollView stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The direction in which it scrolls.
    pub axis: ScrollAxis,
    /// How far it is scrolled, in logical pixels.
    pub position: f64,
    /// What it keeps for itself, see [`Backend::insets`](crate::Backend::insets).
    pub insets: Insets,
}

/// Answers [`Action::ScrollTo`](crate::Action::ScrollTo): the position that each
/// ScrollView around a node needs, in the order given, no further from the present
/// one than needed. `frame` is that of the node, relative to its parent, and `around`
/// goes from the parent upwards; all frames are those without scrolling. A
/// ScrollView cannot scroll past its content, so the backend limits the position.
pub fn positions_to_show(frame: Rect, around: impl IntoIterator<Item = Around>) -> Vec<f64> {
    let mut positions = Vec::new();
    let mut part = frame;
    for Around { frame, view } in around {
        if let Some(view) = view {
            let own = Rect {
                x: 0.0,
                y: 0.0,
                ..frame
            };
            let area = own.without(view.insets);
            let position = match view.axis {
                ScrollAxis::Vertical => {
                    let start = part.y - area.y;
                    let position = nearest(view.position, area.height, start, part.height);
                    part.y -= position;
                    position
                }
                ScrollAxis::Horizontal => {
                    let start = part.x - area.x;
                    let position = nearest(view.position, area.width, start, part.width);
                    part.x -= position;
                    position
                }
            };
            positions.push(position);
            // The ScrollViews further out can only show what this one shows.
            let shown = part.within(&area);
            part = Rect {
                width: shown.width.max(0.0),
                height: shown.height.max(0.0),
                ..shown
            };
        }
        part.x += frame.x;
        part.y += frame.y;
    }
    positions
}

/// Cuts what is to be shown of a node in a row of a List to what the row shows of it,
/// before [`positions_to_show`] gets it: the user cannot scroll to the rest, which would
/// only bring the next row into view. `frame` and `around` are those for that function,
/// and `row` is the place of the row in `around`. A node that is a row itself is not cut.
pub fn cut_to_row(frame: &mut Rect, around: &mut [Around], row: usize) {
    let Some(own) = around.get(row).filter(|row| row.view.is_none()) else {
        // A row that scrolls shows what is in it by itself.
        return;
    };
    let own = own.frame;
    // What is cut is the node, or the outermost ScrollView in the row, which shows what is
    // in it. `x` and `y` say where the frame that it is relative to is in the row.
    let (mut cut, mut x, mut y) = (None, 0.0, 0.0);
    for (index, inner) in around.iter().enumerate().take(row) {
        if inner.view.is_some() {
            (cut, x, y) = (Some(index), 0.0, 0.0);
        } else {
            x += inner.frame.x;
            y += inner.frame.y;
        }
    }
    let part = match cut {
        Some(view) => &mut around[view].frame,
        None => frame,
    };
    let shown = |start: f64, size: f64, most: f64| {
        let from = start.clamp(0.0, most.max(0.0));
        (from, (start + size).clamp(0.0, most.max(0.0)) - from)
    };
    let (left, width) = shown(part.x + x, part.width, own.width);
    let (top, height) = shown(part.y + y, part.height, own.height);
    *part = Rect {
        x: left - x,
        y: top - y,
        width,
        height,
    };
}

/// As `block: "nearest"` of `scrollIntoView` in a browser: a node that is in view or
/// fills it moves nothing, and any other comes to the edge that is nearest.
fn nearest(position: f64, view: f64, start: f64, size: f64) -> f64 {
    let (starts_before, ends_before) = (start < position, start + size < position + view);
    if starts_before != ends_before {
        return position;
    }
    if starts_before == (size <= view) {
        start
    } else {
        start + size - view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn vertical(position: f64) -> Option<View> {
        Some(View {
            axis: ScrollAxis::Vertical,
            position,
            insets: Insets::default(),
        })
    }

    #[test]
    fn a_node_comes_to_the_nearest_edge() {
        for (position, start, size, expected) in [
            // In view, up to both edges.
            (100.0, 100.0, 20.0, 100.0),
            (100.0, 180.0, 20.0, 100.0),
            // Above, partly and wholly.
            (100.0, 90.0, 20.0, 90.0),
            (100.0, 0.0, 20.0, 0.0),
            // Below.
            (100.0, 190.0, 20.0, 110.0),
            (100.0, 500.0, 20.0, 420.0),
            // Larger than the view: filling it, below and above.
            (100.0, 50.0, 300.0, 100.0),
            (100.0, 150.0, 300.0, 150.0),
            (300.0, 50.0, 300.0, 250.0),
            // As large as the view.
            (100.0, 150.0, 100.0, 150.0),
            (100.0, 100.0, 100.0, 100.0),
        ] {
            let found = nearest(position, 100.0, start, size);
            assert_eq!(found, expected, "{position}, {start}, {size}");
        }
    }

    #[test]
    fn the_outer_view_shows_what_the_inner_one_does() {
        // In a view of 100 at 300 in the content of one of 200: a node at 480.
        let inner = Around {
            frame: rect(0.0, 300.0, 50.0, 100.0),
            view: vertical(0.0),
        };
        let content = Around {
            frame: rect(0.0, 0.0, 50.0, 1000.0),
            view: None,
        };
        let outer = Around {
            frame: rect(10.0, 10.0, 50.0, 200.0),
            view: vertical(0.0),
        };
        let node = rect(0.0, 480.0, 50.0, 20.0);
        // It ends at 400 in the outer content, the end of the inner view.
        let positions = positions_to_show(node, [inner, content, outer]);
        assert_eq!(positions, [400.0, 200.0]);
        // One that is larger than the inner view counts as far as that shows it.
        let node = rect(0.0, 200.0, 50.0, 500.0);
        let positions = positions_to_show(node, [inner, content, outer]);
        assert_eq!(positions, [200.0, 200.0]);
    }

    #[test]
    fn what_the_bar_covers_is_not_the_view() {
        let insets = Insets::new(5.0, 0.0, 15.0, 0.0).unwrap();
        let view = Around {
            frame: rect(0.0, 0.0, 100.0, 120.0),
            view: Some(View {
                axis: ScrollAxis::Vertical,
                position: 0.0,
                insets,
            }),
        };
        // The view is 100 high and begins at 5.
        assert_eq!(
            positions_to_show(rect(0.0, 105.0, 10.0, 10.0), [view]),
            [10.0]
        );
        assert_eq!(
            positions_to_show(rect(0.0, 95.0, 10.0, 10.0), [view]),
            [0.0]
        );
    }

    #[test]
    fn a_node_is_shown_no_further_than_its_row() {
        // The third row of 20 in a List that shows two and a half.
        let row = Around {
            frame: rect(0.0, 40.0, 100.0, 20.0),
            view: None,
        };
        let list = Around {
            frame: rect(0.0, 0.0, 100.0, 50.0),
            view: vertical(0.0),
        };
        let column = Around {
            frame: rect(5.0, 4.0, 90.0, 60.0),
            view: None,
        };
        // Higher than the row, whose lower edge is where the List stops.
        let mut node = rect(1.0, 2.0, 30.0, 40.0);
        let mut around = [column, row, list];
        assert_eq!(positions_to_show(node, around), [36.0]);
        cut_to_row(&mut node, &mut around, 1);
        assert_eq!(node, rect(1.0, 2.0, 30.0, 14.0));
        assert_eq!(around, [column, row, list]);
        assert_eq!(positions_to_show(node, around), [10.0]);
        // Below what the row shows nothing is left of it, at the edge of the row.
        let mut node = rect(0.0, 30.0, 30.0, 10.0);
        cut_to_row(&mut node, &mut around, 1);
        assert_eq!(node, rect(0.0, 16.0, 30.0, 0.0));
        assert_eq!(positions_to_show(node, around), [10.0]);
        // One that fits stays as it is.
        let mut node = rect(1.0, 2.0, 30.0, 4.0);
        cut_to_row(&mut node, &mut around, 1);
        assert_eq!(node, rect(1.0, 2.0, 30.0, 4.0));
    }

    #[test]
    fn a_scroll_view_in_a_row_is_cut_and_not_what_is_in_it() {
        let view = Around {
            frame: rect(0.0, 5.0, 100.0, 40.0),
            view: vertical(0.0),
        };
        let row = Around {
            frame: rect(0.0, 20.0, 100.0, 20.0),
            view: None,
        };
        let list = Around {
            frame: rect(0.0, 0.0, 100.0, 20.0),
            view: vertical(0.0),
        };
        let mut node = rect(0.0, 100.0, 10.0, 10.0);
        let mut around = [view, row, list];
        cut_to_row(&mut node, &mut around, 1);
        assert_eq!(node, rect(0.0, 100.0, 10.0, 10.0));
        assert_eq!(around[0].frame, rect(0.0, 5.0, 100.0, 15.0));
        // The node comes to the lower edge of what the row shows of the view.
        assert_eq!(positions_to_show(node, around), [95.0, 20.0]);
        // A row that is a ScrollView itself is as large as it is shown.
        let mut around = [view, list];
        cut_to_row(&mut node, &mut around, 0);
        assert_eq!(around, [view, list]);
    }
}
