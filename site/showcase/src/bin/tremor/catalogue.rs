//! All earthquakes of magnitude 5 and more since 1973, as the U.S. Geological
//! Survey lists them. `quakes.py` packs them.

use std::io::Read;
use std::sync::LazyLock;

use flate2::read::GzDecoder;

pub struct Quake {
    /// As in `202612181254`, which sorts by itself.
    pub time: u64,
    pub magnitude: f64,
    /// In kilometres.
    pub depth: u32,
    pub latitude: f64,
    pub longitude: f64,
    pub place: String,
    /// The place in small letters, for the search.
    pub found_by: String,
}

/// The oldest first.
pub static QUAKES: LazyLock<Vec<Quake>> = LazyLock::new(|| {
    let mut text = String::new();
    let mut packed = GzDecoder::new(include_bytes!("quakes.txt.gz").as_slice());
    if let Err(error) = packed.read_to_string(&mut text) {
        eprintln!("the catalogue cannot be read: {error}");
    }
    text.lines().filter_map(quake).collect()
});

fn quake(line: &str) -> Option<Quake> {
    let mut fields = line.splitn(6, '|');
    let mut next = || fields.next();
    Some(Quake {
        time: next()?.parse().ok()?,
        magnitude: next()?.parse().ok()?,
        depth: next()?.parse().ok()?,
        latitude: next()?.parse().ok()?,
        longitude: next()?.parse().ok()?,
        place: next()?.to_owned(),
        found_by: String::new(),
    })
    .map(|quake| Quake {
        found_by: quake.place.to_lowercase(),
        ..quake
    })
}

impl Quake {
    pub fn year(&self) -> u64 {
        self.time / 100_000_000
    }

    /// `2026-12-18 12:54`
    pub fn written(&self) -> String {
        let part = |below: u64, digits: u64| self.time / below % digits;
        format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            self.year(),
            part(1_000_000, 100),
            part(10_000, 100),
            part(100, 100),
            part(1, 100),
        )
    }
}

/// `89878` as `89,878`.
pub fn counted(number: usize) -> String {
    let digits = number.to_string();
    let mut counted = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            counted.push(',');
        }
        counted.push(digit);
    }
    counted
}
