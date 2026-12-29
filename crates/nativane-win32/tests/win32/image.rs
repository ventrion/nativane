//! The picture of an Image: where its pixels are, and files that are large or damaged.

use std::time::{Duration, Instant};

use nativane_core::{Align, Bytes, ImageFileError, ImageFit, NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use nativane_win32::windows::Win32::System::Threading::GetCurrentProcess;
use nativane_win32::windows::Win32::UI::Accessibility::UIA_ImageControlTypeId;

use crate::common::layout::rescale;
use crate::common::list::scene;
use crate::common::scrolling::list;
use crate::common::tabs::tabs;
use crate::slider::with_a_tool;
use crate::support::Ui;
use crate::user::{bring_to_front, turn_wheel_over};

const PNG: &[u8] = include_bytes!("../../../nativane-conformance/pictures/quarters.png");
const JPEG: &[u8] = include_bytes!("../../../nativane-conformance/pictures/quarters.jpg");
const DEEP: &[u8] = include_bytes!("../../../nativane-conformance/pictures/deep.png");
const CMYK: &[u8] = include_bytes!("../../../nativane-conformance/pictures/cmyk.jpg");
const EDITED: &[u8] = include_bytes!("../../../nativane-conformance/pictures/edited.jpg");

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 128, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255, 255, 255];

/// The JPEG as a camera stores it that was turned.
fn with_orientation(orientation: u8) -> Vec<u8> {
    let mut exif =
        b"\xff\xe1\x00\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
    [&JPEG[..2], &exif, &JPEG[2..]].concat()
}

/// A picture in shades of grey.
fn grey(width: u32, height: u32, shade: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| shade(x, y))
        .collect();
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    file
}

fn image(ui: &Ui, file: &[u8]) -> NodeId {
    ui.node(
        WidgetKind::Image,
        &[(PropertyId::Data, Bytes::from(file).into())],
    )
}

fn size(ui: &Ui, node: NodeId) -> (f64, f64) {
    let frame = ui.observe(node).frame;
    (frame.width, frame.height)
}

/// The colours at places of a node, given in parts of its width and height.
#[track_caller]
fn expect_colors<const N: usize>(
    ui: &Ui,
    node: NodeId,
    places: [(f64, f64); N],
    expected: [[u8; 3]; N],
) {
    let picture = ui.picture(node);
    let actual = places.map(|(x, y)| {
        let row = &picture[(y * picture.len() as f64) as usize];
        row[(x * row.len() as f64) as usize]
    });
    let is_near = |(a, b): (&[u8; 3], &[u8; 3])| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < 8);
    let is_equal = actual.iter().zip(&expected).all(is_near);
    assert!(is_equal, "{actual:?} instead of {expected:?}");
}

/// The middles of the quarters.
const QUARTERS: [(f64, f64); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];

/// The colour of the window where nothing is.
fn background(ui: &Ui, window: NodeId) -> [u8; 3] {
    let picture = ui.picture(window);
    *picture.last().unwrap().last().unwrap()
}

#[test]
fn a_picture_lies_in_its_frame_as_fit_says() {
    let ui = Ui::new();
    let node = image(&ui, PNG);
    let (window, _) = ui.window(&[node]);
    ui.length(window, PropertyId::Width, 200.0);
    ui.length(window, PropertyId::Height, 200.0);
    ui.settle();
    let nothing = background(&ui, window);
    assert_eq!(size(&ui, node), (40.0, 20.0));
    expect_colors(&ui, node, QUARTERS, [RED, GREEN, BLUE, nothing]);
    ui.length(node, PropertyId::Width, 100.0);
    ui.settle();
    assert_eq!(size(&ui, node), (100.0, 50.0));
    expect_colors(&ui, node, QUARTERS, [RED, GREEN, BLUE, nothing]);

    // In a square: the picture is 100 by 50 in the middle of it.
    ui.length(node, PropertyId::Height, 100.0);
    ui.settle();
    let places = [
        (0.2, 0.22),
        (0.2, 0.28),
        (0.8, 0.45),
        (0.2, 0.72),
        (0.2, 0.78),
    ];
    expect_colors(&ui, node, places, [nothing, RED, GREEN, BLUE, nothing]);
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
    expect_colors(&ui, node, places, [RED, RED, GREEN, GREEN, BLUE]);
    ui.set(node, PropertyId::Fit, ImageFit::Fill);
    ui.settle();
    let places = [
        (0.02, 0.02),
        (0.98, 0.45),
        (0.45, 0.98),
        (0.55, 0.55),
        (0.98, 0.98),
    ];
    expect_colors(&ui, node, places, [RED, GREEN, BLUE, nothing, nothing]);
}

