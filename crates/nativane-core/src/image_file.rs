//! What the header of the file of an Image says, and what all backends do with it
//! in the same way: the size of the picture, its place in the frame, its turning.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;
use std::ops::Deref;
use std::rc::{Rc, Weak};

use exif::{In, Tag};
use imagesize::ImageType;

use crate::{Bytes, ImageFit, MeasureRequest, Rect, Size};

/// Why a file is no picture that an Image shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImageFileError {
    /// It begins like neither format.
    #[error("it is neither a PNG nor a JPEG")]
    Format,
    /// The header is cut off or damaged.
    #[error("its header is damaged")]
    Header,
    /// The header claims more than an Image shows.
    #[error(
        "it says that it has {width} by {height} pixels, and an Image shows at most {} on a \
         side and {} in all",
        ImageFile::MAX_SIDE,
        ImageFile::MAX_PIXELS
    )]
    TooLarge {
        /// The width in pixels.
        width: usize,
        /// The height in pixels.
        height: usize,
    },
    /// The header is fine, but the platform cannot decode what follows.
    #[error("what follows its header cannot be decoded")]
    Content,
}

/// What the header of a PNG or JPEG file says. The layout knows the size from it
/// before anything is decoded, on every platform the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageFile {
    width: u32,
    height: u32,
    /// As EXIF counts it, from 1 to 8.
    orientation: u8,
}

impl ImageFile {
    /// The most pixels that are decoded, which take four bytes each.
    pub const MAX_PIXELS: usize = 100_000_000;
    /// The most pixels on a side, which is what cairo can address.
    pub const MAX_SIDE: usize = 32_767;
    /// A picture with more pixels is to be decoded beside the thread of the
    /// interface: up to here it takes a few milliseconds.
    const MAX_QUICK_PIXELS: usize = 1_000_000;

    /// Reads the header of a file, and nothing after it.
    pub fn read(file: &[u8]) -> Result<ImageFile, ImageFileError> {
        let is_jpeg = match imagesize::image_type(file) {
            Ok(ImageType::Jpeg) => true,
            Ok(ImageType::Png) => false,
            _ => return Err(ImageFileError::Format),
        };
        let size = imagesize::blob_size(file).map_err(|_| ImageFileError::Header)?;
        let (width, height) = (size.width, size.height);
        if width == 0 || height == 0 {
            return Err(ImageFileError::Header);
        }
        // Compared like this, no product overflows.
        if width.max(height) > ImageFile::MAX_SIDE || width > ImageFile::MAX_PIXELS / height {
            return Err(ImageFileError::TooLarge { width, height });
        }
        let too_large = |_| ImageFileError::TooLarge { width, height };
        Ok(ImageFile {
            width: u32::try_from(width).map_err(too_large)?,
            height: u32::try_from(height).map_err(too_large)?,
            orientation: if is_jpeg { orientation(file) } else { 1 },
        })
    }

    /// Whether the picture lies on its side in the file.
    const fn is_on_its_side(self) -> bool {
        self.orientation > 4
    }

