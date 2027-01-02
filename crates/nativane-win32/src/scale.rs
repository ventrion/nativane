//! Between the logical pixels of the core and the physical ones of Windows.

/// The largest width and height given to Windows, in physical pixels
/// (architecture, section 5). A picture of a window that is larger has no place
/// in a texture of most graphics cards.
pub(crate) const MAX_SIZE: i32 = 16_384;

/// What a length from the core may be off by, as it computes in `f32`.
const SLACK: f64 = 0.01;

/// How many physical pixels a logical one has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale(f64);

impl Scale {
    pub fn of(dpi: u32) -> Scale {
        Scale(f64::from(dpi) / 96.0)
    }

    /// An edge. All edges are rounded as positions in the window, so that
    /// neighbours meet and errors do not add up. The half counts as above also if
    /// the core is a little below it: a text at such a position would be a pixel
    /// too narrow otherwise.
    pub fn edge(self, position: f64) -> i32 {
        // All rows of a List at the largest scale of Windows, and room to add two.
        const LIMIT: f64 = (1 << 28) as f64;
        let edge = (position * self.0 + 0.5 + SLACK).floor();
        edge.clamp(-LIMIT, LIMIT) as i32
    }

    /// The least number of pixels that has a length.
    pub fn up(self, length: f64) -> i32 {
        let pixels = ((length - SLACK) * self.0).ceil();
        pixels.clamp(0.0, MAX_SIZE.into()) as i32
    }

    /// The pixels that a frame of this length has at least, wherever it is.
    pub fn down(self, length: f64) -> i32 {
        let pixels = ((length + SLACK) * self.0).floor();
        pixels.clamp(0.0, MAX_SIZE.into()) as i32
    }

    /// The physical pixel in which a place is, both counted from the corner of a control.
    #[cfg(feature = "host-input")]
    pub fn pixel(self, position: f64) -> i32 {
        (position * self.0 + SLACK).floor() as i32
    }

    pub fn logical(self, pixels: i32) -> f64 {
        f64::from(pixels) / self.0
    }
}
