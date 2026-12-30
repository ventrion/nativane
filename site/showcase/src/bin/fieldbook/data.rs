//! What the field guide knows, and what has been written into it.

use std::sync::LazyLock;

/// A species. The texts are in `birds.txt`.
#[derive(PartialEq)]
pub struct Bird {
    pub key: &'static str,
    pub name: &'static str,
    pub scientific: &'static str,
    pub family: &'static str,
    pub length: &'static str,
    pub wingspan: &'static str,
    pub habitat: &'static str,
    pub about: &'static str,
}

pub static BIRDS: LazyLock<Vec<Bird>> = LazyLock::new(|| {
    let bird = |line| {
        let [
            key,
            name,
            scientific,
            family,
            length,
            wingspan,
            habitat,
            about,
        ] = fields(line);
        Bird {
            key,
            name,
            scientific,
            family,
            length,
            wingspan,
            habitat,
            about,
        }
    };
    lines(include_str!("birds.txt")).map(bird).collect()
});

pub fn bird(key: &str) -> Option<&'static Bird> {
    BIRDS.iter().find(|bird| bird.key == key)
}

/// The families, each once, in the order of the alphabet.
pub fn families() -> Vec<&'static str> {
    let mut families: Vec<_> = BIRDS.iter().map(|bird| bird.family).collect();
    families.sort_unstable();
    families.dedup();
    families
}

#[derive(Clone, PartialEq)]
pub struct Sighting {
    pub key: String,
    /// The key of the bird.
    pub bird: String,
    /// As in `2026-05-31`, which sorts by itself.
    pub date: String,
    pub place: String,
    pub count: u32,
    pub how: String,
    pub note: String,
}

pub fn sightings() -> Vec<Sighting> {
    let sighting = |(number, line)| {
        let [bird, date, place, count, how, note] = fields(line);
        Sighting {
            key: format!("s{number}"),
            bird: bird.into(),
            date: date.into(),
            place: place.into(),
            count: count.parse().unwrap_or(1),
            how: how.into(),
            note: note.into(),
        }
    };
    lines(include_str!("sightings.txt"))
        .enumerate()
        .map(sighting)
        .collect()
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `2026-05-31` as people write it, or `None` if it is no date.
pub fn written(date: &str) -> Option<String> {
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    let day: u32 = day.parse().ok().filter(|day| (1..=31).contains(day))?;
    let year: u32 = year.parse().ok().filter(|year| *year >= 1000)?;
    let month: usize = month.parse().ok()?;
    let month = MONTHS.get(month.checked_sub(1)?)?;
    parts
        .next()
        .is_none()
        .then(|| format!("{day} {month} {year}"))
}

fn lines(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines().filter(|line| !line.starts_with('#'))
}

fn fields<const N: usize>(line: &'static str) -> [&'static str; N] {
    let mut fields = line.split('|').map(str::trim);
    std::array::from_fn(|_| fields.next().unwrap_or_default())
}
