//! What the tests of looks.rs share between the two programs.

use std::collections::HashMap;

/// How bright a colour is to the eye, from 0 to 1.
pub fn luminance(color: [u8; 3]) -> f64 {
    let [red, green, blue] = color.map(|part| {
        let part = f64::from(part) / 255.0;
        if part <= 0.040_45 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// What is behind the text in a part of a picture, and how far the pixel that
/// stands out most is from it: from 1, the same, to 21, white on black.
pub fn contrast(picture: &[Vec<[u8; 3]>], columns: std::ops::Range<usize>) -> ([u8; 3], f64) {
    // Without the edges, where a border is.
    let rows = &picture[3..picture.len() - 3];
    let pixels: Vec<[u8; 3]> = rows
        .iter()
        .flat_map(|row| row[columns.clone()].to_vec())
        .collect();
    let mut counts = HashMap::new();
    for pixel in &pixels {
        *counts.entry(*pixel).or_insert(0) += 1;
    }
    let (ground, _) = counts.into_iter().max_by_key(|(_, count)| *count).unwrap();
    let ratio = |pixel: &[u8; 3]| {
        let (one, other) = (luminance(*pixel), luminance(ground));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    };
    (ground, pixels.iter().map(ratio).fold(1.0, f64::max))
}