/// Windows gives a page of Tabs another colour than a window, also behind what a
/// picture leaves free.
#[test]
fn a_picture_on_a_page_has_the_colour_of_the_page_behind_it() {
    let ui = Ui::new();
    let (tabs, pages) = tabs(&ui, &["One"]);
    let node = image(&ui, PNG);
    ui.length(node, PropertyId::Width, 100.0);
    ui.length(node, PropertyId::Height, 100.0);
    let column = ui.app.parent(pages[0].label).unwrap().unwrap();
    ui.app.append(column, node).unwrap();
    let (window, _) = ui.window(&[tabs]);
    ui.length(window, PropertyId::Height, 400.0);
    ui.settle();
    let page = ui.picture(pages[0].tab);
    let ground = page[page.len() - 2][page[0].len() - 2];
    assert_ne!(ground, background(&ui, window));
    let picture = ui.picture(node);
    let at = |x: f64, y: f64| {
        let row = &picture[(y * picture.len() as f64) as usize];
        row[(x * row.len() as f64) as usize]
    };
    // Above the picture, its transparent quarter, and below it.
    let free = [at(0.5, 0.1), at(0.75, 0.625), at(0.5, 0.9)];
    assert_eq!(free, [ground; 3]);
    expect_colors(&ui, node, [(0.25, 0.375), (0.75, 0.375)], [RED, GREEN]);
}

#[test]
fn a_turned_jpeg_is_shown_upright() {
    let ui = Ui::new();
    let node = image(&ui, JPEG);
    ui.window(&[node]);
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
        let expected_size = if is_on_its_side {
            (16.0, 32.0)
        } else {
            (32.0, 16.0)
        };
        assert_eq!(size(&ui, node), expected_size);
        expect_colors(&ui, node, QUARTERS, expected);
    }
}

#[test]
fn unusual_files_have_the_same_colors() {
    let ui = Ui::new();
    let [deep, cmyk, edited] = [DEEP, CMYK, EDITED].map(|file| image(&ui, file));
    let (window, _) = ui.window(&[deep, cmyk, edited]);
    ui.settle();
    let nothing = background(&ui, window);
    expect_colors(&ui, deep, QUARTERS, [RED, GREEN, BLUE, nothing]);
    expect_colors(&ui, edited, QUARTERS, [BLUE, RED, WHITE, GREEN]);
    // Which red is that of a printer is up to Windows.
    let picture = ui.picture(cmyk);
    let is_most = |[most, one, other]: [u8; 3]| most > 150 && most / 2 > one.max(other);
    let [red, _, _] = [picture[4][8], picture[4][24], picture[12][8]];
    assert!(is_most(red), "{red:?}");
    let white = picture[12][24];
    assert!(white.iter().all(|part| *part > 250), "{white:?}");
}

/// Each pixel of the file is one on the screen where the scale leads to that, also
/// after the window has moved to a monitor with another one.
#[test]
fn a_picture_is_as_sharp_as_the_screen() {
    let ui = Ui::new();
    let board = grey(80, 40, |x, y| if (x + y) % 2 == 0 { 0 } else { 255 });
    let node = image(&ui, &board);
    let (window, _) = ui.window(&[node]);
    ui.length(window, PropertyId::Width, 200.0);
    ui.length(window, PropertyId::Height, 100.0);
    ui.settle();
    for (dpi, width) in [(96, 80.0), (192, 40.0), (120, 64.0)] {
        ui.length(node, PropertyId::Width, width);
        ui.settle();
        rescale(&ui, window, dpi);
        ui.settle();
        let picture = ui.picture(node);
        assert_eq!((picture[0].len(), picture.len()), (80, 40), "{dpi}");
        for (y, row) in picture.iter().enumerate() {
            for (x, pixel) in row.iter().enumerate() {
                let shade = if (x + y) % 2 == 0 { 0 } else { 255 };
                assert_eq!(*pixel, [shade; 3], "{x}, {y} at {dpi}");
            }
        }
    }
    // An odd size, larger and smaller than the file: a grey, and nothing around it.
    for width in [33.0, 101.0] {
        ui.length(node, PropertyId::Width, width);
        ui.settle();
        let picture = ui.picture(node);
        assert_eq!(picture[0].len(), (width * 1.25_f64).round() as usize);
        let sum: usize = picture.iter().flatten().map(|p| usize::from(p[0])).sum();
        let mean = sum / (picture.len() * picture[0].len());
        assert!((110..146).contains(&mean), "{mean}");
    }
}

/// The memory of the process, in bytes.
fn memory() -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: the call writes into `counters`, whose size it is told.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) }.unwrap();
    counters.PagefileUsage
}

