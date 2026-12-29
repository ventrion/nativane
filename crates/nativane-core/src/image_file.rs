//! What the header of the file of an Image says, and what all backends do with it
//! in the same way: the size of the picture, its place in the frame, its turning.

use std::cell::{Cell, Ref, RefCell};
use std::collections::HashMap;
use std::io::Cursor;
use std::ops::Deref;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{self, Arc, Condvar, Mutex, PoisonError};

use exif::{In, Tag};
use imagesize::ImageType;

use crate::{Bytes, ImageFit, MeasureRequest, NodeId, Rect, Size};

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
    /// The header is fine, but there is no memory for the picture. Not every
    /// platform tells this apart from [`ImageFileError::Content`].
    #[error("there is not enough memory for its picture")]
    Memory,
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
    /// interface: up to here it takes about 10 ms.
    const MAX_QUICK_PIXELS: usize = 300_000;

    /// Reads the header of a file, once however often it is asked for a file and
    /// its copies.
    pub fn read(file: &Bytes) -> Result<ImageFile, ImageFileError> {
        file.picture(ImageFile::parse)
    }

    fn parse(file: &[u8]) -> Result<ImageFile, ImageFileError> {
        let (size, orientation) = match imagesize::image_type(file) {
            Ok(ImageType::Jpeg) => {
                let header = jpeg_header(file);
                (imagesize::blob_size(&header), orientation(&header))
            }
            Ok(ImageType::Png) => (imagesize::blob_size(file), 1),
            _ => return Err(ImageFileError::Format),
        };
        let size = size.map_err(|_| ImageFileError::Header)?;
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
            orientation,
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

    /// Turns pixels of `N` bytes as the EXIF data of the file say, from
    /// [`ImageFile::stored`] to [`ImageFile::shown`]. `stride` is how many bytes
    /// after a row the next one begins. In the result a row follows the other
    /// without a gap. `None` if there are fewer than the header says, or if there
    /// is no memory for the result.
    pub fn turn<const N: usize>(self, pixels: &[u8], stride: usize) -> Option<Vec<u8>> {
        let (stored_width, stored_height) = (self.width as usize, self.height as usize);
        let row = stored_width * N;
        if stride < row || pixels.len() < stride * (stored_height - 1) + row {
            return None;
        }
        let (width, height) = self.shown();
        let (width, height) = (width as usize, height as usize);
        let mut turned = Vec::new();
        turned.try_reserve_exact(width * height * N).ok()?;
        turned.resize(width * height * N, 0);
        // In squares, as the pixels of a column lie far from each other in the file.
        const SIDE: usize = 32;
        for top in (0..height).step_by(SIDE) {
            for left in (0..width).step_by(SIDE) {
                for y in top..height.min(top + SIDE) {
                    for x in left..width.min(left + SIDE) {
                        let (right, bottom) = (width - 1 - x, height - 1 - y);
                        // Which stored pixel is shown here.
                        let (column, line) = match self.orientation {
                            2 => (right, y),
                            3 => (right, bottom),
                            4 => (x, bottom),
                            5 => (y, x),
                            6 => (y, right),
                            7 => (bottom, right),
                            8 => (bottom, x),
                            _ => (x, y),
                        };
                        let (to, from) = ((y * width + x) * N, line * stride + column * N);
                        turned[to..to + N].copy_from_slice(&pixels[from..from + N]);
                    }
                }
            }
        }
        Some(turned)
    }
}

/// What a JPEG says before its pixels: its segments up to the first scan, without
/// the fill bytes that may stand before a marker and that `imagesize` does not know.
/// So nobody looks for a marker among the pixels, which may be many.
fn jpeg_header(file: &[u8]) -> Vec<u8> {
    const START_OF_SCAN: u8 = 0xda;
    let (start, mut rest) = file.split_at(2);
    let mut header = start.to_vec();
    while let [0xff, after @ ..] = rest {
        let [marker, high, low, ..] = *after else {
            break;
        };
        if marker == 0xff {
            rest = after;
            continue;
        }
        if marker == START_OF_SCAN {
            break;
        }
        let end = 2 + usize::from(u16::from_be_bytes([high, low]));
        let (segment, others) = rest.split_at(end.min(rest.len()));
        header.extend(segment);
        rest = others;
    }
    header
}

