//! How far the rows of a Table or a List are scrolled.
//!
//! A browser does not let an element be as high as very many rows. Then the box that
//! scrolls is as high as it can be, and the position of the bar stands for one among all
//! rows ([`Scroll::absorb`]).

use std::ops::Range;

use web_sys::HtmlElement;

use crate::backend::has_box;

/// The largest height of the box of all rows. Browsers go up to 17 million pixels or
/// twice that, but those are pixels of the screen, of which a page that is zoomed in
/// has several for each of its own; and up to here a position is exact.
const MAX_HEIGHT: f64 = 8_000_000.0;

#[derive(Default)]
pub(crate) struct Scroll {
    /// How many rows there are.
    pub count: usize,
    /// How high each is, 0 while that is not known.
    pub row: f64,
    /// How far down the rows are scrolled, if each had its room.
    pub top: f64,
    /// What the browser said of the position when it was looked at last.
    pub seen: i32,
    /// How far the browser can scroll.
    pub reach: f64,
    /// The height that is there for rows, 0 while nothing is shown.
    pub view: f64,
}

impl Scroll {
    /// How high the box of all rows is.
    pub fn height(&self) -> f64 {
        (self.count as f64 * self.row).min(MAX_HEIGHT)
    }

    /// How far the rows can be scrolled.
    pub fn most(&self) -> f64 {
        (self.count as f64 * self.row - self.view).max(0.0)
    }

    /// Whether there are more rows than the browser has room for.
    pub fn is_scaled(&self) -> bool {
        self.most() - self.reach > 1.0
    }

    /// Where there is no room for all rows: how far from either end the bar moves by as
    /// much as the rows. So the rows above the view have their place there, too.
    fn edge(&self) -> f64 {
        (4.0 * self.view + 40.0 * self.row).min(self.reach / 4.0)
    }

    /// Where the browser is to be for the view.
    fn position(&self) -> f64 {
        let (top, most, edge) = (self.top, self.most(), self.edge());
        if !self.is_scaled() || top <= edge {
            top
        } else if most - top <= edge {
            self.reach - (most - top)
        } else {
            let part = (top - edge) / (most - 2.0 * edge);
            edge + part * (self.reach - 2.0 * edge)
        }
    }

    /// Where the view is for a position of the browser.
    fn top_at(&self, position: f64) -> f64 {
        let (most, edge) = (self.most(), self.edge());
        let left = self.reach - position;
        if position <= edge {
            position
        } else if left <= edge {
            most - left
        } else {
            let part = (position - edge) / (self.reach - 2.0 * edge);
            edge + part * (most - 2.0 * edge)
        }
    }

    /// How far down in the box this row is, so that the first one in view is where the
    /// browser is.
    pub fn before(&self, row: usize) -> f64 {
        let start = row as f64 * self.row;
        if self.is_scaled() {
            f64::from(self.seen) - self.top + start
        } else {
            start
        }
    }

    /// Whether these rows have their place in the box.
    pub fn has_room(&self, rows: &Range<usize>) -> bool {
        self.before(rows.start) >= 0.0 && self.before(rows.end) <= self.reach + self.view + 1.0
    }

    /// The rows in view, also those that are partly.
    pub fn in_view(&self) -> Range<usize> {
        if self.view <= 0.0 || self.row <= 0.0 {
            return 0..0;
        }
        // What a browser rounds is no row.
        let first = ((self.top + 1.0) / self.row).floor() as usize;
        let end = ((self.top + self.view - 1.0) / self.row).ceil() as usize;
        let end = end.min(self.count);
        first.min(end)..end
    }

    /// Reads how much `scroller` shows and how far it can scroll, which has the browser
    /// lay out. `header` is what it shows above the rows.
    pub fn measure(&mut self, scroller: &HtmlElement, header: f64) {
        let height = scroller.client_height();
        self.view = (f64::from(height) - header).max(0.0);
        self.reach = f64::from((scroller.scroll_height() - height).max(0));
    }

    /// Takes over how far the user has scrolled.
    ///
    /// Where the browser has no room for all rows, a small step is one of the wheel, a
    /// key or a finger, and moves the rows by as much. A large one is the bar, which at its
    /// smallest moves by many times what is in view: its place in its way is that of
    /// the view among all rows. A step of up to what is in view is never the bar, as Page
    /// Down is one, also where the view is so high that the bar moves by little more. After steps the bar is not where it belongs, which
    /// [`place`](Self::place) repairs once the user has stopped.
    pub fn absorb(&mut self, scroller: &HtmlElement) {
        let seen = scroller.scroll_top();
        // A browser puts what it does not show to the start.
        if self.view <= 0.0 || seen == self.seen || scroller.client_height() == 0 {
            return;
        }
        let step = f64::from(seen) - f64::from(self.seen);
        self.seen = seen;
        self.top = if !self.is_scaled() {
            // Not held to what was there when the size was looked at last: the browser
            // may know a new one already, and place() holds it to that one.
            f64::from(seen)
        } else if step.abs() <= self.view.max(self.reach / self.view / 4.0) {
            (self.top + step).clamp(0.0, self.most())
        } else {
            self.top_at(f64::from(seen))
        };
    }

    /// The same after another size, or when the element is shown again. A browser keeps
    /// how far it is scrolled while it is not shown, also what the user did in the moment
    /// before, but forgets it if it has moved then. So the start is not taken over,
    /// where the user cannot get without an event that says it.
    pub fn absorb_kept(&mut self, scroller: &HtmlElement) {
        if scroller.scroll_top() != 0 {
            self.absorb(scroller);
        }
    }

    /// Has the browser scroll to where the view is.
    pub fn place(&mut self, scroller: &HtmlElement) {
        // One that is hidden keeps its place. One that the browser does not lay out
        // would say that it is at the start, and be taken to have been scrolled there.
        if self.view <= 0.0 || !has_box(scroller) {
            return;
        }
        self.top = self.top.min(self.most());
        let to = self.position();
        // Not for less, as it ends a movement of the browser.
        if (to - f64::from(scroller.scroll_top())).abs() >= 1.0 {
            scroller.set_scroll_top(to.round() as i32);
        }
        self.seen = scroller.scroll_top();
    }

    /// Moves the view so that it has this row in it, no further than needed.
    pub fn show(&mut self, row: usize) {
        let start = row as f64 * self.row;
        let least = (start + self.row - self.view).min(start);
        self.top = self.top.clamp(least.max(0.0), start);
    }
}
