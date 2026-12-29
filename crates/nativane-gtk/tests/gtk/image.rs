//! The picture of an Image: where its pixels are, and files that are large, turned
//! or damaged.

use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{Bytes, ImageFileError, ImageFit, NodeId, PropertyId, WidgetKind};

use crate::support::{Ui, gtk_test, px, wait_until};

const PNG: &[u8] = include_bytes!("../../../nativane-conformance/pictures/quarters.png");
const JPEG: &[u8] = include_bytes!("../../../nativane-conformance/pictures/quarters.jpg");

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 128, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
/// The background of the window, which shows through.
const NOTHING: [u8; 4] = [246, 245, 244, 255];

/// The JPEG as a camera stores it that was turned.
fn with_orientation(orientation: u8) -> Vec<u8> {
    let mut exif =
        b"\xff\xe1\x00\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
    [&JPEG[..2], &exif, &JPEG[2..]].concat()
}

/// A picture in shades of grey that is black.
fn black(width: i32, height: i32) -> Vec<u8> {
    let pixels = glib::Bytes::from_owned(vec![0_u8; (width * height) as usize]);
    let format = gdk::MemoryFormat::G8;
    let texture = gdk::MemoryTexture::new(width, height, format, &pixels, width as usize);
    texture.save_to_png_bytes().to_vec()
}

fn image(ui: &Ui, parent: NodeId, file: &[u8]) -> NodeId {
    let data = Bytes::from(file).into();
    ui.add(parent, WidgetKind::Image, &[(PropertyId::Data, data)])
}

/// The colours at places of a node, given in parts of its width and height.
fn colors<const N: usize>(ui: &Ui, node: NodeId, places: [(f64, f64); N]) -> [[u8; 4]; N] {
    let png = glib::Bytes::from_owned(ui.app.capture(node).unwrap().png);
    let texture = gdk::Texture::from_bytes(&png).unwrap();
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (pixels, stride) = downloader.download_bytes();
    places.map(|(x, y)| {
        let column = (x * f64::from(texture.width())) as usize;
        let start = (y * f64::from(texture.height())) as usize * stride + column * 4;
        pixels[start..start + 4].try_into().unwrap()
    })
}

#[track_caller]
fn assert_colors<const N: usize>(actual: [[u8; 4]; N], expected: [[u8; 4]; N], what: &str) {
    let is_near = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < 8);
    let is_equal = actual.iter().zip(&expected).all(is_near);
    assert!(is_equal, "{what}: {actual:?} instead of {expected:?}");
}

/// The middles of the quarters.
const QUARTERS: [(f64, f64); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];

#[test]
fn a_picture_lies_in_its_frame_as_fit_says() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let node = image(&ui, column, PNG);
        ui.settle();
        assert_colors(
            colors(&ui, node, QUARTERS),
            [RED, GREEN, BLUE, NOTHING],
            "natural",
        );
        ui.set(node, PropertyId::Width, px(100.0));
        ui.settle();
        assert_eq!(ui.core_place(node), [0.0, 0.0, 100.0, 50.0]);
        assert_colors(
            colors(&ui, node, QUARTERS),
            [RED, GREEN, BLUE, NOTHING],
            "wide",
        );

        // In a square: the picture is 100 by 50 in the middle of it.
        ui.set(node, PropertyId::Height, px(100.0));
        ui.settle();
        let places = [
            (0.2, 0.22),
            (0.2, 0.28),
            (0.8, 0.45),
            (0.2, 0.72),
            (0.2, 0.78),
        ];
        let expected = [NOTHING, RED, GREEN, BLUE, NOTHING];
        assert_colors(colors(&ui, node, places), expected, "contain");
        // Now it is 200 by 100, and only the middle can be seen.
        ui.set(node, PropertyId::Fit, ImageFit::Cover);
        ui.settle();
        let places = [
            (0.02, 0.02),
            (0.45, 0.45),
            (0.55, 0.45),
            (0.98, 0.02),
            (0.02, 0.98),
        ];
        let expected = [RED, RED, GREEN, GREEN, BLUE];
        assert_colors(colors(&ui, node, places), expected, "cover");
        ui.set(node, PropertyId::Fit, ImageFit::Fill);
        ui.settle();
        let places = [
            (0.02, 0.02),
            (0.98, 0.45),
            (0.45, 0.98),
            (0.55, 0.55),
            (0.98, 0.98),
        ];
        let expected = [RED, GREEN, BLUE, NOTHING, NOTHING];
        assert_colors(colors(&ui, node, places), expected, "fill");
    });
}