    /// The width and height in pixels as it is shown, after [`ImageFile::turn`].
    pub const fn shown(self) -> (u32, u32) {
        if self.is_on_its_side() {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// The width and height in pixels as it is stored, before [`ImageFile::turn`].
    pub const fn stored(self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Its size by nature: one pixel is one logical pixel.
    pub fn size(self) -> Size {
        let (width, height) = self.shown();
        Size {
            width: width.into(),
            height: height.into(),
        }
    }

    /// Whether decoding takes so long that it has to happen beside the thread of
    /// the interface.
    pub const fn is_slow(self) -> bool {
        self.width as usize * self.height as usize > ImageFile::MAX_QUICK_PIXELS
    }

    /// Answers a question of the layout. `None` is for an Image that shows nothing.
    pub fn measure(picture: Option<ImageFile>, request: MeasureRequest) -> Size {
        let Some(size) = picture.map(ImageFile::size) else {
            return Size::default();
        };
        match request {
            // It does not get narrower by itself, as an `<img>` does not.
            MeasureRequest::MinContent | MeasureRequest::MaxContent => size,
            MeasureRequest::Width(width) => Size {
                height: width * size.height / size.width,
                ..size
            },
        }
    }

    /// Where it lies in a frame of this size: for `cover` it may stick out, and is
    /// to be cut off there.
    pub fn place(self, fit: ImageFit, frame: Size) -> Rect {
        let size = self.size();
        let (across, down) = (frame.width / size.width, frame.height / size.height);
        let (across, down) = match fit {
            ImageFit::Contain => (across.min(down), across.min(down)),
            ImageFit::Cover => (across.max(down), across.max(down)),
            ImageFit::Fill => (across, down),
        };
        let (width, height) = (size.width * across, size.height * down);
        Rect {
            x: (frame.width - width) / 2.0,
            y: (frame.height - height) / 2.0,
            width,
            height,
        }
    }

    /// Whether the pixels have to go through [`ImageFile::turn`] after decoding.
    pub const fn is_turned(self) -> bool {
        self.orientation != 1
    }

    /// Turns pixels as the EXIF data of the file say, from [`ImageFile::stored`] to
    /// [`ImageFile::shown`]. A row follows the other without a gap; `None` if there
    /// are not as many as the header says.
    pub fn turn<P: Copy>(self, pixels: &[P]) -> Option<Vec<P>> {
        let (stored_width, stored_height) = (self.width as usize, self.height as usize);
        if pixels.len() != stored_width * stored_height {
            return None;
        }
        let (width, height) = self.shown();
        let (width, height) = (width as usize, height as usize);
        let mut turned = Vec::with_capacity(pixels.len());
        for y in 0..height {
            for x in 0..width {
                let (right, bottom) = (width - 1 - x, height - 1 - y);
                // Which stored pixel is shown here.
                let (column, row) = match self.orientation {
                    2 => (right, y),
                    3 => (right, bottom),
                    4 => (x, bottom),
                    5 => (y, x),
                    6 => (y, right),
                    7 => (bottom, right),
                    8 => (bottom, x),
                    _ => (x, y),
                };
                turned.push(pixels[row * stored_width + column]);
            }
        }
        Some(turned)
    }
}

/// The orientation in the EXIF data of a JPEG. Damaged data, or none, mean that it
/// is upright.
fn orientation(file: &[u8]) -> u8 {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(file));
    let field = exif.ok().and_then(|exif| {
        let field = exif.get_field(Tag::Orientation, In::PRIMARY)?;
        field.value.get_uint(0)
    });
    let orientation = field.and_then(|value| u8::try_from(value).ok());
    orientation
        .filter(|value| (1..=8).contains(value))
        .unwrap_or(1)
}

type Known<T> = Rc<RefCell<HashMap<Bytes, Weak<FileShown<T>>>>>;

/// What a backend has made of the files that its Images show at the moment, so
/// that a file is decoded once however many show it. It keeps none by itself.
#[derive(Debug)]
pub struct FilesShown<T>(Known<T>);

impl<T> Default for FilesShown<T> {
    fn default() -> FilesShown<T> {
        FilesShown(Rc::default())
    }
}

impl<T> FilesShown<T> {
    /// What was made of this file, or what `make` makes of it now.
    pub fn get(&self, file: &Bytes, make: impl FnOnce() -> T) -> Rc<FileShown<T>> {
        let known = self.0.borrow().get(file).and_then(Weak::upgrade);
        known.unwrap_or_else(|| {
            let picture = Rc::new(FileShown {
                picture: make(),
                file: file.clone(),
                known: Rc::clone(&self.0),
            });
            let mut known = self.0.borrow_mut();
            known.insert(file.clone(), Rc::downgrade(&picture));
            picture
        })
    }
}

/// One of [`FilesShown`]. It is forgotten with the last Image that has it.
#[derive(Debug)]
pub struct FileShown<T> {
    picture: T,
    file: Bytes,
    known: Known<T>,
}

impl<T> Deref for FileShown<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.picture
    }
}