/// The orientation in the EXIF data of a JPEG. Damaged data, or none, mean that it
/// is upright, but only the field itself has to be good: a browser does not look at
/// the others, and programs that edit photos leave some of them damaged.
fn orientation(header: &[u8]) -> u8 {
    /// The EXIF data are the first segment, or the second.
    const MOST: usize = 1024 * 1024;
    let mut header = Cursor::new(&header[..header.len().min(MOST)]);
    let exif = exif::Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut header)
        .or_else(|error| error.distill_partial_result(|_| ()));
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

/// What has become of the content of a file so far.
#[derive(Debug)]
enum State<T> {
    Decoding,
    Shown(T),
    Broken(ImageFileError),
}

/// A file that at least one Image shows, and what the platform has decoded it into.
#[derive(Debug)]
pub struct DecodedFile<T> {
    header: Option<ImageFile>,
    state: RefCell<State<T>>,
    /// The Images that wait for it. Some may have another file by now, or be gone.
    waiting: RefCell<Vec<NodeId>>,
    /// Goes with this, so another thread learns from it whether anybody waits.
    wanted: Arc<()>,
}

/// The file that an Image shows, which others may show as well.
pub type ShownFile<T> = Rc<FileShown<DecodedFile<T>>>;

impl<T> DecodedFile<T> {
    /// The picture as the layout sees it: none if nothing is shown.
    pub fn picture(&self) -> Option<ImageFile> {
        self.header.filter(|_| !self.has_failed())
    }

    /// What there is to be drawn, once it is decoded.
    pub fn decoded(&self) -> Option<Ref<'_, T>> {
        let shown = Ref::filter_map(self.state.borrow(), |state| match state {
            State::Shown(decoded) => Some(decoded),
            State::Decoding | State::Broken(_) => None,
        });
        shown.ok()
    }

    /// Whether another thread still works on it.
    pub fn is_decoding(&self) -> bool {
        matches!(*self.state.borrow(), State::Decoding)
    }

    /// Why there is no picture although the header is fine, see
    /// [`Backend::decode_error`](crate::Backend::decode_error).
    pub fn decode_error(&self) -> Option<ImageFileError> {
        match *self.state.borrow() {
            State::Broken(error) => self.header.map(|_| error),
            State::Decoding | State::Shown(_) => None,
        }
    }

    fn has_failed(&self) -> bool {
        matches!(*self.state.borrow(), State::Broken(_))
    }

    /// Alive for as long as anybody shows the file, which another thread can ask
    /// before it decodes it.
    pub fn wanted(&self) -> sync::Weak<()> {
        Arc::downgrade(&self.wanted)
    }

    /// The other thread is done with it. Returns the Images that have waited, some
    /// of which may show another file by now.
    pub fn arrive(&self, decoded: Result<T, ImageFileError>) -> Vec<NodeId> {
        self.state.replace(State::of(decoded));
        self.waiting.take()
    }
}

impl<T> State<T> {
    fn of(decoded: Result<T, ImageFileError>) -> State<T> {
        decoded.map_or_else(State::Broken, State::Shown)
    }
}

impl<T> FilesShown<DecodedFile<T>> {
    /// What an Image shows that gets this file; `None` without one. A small picture
    /// that no other Image shows is decoded by `now`. A large one goes to `beside`,
    /// which has another thread decode it, for [`DecodedFile::arrive`] on this one.
    pub fn show(
        &self,
        node: NodeId,
        file: &Bytes,
        now: impl FnOnce(ImageFile) -> Result<T, ImageFileError>,
        beside: impl FnOnce(ImageFile, Weak<FileShown<DecodedFile<T>>>),
    ) -> Option<ShownFile<T>> {
        if file.is_empty() {
            return None;
        }
        let mut is_new = false;
        let shown = self.get(file, || {
            is_new = true;
            let header = ImageFile::read(file);
            let state = match header {
                Err(error) => State::Broken(error),
                Ok(header) if header.is_slow() => State::Decoding,
                Ok(header) => State::of(now(header)),
            };
            DecodedFile {
                header: header.ok(),
                state: RefCell::new(state),
                waiting: RefCell::default(),
                wanted: Arc::default(),
            }
        });
        if shown.is_decoding() {
            shown.waiting.borrow_mut().push(node);
            if is_new && let Some(header) = shown.header {
                beside(header, Rc::downgrade(&shown));
            }
        }
        Some(shown)
    }
}