#[test]
fn a_turned_jpeg_is_shown_upright() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let node = image(&ui, column, JPEG);
        let (r, g, b, w) = (RED, GREEN, BLUE, WHITE);
        let turned = [
            [r, g, b, w],
            [g, r, w, b],
            [w, b, g, r],
            [b, w, r, g],
            [r, b, g, w],
            [b, r, w, g],
            [w, g, b, r],
            [g, w, r, b],
        ];
        for (orientation, expected) in (1..).zip(turned) {
            let file = Bytes::from(with_orientation(orientation));
            ui.set(node, PropertyId::Data, file);
            ui.settle();
            let is_on_its_side = orientation > 4;
            let size = if is_on_its_side {
                [16.0, 32.0]
            } else {
                [32.0, 16.0]
            };
            assert_eq!(ui.core_place(node)[2..], size);
            let what = format!("orientation {orientation}");
            assert_colors(colors(&ui, node, QUARTERS), expected, &what);
        }
    });
}

/// While a large picture is decoded, the loop goes on, and the window is not
/// current. Then it is shown.
#[test]
fn a_large_picture_does_not_hold_up_the_interface() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        ui.settle();
        let file = black(8_000, 8_000);
        let start = Instant::now();
        let node = image(&ui, column, &file);
        ui.set(node, PropertyId::Width, px(200.0));
        ui.app.run_turn().unwrap();
        let held_up = start.elapsed();
        assert!(!ui.app.is_current(window).unwrap());
        // The header has said the size.
        assert_eq!(ui.core_place(node)[2..], [200.0, 200.0]);
        let mut longest = Duration::ZERO;
        let mut last = Instant::now();
        ui.app.request_drawing(window).unwrap();
        wait_until("the picture", || {
            longest = longest.max(last.elapsed());
            last = Instant::now();
            ui.app.is_current(window).unwrap()
        });
        println!(
            "held up {held_up:?}, a wait of {longest:?}, all {:?}",
            start.elapsed()
        );
        assert_eq!(ui.app.image_error(node).unwrap(), None);
        let black = [0, 0, 0, 255];
        assert_colors(colors(&ui, node, [(0.5, 0.5)]), [black], "large");
    });
}

#[test]
fn a_damaged_file_shows_nothing_and_takes_no_room() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        // One that is decoded at once, and one that is decoded beside.
        let large = black(1_000, 1_000);
        let small = image(&ui, column, &PNG[..60]);
        let slow = image(&ui, column, &large[..large.len() / 2]);
        let claim = [
            &PNG[..16],
            &100_000_u32.to_be_bytes(),
            &100_000_u32.to_be_bytes(),
            &PNG[24..],
        ];
        let claim = image(&ui, column, &claim.concat());
        let good = image(&ui, column, PNG);
        ui.settle();
        ui.app.request_drawing(window).unwrap();
        wait_until("the picture", || ui.app.is_current(window).unwrap());
        ui.settle();
        for node in [small, slow] {
            assert_eq!(
                ui.app.image_error(node).unwrap(),
                Some(ImageFileError::Content)
            );
            assert_eq!(ui.core_place(node)[2..], [0.0, 0.0]);
        }
        let error = ui.app.image_error(claim).unwrap().unwrap();
        assert!(matches!(error, ImageFileError::TooLarge { .. }));
        assert_eq!(ui.core_place(good), [0.0, 0.0, 40.0, 20.0]);
        assert_eq!(ui.app.image_error(good).unwrap(), None);

        // It gets a good file, and the good one goes while it is decoded.
        ui.set(slow, PropertyId::Data, Bytes::from(PNG));
        ui.set(good, PropertyId::Data, Bytes::from(large));
        ui.app.run_turn().unwrap();
        ui.app.destroy(good).unwrap();
        ui.settle();
        ui.app.request_drawing(window).unwrap();
        wait_until("the other picture", || ui.app.is_current(window).unwrap());
        assert_eq!(ui.core_place(slow), [0.0, 0.0, 40.0, 20.0]);
    });
}
