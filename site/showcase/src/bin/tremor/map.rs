//! The map: a picture that is drawn anew for each filter, and handed to an
//! Image as the bytes of a PNG file.

use std::sync::LazyLock;

use crate::catalogue::Quake;

const WIDTH: usize = 1440;
const HEIGHT: usize = 720;
/// The degree of longitude in the middle. The land in `land.png` is moved by it.
const CENTRE: f64 = 155.0;

type Color = [f32; 3];
const SEA: Color = [22.0, 30.0, 38.0];
const LAND: Color = [48.0, 58.0, 66.0];
const SHALLOW: Color = [255.0, 200.0, 92.0];
const MIDDLE: Color = [243.0, 112.0, 76.0];
const DEEP: Color = [206.0, 82.0, 150.0];
const CHOSEN: Color = [255.0, 255.0, 255.0];

/// The map without an earthquake.
static GROUND: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let land = land().unwrap_or_else(|error| {
        eprintln!("the land cannot be read: {error}");
        vec![0; WIDTH * HEIGHT]
    });
    let mix = |share: u8| {
        let share = f32::from(share) / 255.0;
        std::array::from_fn::<u8, 3, _>(|i| (SEA[i] + (LAND[i] - SEA[i]) * share) as u8)
    };
    land.into_iter().flat_map(mix).collect()
});

fn land() -> Result<Vec<u8>, png::DecodingError> {
    let file = std::io::Cursor::new(include_bytes!("land.png"));
    let mut reader = png::Decoder::new(file).read_info()?;
    let mut land = vec![0; WIDTH * HEIGHT];
    reader.next_frame(&mut land)?;
    Ok(land)
}

pub fn draw<'a>(quakes: impl Iterator<Item = &'a Quake>, chosen: Option<&Quake>) -> Vec<u8> {
    let mut map = GROUND.clone();
    for quake in quakes {
        let color = match quake.depth {
            0..70 => SHALLOW,
            70..300 => MIDDLE,
            _ => DEEP,
        };
        let radius = ((quake.magnitude - 4.6) * 0.95).max(0.6);
        let strength = if quake.magnitude < 6.0 { 0.45 } else { 0.7 };
        ring(&mut map, quake, 0.0, radius, color, strength);
    }
    if let Some(quake) = chosen {
        ring(&mut map, quake, 0.0, 3.5, CHOSEN, 1.0);
        ring(&mut map, quake, 11.0, 13.5, CHOSEN, 1.0);
    }
    let mut file = Vec::new();
    match write(&mut file, &map) {
        Ok(()) => file,
        Err(error) => {
            eprintln!("the map cannot be written: {error}");
            Vec::new()
        }
    }
}

/// Paints what is between two distances from the place of `quake`.
fn ring(map: &mut [u8], quake: &Quake, inner: f64, outer: f64, color: Color, strength: f32) {
    let x = (quake.longitude - CENTRE + 540.0).rem_euclid(360.0) / 360.0 * WIDTH as f64;
    let y = (90.0 - quake.latitude) / 180.0 * HEIGHT as f64;
    let reach = outer.ceil() as i64 + 1;
    for down in y as i64 - reach..=y as i64 + reach {
        for right in x as i64 - reach..=x as i64 + reach {
            let far = (right as f64 + 0.5 - x).hypot(down as f64 + 0.5 - y);
            let mut share = (outer - far + 0.5).clamp(0.0, 1.0);
            if inner > 0.0 {
                share *= (far - inner + 0.5).clamp(0.0, 1.0);
            }
            if share == 0.0 || !(0..HEIGHT as i64).contains(&down) {
                continue;
            }
            // What leaves the map on one side comes in on the other.
            let column = right.rem_euclid(WIDTH as i64) as usize;
            let start = (down as usize * WIDTH + column) * 3;
            let share = share as f32 * strength;
            for (value, color) in map[start..start + 3].iter_mut().zip(color) {
                *value = (f32::from(*value) * (1.0 - share) + color * share) as u8;
            }
        }
    }
}

fn write(file: &mut Vec<u8>, map: &[u8]) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(file, WIDTH as u32, HEIGHT as u32);
    encoder.set_color(png::ColorType::Rgb);
    // It is read once, right after this.
    encoder.set_compression(png::Compression::Fastest);
    encoder.write_header()?.write_image_data(map)
}
