//! Which cell each child of a Grid has, and which columns it has. The core's
//! layout and the web backend take it from here; the tracks are sized by Taffy
//! and by the browser (section 5 of the architecture document).

/// The most columns a Grid has.
pub const MAX_COLUMNS: usize = 1_000;

/// The most rows a Grid has: what would be below lies in the last one. Taffy has
/// no more than these.
pub const MAX_ROWS: usize = 10_000;

/// The largest factor of a column, as a multiple of the smallest one.
const MAX_RATIO: f64 = 1_000_000.0;

/// What of a child of a Grid says where it lies, in the order of the children.
#[derive(Clone, Copy, Debug)]
pub struct Child {
    /// Whether it takes a cell.
    pub is_visible: bool,
    /// Its `grow`.
    pub grow: f64,
    /// Its `column_span`.
    pub column_span: f64,
}

/// The place of a child in the grid, counted from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Its row, counted from zero.
    pub row: usize,
    /// The first of its columns.
    pub column: usize,
    /// How many columns it takes. More than one, and it widens none of them.
    pub span: usize,
}

/// The columns of a Grid and the cells of its children.
#[derive(Debug, PartialEq)]
pub struct Grid {
    /// Each column: `None` is as wide as its widest child, `Some` is a share of
    /// the rest of the width, as a CSS `fr` factor of at least 1.
    pub columns: Vec<Option<f64>>,
    /// The cell of each child, `None` for an invisible one.
    pub cells: Vec<Option<Cell>>,
}

/// Puts the children of a Grid with this many `columns` into its cells, row by
/// row. A child that does not fit into a row begins the next one.
pub fn place(columns: f64, children: impl IntoIterator<Item = Child>) -> Grid {
    // `as` takes the whole part.
    let count = (columns as usize).clamp(1, MAX_COLUMNS);
    let mut factors = vec![0.0f64; count];
    let (mut row, mut column) = (0, 0);
    let cells = children
        .into_iter()
        .map(|child| {
            if !child.is_visible {
                return None;
            }
            let span = (child.column_span as usize).clamp(1, count);
            if column + span > count {
                (row, column) = (row + 1, 0);
            }
            let cell = Cell {
                row: row.min(MAX_ROWS - 1),
                column,
                span,
            };
            if span == 1 {
                factors[column] = factors[column].max(child.grow);
            }
            column += span;
            Some(cell)
        })
        .collect();
    // Only the ratio counts, as with factors whose sum is below 1 the engines
    // differ from each other.
    let smallest = factors.iter().copied().filter(|factor| *factor > 0.0);
    let smallest = smallest.fold(f64::INFINITY, f64::min);
    let columns = factors
        .iter()
        .map(|&factor| (factor > 0.0).then(|| (factor / smallest).min(MAX_RATIO)))
        .collect();
    Grid { columns, cells }
}
