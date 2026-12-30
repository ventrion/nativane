//! Pictures in memory, as PNG files.

use std::fs::File;
use std::io::{BufWriter, Read};
use std::path::Path;

use super::Result;

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Rect {
    pub fn right(self) -> i64 {
        self.x + self.w
    }

    pub fn bottom(self) -> i64 {
        self.y + self.h
    }

    fn contains(self, x: i64, y: i64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn union(self, other: Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect {
            x,
            y,
            w: self.right().max(other.right()) - x,
            h: self.bottom().max(other.bottom()) - y,
        }
    }
}

/// RGBA, row by row.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: i64,
    pub height: i64,
    pub rgba: Vec<u8>,
}

impl Picture {
    pub fn empty(width: i64, height: i64) -> Picture {
        Picture {
            width,
            height,
            rgba: vec![0; (width.max(0) * height.max(0) * 4) as usize],
        }
    }

    fn at(&self, x: i64, y: i64) -> usize {
        ((y * self.width + x) * 4) as usize
    }

    /// `area` of this picture, transparent where `keep` has no rectangle or
    /// the picture ends.
    pub fn cut(&self, area: Rect, keep: &[Rect]) -> Picture {
        let mut cut = Picture::empty(area.w, area.h);
        for y in 0..area.h {
            for x in 0..area.w {
                let (from_x, from_y) = (area.x + x, area.y + y);
                let is_inside =
                    from_x >= 0 && from_y >= 0 && from_x < self.width && from_y < self.height;
                if is_inside && keep.iter().any(|rect| rect.contains(from_x, from_y)) {
                    let (from, to) = (self.at(from_x, from_y), cut.at(x, y));
                    cut.rgba[to..to + 4].copy_from_slice(&self.rgba[from..from + 4]);
                }
            }
        }
        cut
    }

    /// What two pictures of the same screen show, in front of black and in
    /// front of white: how opaque each pixel is, and its colour. Black text is
    /// black in both, what is not there is black in one and white in the other.
    /// A background adds the same to red, green and blue. What differs otherwise
    /// has moved between the two, as the bar of a ProgressBar without an end, and
    /// is as in front of black.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn against(mut black: Picture, white: &Picture) -> Picture {
        let pixels = black.rgba.as_chunks_mut::<4>().0.iter_mut();
        for (dark, light) in pixels.zip(white.rgba.as_chunks::<4>().0) {
            // How much of the background comes through.
            let added =
                [0, 1, 2].map(|channel| i32::from(light[channel]) - i32::from(dark[channel]));
            let (least, most) = (added.into_iter().min(), added.into_iter().max());
            let (least, most) = (least.unwrap_or(0), most.unwrap_or(0));
            // A compositor rounds.
            let through = if most - least > 3 {
                0
            } else {
                added.into_iter().sum()
            };
            let alpha = (255 - (through + 1) / 3).clamp(0, 255);
            for channel in &mut dark[..3] {
                let colour = (i32::from(*channel) * 255 + alpha / 2) / alpha.max(1);
                *channel = colour.min(255) as u8;
            }
            dark[3] = alpha as u8;
        }
        black
    }

    /// Puts `top` on this picture, with its left upper corner at `x` and `y`.
    pub fn put(&mut self, top: &Picture, x: i64, y: i64) {
        for (from_x, from_y) in
            (0..top.height).flat_map(|line| (0..top.width).map(move |x| (x, line)))
        {
            let (to_x, to_y) = (x + from_x, y + from_y);
            if to_x < 0 || to_y < 0 || to_x >= self.width || to_y >= self.height {
                continue;
            }
            let (from, to) = (top.at(from_x, from_y), self.at(to_x, to_y));
            let over = u32::from(top.rgba[from + 3]);
            let under = u32::from(self.rgba[to + 3]) * (255 - over) / 255;
            let alpha = over + under;
            if alpha == 0 {
                continue;
            }
            for channel in 0..3 {
                let mixed = u32::from(top.rgba[from + channel]) * over
                    + u32::from(self.rgba[to + channel]) * under;
                self.rgba[to + channel] = (mixed / alpha) as u8;
            }
            self.rgba[to + 3] = alpha as u8;
        }
    }

    /// `top` above `bottom`, both at the left.
    pub fn stack(top: &Picture, bottom: &Picture) -> Picture {
        let width = top.width.max(bottom.width);
        let mut both = Picture::empty(width, top.height + bottom.height);
        for (picture, first) in [(top, 0), (bottom, top.height)] {
            for y in 0..picture.height {
                let (from, to) = (picture.at(0, y), both.at(0, first + y));
                let length = (picture.width * 4) as usize;
                both.rgba[to..to + length].copy_from_slice(&picture.rgba[from..from + length]);
            }
        }
        both
    }

    pub fn read(source: impl Read) -> Result<Picture> {
        let mut bytes = Vec::new();
        let mut source = source;
        source.read_to_end(&mut bytes)?;
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(
            png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
        );
        let mut reader = decoder.read_info()?;
        let size = reader
            .output_buffer_size()
            .ok_or("the picture is too large")?;
        let mut data = vec![0; size];
        let info = reader.next_frame(&mut data)?;
        data.truncate(info.buffer_size());
        let rgba = match info.color_type {
            png::ColorType::Rgba => data,
            png::ColorType::GrayscaleAlpha => data
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]])
                .collect(),
            other => return Err(format!("a picture of the type {other:?}").into()),
        };
        Ok(Picture {
            width: info.width.into(),
            height: info.height.into(),
            rgba,
        })
    }

    /// Writes the file as small as this encoder can, without loss.
    pub fn write(&self, path: &Path) -> Result<()> {
        self.write_with(path, png::Compression::High, png::Filter::Adaptive)
    }

    /// The same in a larger file, for the many of a recording.
    pub fn write_quickly(&self, path: &Path) -> Result<()> {
        self.write_with(path, png::Compression::Fastest, png::Filter::Up)
    }

    fn write_with(
        &self,
        path: &Path,
        compression: png::Compression,
        filter: png::Filter,
    ) -> Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let file = BufWriter::new(File::create(path)?);
        let mut encoder = png::Encoder::new(file, self.width as u32, self.height as u32);
        let is_opaque = self
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255);
        let data: Vec<u8> = if is_opaque {
            encoder.set_color(png::ColorType::Rgb);
            self.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|pixel| &pixel[..3])
                .copied()
                .collect()
        } else {
            encoder.set_color(png::ColorType::Rgba);
            self.rgba.clone()
        };
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(compression);
        encoder.set_filter(filter);
        encoder.write_header()?.write_image_data(&data)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Picture;

    fn row(pixels: &[[u8; 3]]) -> Picture {
        let rgba = pixels.iter().flat_map(|&[r, g, b]| [r, g, b, 255]);
        Picture {
            width: pixels.len() as i64,
            height: 1,
            rgba: rgba.collect(),
        }
    }

    #[test]
    fn black_is_not_taken_for_what_is_not_there() {
        // Black text, the screen behind everything, half a shadow and a grey.
        // The last one is a blue bar that has moved on.
        let black = row(&[[0; 3], [0; 3], [0; 3], [30, 60, 90], [53, 132, 228]]);
        let white = row(&[[0; 3], [255; 3], [127; 3], [30, 60, 90], [222, 222, 218]]);
        let seen = Picture::against(black, &white);
        assert_eq!(
            seen.rgba,
            [
                [0, 0, 0, 255],
                [0, 0, 0, 0],
                [0, 0, 0, 128],
                [30, 60, 90, 255],
                [53, 132, 228, 255]
            ]
            .concat()
        );
    }
}
