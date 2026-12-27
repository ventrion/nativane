//! Between the numbers of the core and the pixels of the screen. AppKit computes
//! in points, which are the logical pixels, and draws a line sharp only if it lies
//! on a pixel.

/// The largest width and height given to AppKit, in points (architecture, section
/// 5): the limit that `NSWindow` documents for a window.
pub(crate) const MAX_SIZE: f64 = 10_000.0;

/// What a length from the core may be off by, as it computes in `f32`.
const SLACK: f64 = 0.01;

/// How many pixels a point has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale(pub f64);

impl Scale {
    /// An edge, in points. All edges are rounded as positions in the window, so that
    /// neighbours meet and errors do not add up. The half counts as above also if
    /// the core is a little below it: a text at such a position would be a pixel
    /// too narrow otherwise.
    pub fn edge(self, position: f64) -> f64 {
        const LIMIT: f64 = (1 << 26) as f64;
        let edge = (position * self.0 + 0.5 + SLACK).floor() / self.0;
        edge.clamp(-LIMIT, LIMIT)
    }

    /// The least length on the pixels that has room for this one.
    pub fn up(self, length: f64) -> f64 {
        let length = ((length - SLACK) * self.0).ceil() / self.0;
        length.clamp(0.0, MAX_SIZE)
    }

    /// The length that a frame of this one has at least, wherever it is.
    pub fn down(self, length: f64) -> f64 {
        let length = ((length + SLACK) * self.0).floor() / self.0;
        length.clamp(0.0, MAX_SIZE)
    }
}
