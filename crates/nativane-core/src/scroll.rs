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
}