/// Lets two threads decode at a time. A second one nearly halves the wait for a
/// screen of photos, more add little, and each needs memory for a whole picture.
#[derive(Debug)]
struct Turns {
    free: Mutex<usize>,
    freed: Condvar,
}

impl Default for Turns {
    fn default() -> Turns {
        Turns {
            free: Mutex::new(2),
            freed: Condvar::new(),
        }
    }
}

impl Turns {
    /// Waits for a turn, which lasts as long as what is returned.
    fn take(&self) -> Turn<'_> {
        // Nothing panics while the number is locked.
        let free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let free = self.freed.wait_while(free, |free| *free == 0);
        *free.unwrap_or_else(PoisonError::into_inner) -= 1;
        Turn(self)
    }
}

struct Turn<'a>(&'a Turns);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
}

/// What a thread has decoded, with the number that it was started with.
type Arrived<T> = (u64, Result<T, ImageFileError>);

/// What a thread has to say of a picture. It says it when it is dropped, so also if
/// the decoder panics, or if there is no thread.
struct Answer<T, W: Fn()> {
    number: u64,
    decoded: Result<T, ImageFileError>,
    sender: Sender<Arrived<T>>,
    wake: W,
}

impl<T, W: Fn()> Drop for Answer<T, W> {
    fn drop(&mut self) {
        let decoded = std::mem::replace(&mut self.decoded, Err(ImageFileError::Content));
        // It fails if the backend is gone, and nobody waits then.
        let _ = self.sender.send((self.number, decoded));
        (self.wake)();
    }
}

/// The files of all Images of a backend whose platform has no threads of its own to
/// decode on, and no way back from them but a message.
#[derive(Debug)]
pub struct Pictures<T> {
    files: FilesShown<DecodedFile<T>>,
    /// Those that a thread decodes. Nobody may show some of them any more.
    decoding: RefCell<HashMap<u64, Weak<FileShown<DecodedFile<T>>>>>,
    next: Cell<u64>,
    sender: Sender<Arrived<T>>,
    receiver: Receiver<Arrived<T>>,
    /// The threads that decode take turns, as a List that is scrolled fast asks
    /// for many.
    turns: Arc<Turns>,
}

impl<T> Default for Pictures<T> {
    fn default() -> Pictures<T> {
        let (sender, receiver) = channel();
        Pictures {
            files: FilesShown::default(),
            decoding: RefCell::default(),
            next: Cell::new(0),
            sender,
            receiver,
            turns: Arc::default(),
        }
    }
}

