//! Rows as ranges in ascending order, which do not touch each other and are not empty.

use std::ops::Range;

pub(crate) fn length(ranges: &[Range<usize>]) -> usize {
    ranges.iter().map(ExactSizeIterator::len).sum()
}

/// What is in the first ranges and not in the others.
pub(crate) fn without(ranges: &[Range<usize>], others: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut left = Vec::new();
    let mut others = others.iter().peekable();
    for range in ranges {
        let mut start = range.start;
        while let Some(other) = others.peek() {
            if other.end <= start {
                others.next();
                continue;
            }
            if other.start >= range.end {
                break;
            }
            if other.start > start {
                left.push(start..other.start);
            }
            start = other.end;
            if start >= range.end {
                break;
            }
        }
        if start < range.end {
            left.push(start..range.end);
        }
    }
    left
}

/// Adds rows to those that are selected, or takes them away.
pub(crate) fn mark_rows(selected: &mut Vec<Range<usize>>, rows: &Range<usize>, is_on: bool) {
    if rows.is_empty() {
        return;
    }
    // Those that are reached or touched, which become one.
    let from = selected.partition_point(|range| range.end < rows.start);
    let to = selected.partition_point(|range| range.start <= rows.end);
    let Some(touched) = selected.get(from..to).filter(|touched| !touched.is_empty()) else {
        if is_on {
            selected.insert(from, rows.clone());
        }
        return;
    };
    let start = touched.first().map_or(rows.start, |range| range.start);
    let end = touched.last().map_or(rows.end, |range| range.end);
    let new = if is_on {
        [start.min(rows.start)..end.max(rows.end), 0..0]
    } else {
        [start..rows.start, rows.end..end]
    };
    let new = new.into_iter().filter(|range| !range.is_empty());
    selected.splice(from..to, new);
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_marked_and_unmarked() {
        let mut marked = [false; 12];
        let mut ranges = Vec::new();
        // Whatever the order, the ranges are those of the marks.
        for step in 0..500_usize {
            let from = step * 7 % 11;
            let rows = from..(from + step * 5 % 6).min(12);
            let is_on = step * step % 7 < 4;
            mark_rows(&mut ranges, &rows, is_on);
            marked[rows].fill(is_on);
            let mut expected: Vec<Range<usize>> = Vec::new();
            for row in (0..12).filter(|row| marked[*row]) {
                match expected.last_mut() {
                    Some(last) if last.end == row => last.end += 1,
                    _ => expected.push(row..row + 1),
                }
            }
            assert_eq!(ranges, expected, "step {step}");
        }
    }

    #[test]
    fn what_is_left_of_ranges_without_others() {
        assert_eq!(without(&[0..10], &[2..3, 5..7]), [0..2, 3..5, 7..10]);
        assert_eq!(without(&[0..4, 6..9], &[3..7]), [0..3, 7..9]);
        assert_eq!(without(&[1..3], &[0..5]), []);
        assert_eq!(without(&[1..3, 5..6], &[]), [1..3, 5..6]);
    }
}
