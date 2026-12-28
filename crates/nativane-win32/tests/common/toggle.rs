//! What the tests of toggle.rs share between the two programs.

use crate::support::Ui;
use nativane_core::NodeId;
use nativane_win32::windows::Win32::Graphics::Gdi::{GetSysColor, SYS_COLOR_INDEX};

/// The columns at the right end of a picture, where the switch is.
pub fn switch(ui: &Ui, node: NodeId) -> Vec<Vec<[u8; 3]>> {
    let picture = ui.picture(node);
    let from = picture[0].len() - 40;
    picture.iter().map(|row| row[from..].to_vec()).collect()
}

pub fn differing(one: &[Vec<[u8; 3]>], other: &[Vec<[u8; 3]>]) -> usize {
    let pairs = one.iter().flatten().zip(other.iter().flatten());
    pairs.filter(|(one, other)| one != other).count()
}

/// A colour of the system, as a picture has it.
pub fn system(index: SYS_COLOR_INDEX) -> [u8; 3] {
    // SAFETY: takes a constant.
    let [red, green, blue, _] = unsafe { GetSysColor(index) }.to_le_bytes();
    [red, green, blue]
}

/// How many pixels around the switch of a Toggle have about this colour, at a
/// scale.
pub fn count(ui: &Ui, node: NodeId, color: [u8; 3], scale: usize) -> usize {
    let picture = ui.picture(node);
    let from = picture[0].len() - 40 * scale;
    let pixels = picture.iter().flat_map(|row| &row[from..]);
    let is_near = |pixel: &&[u8; 3]| pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 24);
    pixels.filter(is_near).count()
}