impl<T: Send + 'static> Pictures<T> {
    /// As [`FilesShown::show`], but `beside` runs on a thread of its own, two at a
    /// time, and not at all if nobody shows the file when its turn comes. Then
    /// `wake` has the backend call [`Pictures::take`], from that thread in most cases.
    pub fn show(
        &self,
        node: NodeId,
        file: &Bytes,
        now: impl FnOnce(ImageFile) -> Result<T, ImageFileError>,
        beside: impl FnOnce(ImageFile) -> Result<T, ImageFileError> + Send + 'static,
        wake: impl Fn() + Clone + Send + 'static,
    ) -> Option<ShownFile<T>> {
        self.files.show(node, file, now, |header, shown| {
            let number = self.next.get();
            self.next.set(number + 1);
            let wanted = shown.upgrade().map(|shown| shown.wanted());
            let wanted = wanted.unwrap_or_default();
            self.decoding.borrow_mut().insert(number, shown);
            let turns = Arc::clone(&self.turns);
            let answer = Answer {
                number,
                // Without memory for a thread there is none for the picture.
                decoded: Err(ImageFileError::Memory),
                sender: self.sender.clone(),
                wake: wake.clone(),
            };
            let work = move || {
                let mut answer = answer;
                let _turn = turns.take();
                if wanted.strong_count() > 0 {
                    answer.decoded = Err(ImageFileError::Content);
                    answer.decoded = beside(header);
                }
            };
            // If it fails, `work` is dropped, and its answer with it.
            let _ = std::thread::Builder::new().spawn(work);
        })
    }

    /// Takes what the threads have decoded, and returns the Images that have waited for
    /// it. Some may show another file by now, or be gone.
    pub fn take(&self) -> Vec<NodeId> {
        let mut waiting = Vec::new();
        while let Ok((number, decoded)) = self.receiver.try_recv() {
            let file = self.decoding.borrow_mut().remove(&number);
            if let Some(file) = file.and_then(|file| file.upgrade()) {
                waiting.extend(file.arrive(decoded));
            }
        }
        waiting
    }

    /// Whether a thread decodes something, so that an Image may wait for it.
    pub fn is_decoding(&self) -> bool {
        !self.decoding.borrow().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;

    const PNG: &[u8] = include_bytes!("../../nativane-conformance/pictures/quarters.png");
    const JPEG: &[u8] = include_bytes!("../../nativane-conformance/pictures/quarters.jpg");

    fn node(number: u64) -> NodeId {
        NodeId::from_u64(number).unwrap()
    }

    fn read(file: &[u8]) -> Result<ImageFile, ImageFileError> {
        ImageFile::read(&Bytes::from(file))
    }

    fn claims(width: u32, height: u32) -> Vec<u8> {
        let mut file = PNG.to_vec();
        file[16..20].copy_from_slice(&width.to_be_bytes());
        file[20..24].copy_from_slice(&height.to_be_bytes());
        file
    }

    /// The JPEG with something after its first marker.
    fn with(added: &[u8]) -> Vec<u8> {
        [&JPEG[..2], added, &JPEG[2..]].concat()
    }

    /// The JPEG with EXIF data that say only this.
    fn with_orientation(orientation: u8) -> Vec<u8> {
        with_fields(&[[1, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0]])
    }

    /// The JPEG with EXIF data that have these fields.
    fn with_fields(fields: &[[u8; 12]]) -> Vec<u8> {
        let count = u8::try_from(fields.len()).unwrap();
        let exif = [
            &b"Exif\0\0MM\0*\0\0\0\x08\0"[..],
            &[count],
            fields.as_flattened(),
            &[0; 4],
        ]
        .concat();
        let length = u8::try_from(exif.len() + 2).unwrap();
        with(&[&[0xff, 0xe1, 0, length][..], &exif].concat())
    }

    #[test]
    fn a_header_says_the_size() {
        assert_eq!(read(PNG).unwrap().shown(), (40, 20));
        assert_eq!(read(JPEG).unwrap().shown(), (32, 16));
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
            assert_eq!(read(file), Err(ImageFileError::Format));
        }
        // Wherever a file ends, there is an answer.
        for file in [PNG, JPEG, &with_orientation(6)] {
            for end in 0..file.len() {
                let _ = read(&file[..end]);
            }
        }
        assert_eq!(read(&PNG[..12]), Err(ImageFileError::Header));
        assert_eq!(read(&claims(0, 5)), Err(ImageFileError::Header));
    }

    #[test]
    fn a_picture_has_a_largest_size() {
        assert!(read(&claims(8_000, 8_000)).is_ok());
        assert!(read(&claims(10_000, 10_000)).is_ok());
        assert!(read(&claims(32_767, 3_000)).is_ok());
        for (width, height) in [
            (100_000, 100_000),
            (10_001, 10_000),
            (32_768, 1),
            (1, 32_768),
            (u32::MAX, u32::MAX),
        ] {
            let error = read(&claims(width, height)).unwrap_err();
            assert!(matches!(error, ImageFileError::TooLarge { .. }), "{error}");
        }
    }

    /// `F` lies in the file as a camera has stored it, and all are upright then.
    #[test]
    fn a_turned_jpeg_is_set_upright() {
        // Two by three, as shown.
        let pixels = |numbers: [u8; 6]| numbers.map(|n| [n, n + 10, n + 20, n + 30]);
        let upright = pixels([1, 2, 3, 4, 5, 6]);
        let stored: [[u8; 6]; 8] = [
            [1, 2, 3, 4, 5, 6],
            [2, 1, 4, 3, 6, 5],
            [6, 5, 4, 3, 2, 1],
            [5, 6, 3, 4, 1, 2],
            [1, 3, 5, 2, 4, 6],
            [2, 4, 6, 1, 3, 5],
            [6, 4, 2, 5, 3, 1],
            [5, 3, 1, 6, 4, 2],
        ];
        for (orientation, stored) in (1..).zip(stored.map(pixels)) {
            let read = read(&with_orientation(orientation)).unwrap();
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
            // Four bytes a pixel, and three more after each row.
            let row = width as usize;
            let bytes: Vec<u8> = stored
                .chunks(row)
                .flat_map(|row| [row.as_flattened(), &[9; 3]].concat())
                .collect();
            let turned = small.turn::<4>(&bytes, row * 4 + 3).unwrap();
            assert_eq!(turned, upright.as_flattened(), "{orientation}");
            // The last row may end with its pixels.
            assert!(
                small
                    .turn::<4>(&bytes[..bytes.len() - 3], row * 4 + 3)
                    .is_some()
            );
            assert_eq!(
                small.turn::<4>(&bytes[..bytes.len() - 4], row * 4 + 3),
                None
            );
            assert_eq!(small.turn::<4>(&bytes, row * 4 - 1), None);
        }
        assert_eq!(read(&with_orientation(9)).unwrap().orientation, 1);
    }

    /// Its rows and columns are longer than the squares in which it is turned.
    #[test]
    fn a_large_jpeg_is_turned_as_a_whole() {
        let number = |column: u32, row: u32| (row * 100 + column).to_le_bytes();
        let stored: Vec<u8> = (0..70)
            .flat_map(|row| (0..100).flat_map(move |column| number(column, row)))
            .collect();
        let picture = ImageFile {
            width: 100,
            height: 70,
            orientation: 6,
        };
        // The first column of the file, from below, is the first row.
        let expected: Vec<u8> = (0..100)
            .flat_map(|column| (0..70).rev().flat_map(move |row| number(column, row)))
            .collect();
        assert!(picture.turn::<4>(&stored, 400).unwrap() == expected);
    }

    /// Programs that edit photos leave such data, and browsers turn the picture.
    #[test]
    fn damage_beside_the_orientation_does_not_count() {
        let orientation = [1, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0];
        // A text that lies behind the end, EXIF data that do too, and an entry of
        // no type.
        let text = [1, 0x0f, 0, 2, 0, 0, 0, 90, 0, 0, 0xff, 0];
        let private = [0x87, 0x69, 0, 4, 0, 0, 0, 1, 0, 0, 0xff, 0];
        let unknown = [0xff; 12];
        for damaged in [text, private, unknown] {
            for fields in [[damaged, orientation], [orientation, damaged]] {
                let picture = read(&with_fields(&fields)).unwrap();
                assert_eq!(picture.shown(), (16, 32), "{fields:?}");
            }
        }
        // The next directory, that of the thumbnail, lies behind the end.
        let mut file = with_orientation(6);
        let next = 2 + 4 + 6 + 8 + 2 + 12;
        file[next..next + 4].copy_from_slice(&[0, 0, 0xff, 0]);
        assert_eq!(read(&file).unwrap().shown(), (16, 32));
    }

    #[test]
    fn a_marker_may_have_fill_bytes_before_it() {
        for file in [JPEG.to_vec(), with_orientation(6)] {
            let without = read(&file).unwrap();
            // Before each segment, as each is found by the length of the last.
            let mut filled = vec![0xff, 0xd8];
            let mut at = 2;
            while file[at + 1] != 0xda {
                filled.extend([0xff; 3]);
                let end = at + 2 + usize::from(u16::from_be_bytes([file[at + 2], file[at + 3]]));
                filled.extend(&file[at..end]);
                at = end;
            }
            filled.extend(&file[at..]);
            assert_eq!(read(&filled), Ok(without));
        }
    }

    /// What follows the header may look like more headers, for many megabytes.
    #[test]
    fn nothing_is_read_after_the_header() {
        let scan = JPEG.windows(2).position(|two| two == [0xff, 0xda]).unwrap();
        assert_eq!(jpeg_header(JPEG), JPEG[..scan]);
        let long = [JPEG, &[0xff, 1].repeat(1_000_000)].concat();
        assert_eq!(jpeg_header(&long), JPEG[..scan]);
        assert_eq!(read(&long), read(JPEG));
        // An orientation there is none of this picture.
        let late = [&JPEG[..scan], &with_orientation(6)[2..]].concat();
        assert_eq!(read(&late).unwrap().shown(), (16, 32));
        let too_late = [JPEG, &with_orientation(6)].concat();
        assert_eq!(read(&too_late).unwrap().shown(), (32, 16));
    }

    #[test]
    fn a_header_is_read_once() {
        let file = Bytes::from(PNG);
        let picture = ImageFile::read(&file).unwrap();
        let again = file.clone().picture(|_| panic!("it was read before"));
        assert_eq!(again, Ok(picture));
    }

    #[test]
    fn fit_decides_in_a_frame_of_other_proportions() {
        let picture = read(PNG).unwrap();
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
    fn a_large_picture_is_decoded_beside_once() {
        let [first, second] = [1, 2].map(node);
        let files = FilesShown::<DecodedFile<u8>>::default();
        let show = |node, file: &[u8]| {
            let mut asked = None;
            let file = Bytes::from(file);
            let shown = files.show(node, &file, |_| Ok(1), |_, file| asked = Some(file));
            (shown, asked)
        };
        assert!(show(first, b"").0.is_none());
        let (small, asked) = show(first, PNG);
        assert!(asked.is_none());
        assert_eq!(small.unwrap().decoded().as_deref(), Some(&1));
        let (none, _) = show(first, b"text");
        let none = none.unwrap();
        // The header says so already.
        assert!(none.decode_error().is_none() && !none.is_decoding() && none.picture().is_none());

        let large = claims(1_000, 1_000);
        let (shown, asked) = show(first, &large);
        let (shown, asked) = (shown.unwrap(), asked.unwrap());
        let (other, again) = show(second, &large);
        assert!(again.is_none(), "it is decoded twice");
        assert!(shown.is_decoding() && shown.decoded().is_none());
        assert_eq!(shown.picture().unwrap().shown(), (1_000, 1_000));
        let arrived = asked.upgrade().unwrap();
        assert_eq!(arrived.arrive(Err(ImageFileError::Memory)), [first, second]);
        drop(arrived);
        assert_eq!(shown.decode_error(), Some(ImageFileError::Memory));
        assert!(shown.picture().is_none());
        let wanted = shown.wanted();
        drop((shown, other));
        assert!(asked.upgrade().is_none(), "nobody shows it");
        assert_eq!(wanted.strong_count(), 0);
    }

    #[test]
    fn threads_decode_what_is_large() {
        let pictures = Pictures::<u8>::default();
        let (sender, woken) = channel();
        let show = |number, file: Vec<u8>, result| {
            let sender = sender.clone();
            pictures.show(
                node(number),
                &Bytes::from(file),
                |_| Err(ImageFileError::Content),
                move |_| result,
                move || sender.send(()).unwrap(),
            )
        };
        let good = show(1, claims(1_000, 1_000), Ok(1)).unwrap();
        let broken = show(2, claims(1_000, 1_001), Err(ImageFileError::Memory)).unwrap();
        // Nobody shows it when it arrives.
        drop(show(3, claims(1_000, 1_002), Ok(3)));
        assert!(pictures.is_decoding() && good.is_decoding());
        (0..3).for_each(|_| woken.recv().unwrap());
        let mut waiting = pictures.take();
        waiting.sort();
        assert_eq!(waiting, [1, 2].map(node));
        assert_eq!(good.decoded().as_deref(), Some(&1));
        assert_eq!(broken.decode_error(), Some(ImageFileError::Memory));
        assert!(!pictures.is_decoding());
    }

    /// Longer than any step takes, so that a test fails instead of waiting for ever.
    const SOON: Duration = Duration::from_secs(30);

    /// A hundred rows of a List with large photos scroll past: only two are decoded at
    /// a time, and those that are gone before their turn are not decoded at all.
    #[test]
    fn large_pictures_take_turns_and_abandoned_ones_are_skipped() {
        let pictures = Pictures::<u32>::default();
        let log = Arc::new(Mutex::new(Vec::new()));
        let (woken, wakes) = channel();
        let (started, has_started) = channel();
        // A decoder that begins, and ends when it is told to.
        let show = |number: u32, held: Option<Receiver<()>>| {
            let (log, started, woken) = (Arc::clone(&log), started.clone(), woken.clone());
            pictures.show(
                node(number.into()),
                &Bytes::from(claims(1_000, 1_000 + number)),
                |_| Err(ImageFileError::Content),
                move |_| {
                    log.lock().unwrap().push(("start", number));
                    started.send(()).unwrap();
                    if let Some(held) = held {
                        held.recv_timeout(SOON).unwrap();
                    }
                    log.lock().unwrap().push(("end", number));
                    Ok(number)
                },
                move || woken.send(()).unwrap(),
            )
        };
        let held = |number| {
            let (release, released) = channel();
            let shown = show(number, Some(released)).unwrap();
            has_started.recv_timeout(SOON).unwrap();
            (shown, release)
        };
        let (first, release_first) = held(1);
        let (second, release_second) = held(2);
        let abandoned = show(3, None);
        let fourth = show(4, None).unwrap();
        drop(abandoned);
        release_first.send(()).unwrap();
        // The first, the abandoned one and the fourth, while the second is held.
        (0..3).for_each(|_| wakes.recv_timeout(SOON).unwrap());
        release_second.send(()).unwrap();
        wakes.recv_timeout(SOON).unwrap();
        assert_eq!(
            *log.lock().unwrap(),
            [
                ("start", 1),
                ("start", 2),
                ("end", 1),
                ("start", 4),
                ("end", 4),
                ("end", 2)
            ]
        );
        pictures.take();
        assert!(!pictures.is_decoding());
        for (number, shown) in [(1, first), (2, second), (4, fourth)] {
            assert_eq!(shown.decoded().as_deref(), Some(&number));
        }
    }

    #[test]
    fn a_decoder_that_panics_leaves_no_picture_waiting() {
        let pictures = Pictures::<u8>::default();
        let (woken, wakes) = channel();
        let show = |number, result: Option<u8>| {
            let woken = woken.clone();
            pictures.show(
                node(number),
                &Bytes::from(claims(1_000, 1_000 + number as u32)),
                |_| Err(ImageFileError::Content),
                move |_| Ok(result.expect("the decoder panics")),
                move || woken.send(()).unwrap(),
            )
        };
        let broken = show(1, None).unwrap();
        wakes.recv_timeout(SOON).expect("nothing was said of it");
        assert_eq!(pictures.take(), [node(1)]);
        assert_eq!(broken.decode_error(), Some(ImageFileError::Content));
        assert!(!pictures.is_decoding());
        // The next one has its turn all the same.
        let good = show(2, Some(2)).unwrap();
        wakes.recv_timeout(SOON).unwrap();
        assert_eq!(pictures.take(), [node(2)]);
        assert_eq!(good.decoded().as_deref(), Some(&2));
    }

    #[test]
    fn a_message_has_only_the_length_of_a_file() {
        let value = crate::Value::from(Bytes::from(PNG));
        assert_eq!(format!("{value:?}"), "Bytes(<112 bytes>)");
    }
}