/// While a large picture is decoded, the loop goes on, and the window is not current.
/// One stays in memory however many Images show it, and it goes with the last.
#[test]
fn a_large_picture_does_not_hold_up_the_interface() {
    let ui = Ui::new();
    let file = grey(8_000, 6_000, |_, _| 0);
    let (window, column) = ui.window(&[]);
    ui.settle();
    let before = memory();
    // Each has a copy of the file, as in the rows of a List.
    let images = [(); 3].map(|()| {
        let node = image(&ui, &file);
        ui.length(node, PropertyId::Width, 200.0);
        ui.app.append(column, node).unwrap();
        node
    });
    let start = Instant::now();
    ui.app.run_turn().unwrap();
    let held_up = start.elapsed();
    assert_eq!(ui.app.is_current(window), Ok(false));
    assert_eq!(size(&ui, images[0]), (200.0, 150.0));
    let (mut most, mut longest, mut last) = (0, Duration::ZERO, Instant::now());
    ui.app.request_drawing(window).unwrap();
    ui.wait_for("the picture", || {
        longest = longest.max(last.elapsed());
        last = Instant::now();
        most = most.max(memory());
        ui.app.is_current(window) == Ok(true)
    });
    let all = start.elapsed();
    let picture = 8_000 * 6_000 * 4;
    let stays = memory().saturating_sub(before);
    let most = most.saturating_sub(before);
    assert!(held_up * 4 < all, "held up for {held_up:?} of {all:?}");
    // It draws in the turns of the loop as well, which are short.
    assert!(longest * 2 < all, "a wait of {longest:?} of {all:?}");
    assert!(stays < picture * 5 / 4, "{stays} for {picture}");
    assert!(most < picture * 9 / 4, "{most} for {picture}");
    assert_eq!(ui.app.image_error(images[0]).unwrap(), None);
    expect_colors(&ui, images[0], [(0.5, 0.5)], [[0; 3]]);
    for node in images {
        ui.app.destroy(node).unwrap();
    }
    ui.settle();
    let left = memory().saturating_sub(before);
    assert!(left < picture / 4, "{left} of {picture} is left");
}

#[test]
fn a_damaged_file_shows_nothing_and_takes_no_room() {
    let ui = Ui::new();
    let large = grey(1_000, 1_000, |_, _| 0);
    let small = image(&ui, &PNG[..60]);
    let slow = image(&ui, &large[..large.len() / 2]);
    let good = image(&ui, PNG);
    let (window, _) = ui.window(&[small, slow, good]);
    ui.settle();
    for node in [small, slow] {
        let error = ui.app.image_error(node).unwrap();
        assert_eq!(error, Some(ImageFileError::Content));
        assert_eq!(size(&ui, node), (0.0, 0.0));
    }
    assert_eq!(size(&ui, good), (40.0, 20.0));

    // It gets a good file, and the good one goes while it is decoded.
    ui.set(slow, PropertyId::Data, Bytes::from(PNG));
    ui.set(good, PropertyId::Data, Bytes::from(large.clone()));
    ui.app.run_turn().unwrap();
    ui.app.destroy(good).unwrap();
    ui.settle();
    assert_eq!(size(&ui, slow), (40.0, 20.0));
    // One waits for a picture, and gets another one that takes longer.
    ui.set(slow, PropertyId::Data, Bytes::from(large));
    ui.app.run_turn().unwrap();
    let larger = grey(3_000, 3_000, |_, _| 200);
    ui.set(slow, PropertyId::Data, Bytes::from(larger));
    ui.length(slow, PropertyId::Width, 50.0);
    ui.settle();
    expect_colors(&ui, slow, [(0.5, 0.5)], [[200; 3]]);
    assert_eq!(ui.app.is_current(window), Ok(true));
}

#[test]
fn screen_readers_hear_of_an_image_only_with_a_name() {
    let ui = Ui::new();
    let node = image(&ui, PNG);
    ui.window(&[node]);
    ui.settle();
    let heard = || {
        with_a_tool(&ui, node, |_, element| {
            // SAFETY: calls of an interface that is there.
            unsafe {
                (
                    String::from_utf16_lossy(&element.CurrentName().unwrap()),
                    element.CurrentControlType().unwrap(),
                    element.CurrentIsControlElement().unwrap().as_bool(),
                    element.CurrentIsContentElement().unwrap().as_bool(),
                    element.CurrentIsKeyboardFocusable().unwrap().as_bool(),
                )
            }
        })
    };
    let kind = UIA_ImageControlTypeId;
    assert_eq!(heard(), (String::new(), kind, false, false, false));
    ui.set(node, PropertyId::AccessibleLabel, "Quarters & more");
    ui.settle();
    let expected = ("Quarters & more".to_owned(), kind, true, true, false);
    assert_eq!(heard(), expected);
    ui.set(node, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_eq!(heard(), (String::new(), kind, false, false, false));
}

/// What is behind it gets the wheel.
#[test]
fn the_mouse_goes_through_an_image() {
    let ui = Ui::new();
    let view = list(&ui, 20);
    let node = image(&ui, PNG);
    ui.length(node, PropertyId::Height, 100.0);
    ui.app.insert(view.column, node, 0).unwrap();
    ui.settle();
    bring_to_front(&ui, view.window);
    let top = || ui.observe(node).window_frame.y;
    let before = top();
    turn_wheel_over(ui.handle(node));
    ui.wait_for("it scrolls", || top() < before);
    drop(ui);

    let ui = Ui::new();
    let rows = scene(&ui, 200, 40.0, WidgetKind::Image, Align::Center);
    let node = rows.records.row(1).other;
    ui.set(node, PropertyId::Data, Bytes::from(PNG));
    ui.settle();
    bring_to_front(&ui, rows.window);
    let top = || {
        ui.app
            .observe(rows.records.row(1).row)
            .unwrap()
            .map(|seen| seen.window_frame.y)
    };
    let before = top();
    turn_wheel_over(ui.handle(node));
    ui.wait_for("it scrolls", || top() != before);
}