impl<T> Drop for FileShown<T> {
    fn drop(&mut self) {
        self.known.borrow_mut().remove(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = include_bytes!("../../nativane-conformance/pictures/quarters.png");
    const JPEG: &[u8] = include_bytes!("../../nativane-conformance/pictures/quarters.jpg");

    fn claims(width: u32, height: u32) -> Vec<u8> {
        let mut file = PNG.to_vec();
        file[16..20].copy_from_slice(&width.to_be_bytes());
        file[20..24].copy_from_slice(&height.to_be_bytes());
        file
    }

    /// The JPEG with EXIF data that say only this.
    fn with_orientation(orientation: u8) -> Vec<u8> {
        let mut exif =
            b"\xff\xe1\x00\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
        [&JPEG[..2], &exif, &JPEG[2..]].concat()
    }

    #[test]
    fn a_header_says_the_size() {
        assert_eq!(ImageFile::read(PNG).unwrap().shown(), (40, 20));
        assert_eq!(ImageFile::read(JPEG).unwrap().shown(), (32, 16));
    }

    #[test]
    fn a_file_that_is_no_picture_is_refused() {
        for file in [
            &b""[..],
            b"\x89",
            b"GIF89a\x01\0\x01\0\0\0\0",
            b"<svg/>",
            &[0; 64],
        ] {
            assert_eq!(ImageFile::read(file), Err(ImageFileError::Format));
        }
        // Wherever a file ends, there is an answer.
        for file in [PNG, JPEG, &with_orientation(6)] {
            for end in 0..file.len() {
                let _ = ImageFile::read(&file[..end]);
            }
        }
        assert_eq!(ImageFile::read(&PNG[..12]), Err(ImageFileError::Header));
        assert_eq!(ImageFile::read(&claims(0, 5)), Err(ImageFileError::Header));
    }

    #[test]
    fn a_picture_has_a_largest_size() {
        assert!(ImageFile::read(&claims(8_000, 8_000)).is_ok());
        assert!(ImageFile::read(&claims(10_000, 10_000)).is_ok());
        assert!(ImageFile::read(&claims(32_767, 3_000)).is_ok());
        for (width, height) in [
            (100_000, 100_000),
            (10_001, 10_000),
            (32_768, 1),
            (1, 32_768),
            (u32::MAX, u32::MAX),
        ] {
            let error = ImageFile::read(&claims(width, height)).unwrap_err();
            assert!(matches!(error, ImageFileError::TooLarge { .. }), "{error}");
        }
    }

    /// `F` lies in the file as a camera has stored it, and all are upright then.
    #[test]
    fn a_turned_jpeg_is_set_upright() {
        // Two by three, as shown.
        let upright = [1, 2, 3, 4, 5, 6];
        let stored: [[i32; 6]; 8] = [
            [1, 2, 3, 4, 5, 6],
            [2, 1, 4, 3, 6, 5],
            [6, 5, 4, 3, 2, 1],
            [5, 6, 3, 4, 1, 2],
            [1, 3, 5, 2, 4, 6],
            [2, 4, 6, 1, 3, 5],
            [6, 4, 2, 5, 3, 1],
            [5, 3, 1, 6, 4, 2],
        ];
        for (orientation, stored) in (1..).zip(stored) {
            let read = ImageFile::read(&with_orientation(orientation)).unwrap();
            assert_eq!(read.orientation, orientation);
            assert_eq!(read.stored(), (32, 16));
            let is_on_its_side = orientation > 4;
            assert_eq!(read.shown() == (16, 32), is_on_its_side);
            let (width, height) = if is_on_its_side { (3, 2) } else { (2, 3) };
            let small = ImageFile {
                width,
                height,
                orientation,
            };
            assert_eq!(small.turn(&stored).unwrap(), upright, "{orientation}");
        }
        assert_eq!(
            ImageFile::read(&with_orientation(9)).unwrap().orientation,
            1
        );
        let picture = ImageFile::read(JPEG).unwrap();
        assert_eq!(picture.turn(&[0; 3]), None);
    }

    #[test]
    fn fit_decides_in_a_frame_of_other_proportions() {
        let picture = ImageFile::read(PNG).unwrap();
        let place = |fit, width, height| {
            let place = picture.place(fit, Size { width, height });
            [place.x, place.y, place.width, place.height]
        };
        assert_eq!(
            place(ImageFit::Contain, 100.0, 100.0),
            [0.0, 25.0, 100.0, 50.0]
        );
        assert_eq!(
            place(ImageFit::Contain, 100.0, 10.0),
            [40.0, 0.0, 20.0, 10.0]
        );
        assert_eq!(
            place(ImageFit::Cover, 100.0, 100.0),
            [-50.0, 0.0, 200.0, 100.0]
        );
        assert_eq!(
            place(ImageFit::Cover, 100.0, 10.0),
            [0.0, -20.0, 100.0, 50.0]
        );
        assert_eq!(place(ImageFit::Fill, 100.0, 10.0), [0.0, 0.0, 100.0, 10.0]);
        assert_eq!(place(ImageFit::Contain, 0.0, 10.0), [0.0, 5.0, 0.0, 0.0]);
    }

    #[test]
    fn a_file_is_made_into_something_once_while_it_is_shown() {
        let (pictures, mut made) = (FilesShown::default(), 0);
        let mut get = |file: &[u8]| {
            pictures.get(&Bytes::from(file), || {
                made += 1;
                made
            })
        };
        let (first, second, other) = (get(b"a"), get(b"a"), get(b"b"));
        assert_eq!([**first, **second, **other], [1, 1, 2]);
        drop(first);
        assert_eq!(**get(b"a"), 1);
        drop(second);
        assert_eq!(**get(b"a"), 3);
        assert_eq!(pictures.0.borrow().len(), 1);
    }

    #[test]
    fn a_message_has_only_the_length_of_a_file() {
        let value = crate::Value::from(Bytes::from(PNG));
        assert_eq!(format!("{value:?}"), "Bytes(<112 bytes>)");
    }
}
