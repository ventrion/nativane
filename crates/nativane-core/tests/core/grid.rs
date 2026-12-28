//! The limits of a Grid. Its layout is tested in `nativane-headless`.

use nativane_core::grid::{Cell, Child, MAX_COLUMNS, MAX_ROWS, place};

fn child(grow: f64, column_span: f64) -> Child {
    Child {
        is_visible: true,
        grow,
        column_span,
    }
}

#[test]
fn a_grid_has_at_most_a_thousand_columns() {
    let grid = place(1e9, [child(0.0, 1e9)]);
    assert_eq!(grid.columns.len(), MAX_COLUMNS);
    let span = grid.cells[0].map(|cell| cell.span);
    assert_eq!(span, Some(MAX_COLUMNS));
}

#[test]
fn what_does_not_fit_into_the_rows_lies_in_the_last() {
    let grid = place(1.0, (0..MAX_ROWS + 2).map(|_| child(0.0, 1.0)));
    let last = Cell {
        row: MAX_ROWS - 1,
        column: 0,
        span: 1,
    };
    assert_eq!(grid.cells[MAX_ROWS - 1], Some(last));
    assert_eq!(grid.cells[MAX_ROWS + 1], Some(last));
}

#[test]
fn a_share_of_the_width_stays_a_number_an_engine_takes() {
    let grid = place(2.0, [child(1e-300, 1.0), child(1e300, 1.0)]);
    assert_eq!(grid.columns, [Some(1.0), Some(1_000_000.0)]);
}
