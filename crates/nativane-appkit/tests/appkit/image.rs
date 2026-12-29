//! The picture of an Image: where its pixels are, and files that are large or damaged.

use std::time::{Duration, Instant};

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSScreen,
};
use nativane_core::{Bytes, ImageFileError, ImageFit, NodeId, PropertyId, WidgetKind};

use crate::support::{Test, Ui, in_its_own_process, main_thread};

pub const CHILDREN: &[Test] = &[("show_a_large_picture", show_a_large_picture)];

crate::tests![
    a_picture_lies_in_its_frame_as_fit_says,
    a_turned_jpeg_is_shown_upright,
    unusual_files_have_the_same_colors,
    a_picture_is_as_sharp_as_the_screen,
    a_large_picture_does_not_hold_up_the_interface,
    a_damaged_file_shows_nothing_and_takes_no_room,
    screen_readers_hear_of_an_image_only_with_a_name,
    the_mouse_goes_through_an_image,
    a_window_that_gets_dark_shows_through_a_picture,
];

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

/// The colours at places of a node, given in parts of its width and height. They are
/// about these, as the numbers in a picture are those of the screen.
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
    let is_near = |(a, b): (&[u8; 3], &[u8; 3])| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < 60);
    let is_equal = actual.iter().zip(&expected).all(is_near);
    assert!(is_equal, "{actual:?} instead of {expected:?}");
}

/// The middles of the quarters.
const QUARTERS: [(f64, f64); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];

/// The colour of the window where nothing is.
fn background(ui: &Ui, window: NodeId) -> [u8; 3] {
    let picture = ui.picture(window);
    picture[picture.len() / 2][picture[0].len() - 5]
}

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

fn unusual_files_have_the_same_colors() {
    let ui = Ui::new();
    let [deep, cmyk, edited] = [DEEP, CMYK, EDITED].map(|file| image(&ui, file));
    let (window, _) = ui.window(&[deep, cmyk, edited]);
    ui.settle();
    let nothing = background(&ui, window);
    expect_colors(&ui, deep, QUARTERS, [RED, GREEN, BLUE, nothing]);
    expect_colors(&ui, edited, QUARTERS, [BLUE, RED, WHITE, GREEN]);
    // Which red is that of a printer is up to macOS.
    let picture = ui.picture(cmyk);
    let is_most = |[most, one, other]: [u8; 3]| most > 150 && most / 2 > one.max(other);
    let red = picture[picture.len() / 4][picture[0].len() / 4];
    assert!(is_most(red), "{red:?}");
    let white = picture[picture.len() * 3 / 4][picture[0].len() * 3 / 4];
    assert!(white.iter().all(|part| *part > 250), "{white:?}");
}

/// On a screen of each scale that there is, as far as the Mac has screens. A bitmap of
/// another scale would prove nothing: the view takes the scale of its window.
fn a_picture_is_as_sharp_as_the_screen() {
    let ui = Ui::new();
    let board = grey(80, 40, |x, y| if (x + y) % 2 == 0 { 0 } else { 255 });
    let node = image(&ui, &board);
    // AppKit draws a line at the top of the content of a window.
    let above = ui.text(WidgetKind::Label, "Above");
    let (window, _) = ui.window(&[above, node]);
    ui.settle();
    let native = ui.native(window);
    let mut scales = Vec::new();
    for screen in NSScreen::screens(main_thread()) {
        let scale = screen.backingScaleFactor();
        if scales.contains(&scale) {
            continue;
        }
        scales.push(scale);
        native.setFrameOrigin(screen.visibleFrame().origin);
        ui.length(node, PropertyId::Width, 80.0 / scale);
        ui.settle();
        assert_eq!(native.backingScaleFactor(), scale);
        let picture = ui.picture(node);
        assert_eq!((picture[0].len(), picture.len()), (80, 40), "{scale}");
        for (y, row) in picture.iter().enumerate() {
            for (x, pixel) in row.iter().enumerate() {
                let shade = if (x + y) % 2 == 0 { 0 } else { 255 };
                assert_eq!(*pixel, [shade; 3], "{x}, {y} at {scale}");
            }
        }
        // An odd size, larger and smaller than the file: a grey, and nothing around it.
        for width in [33.0, 101.0] {
            ui.length(node, PropertyId::Width, width);
            ui.settle();
            let picture = ui.picture(node);
            let sum: usize = picture.iter().flatten().map(|p| usize::from(p[0])).sum();
            let mean = sum / (picture.len() * picture[0].len());
            assert!((100..156).contains(&mean), "{mean} at {scale}");
        }
    }
    assert!(!scales.is_empty());
}

unsafe extern "C" {
    fn proc_pid_rusage(process: i32, kind: i32, usage: *mut [u64; 12]) -> i32;
}

/// The memory of the process, in bytes, as the Activity Monitor shows it.
fn memory() -> usize {
    // `rusage_info_v0`: 16 bytes, and then the numbers.
    let mut usage = [0; 12];
    // SAFETY: the call writes a structure of this size.
    let answer = unsafe { proc_pid_rusage(std::process::id() as i32, 0, &mut usage) };
    assert_eq!(answer, 0);
    // `ri_phys_footprint`.
    usage[9] as usize
}

/// In a process without the cache of `malloc`, see there.
fn a_large_picture_does_not_hold_up_the_interface() {
    in_its_own_process("show_a_large_picture", true);
}

/// While a large picture is decoded, the loop goes on, and the window is not current.
/// One stays in memory however many Images show it, and it goes with the last.
fn show_a_large_picture() {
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
    let most = most.saturating_sub(before);
    assert!(held_up * 4 < all, "held up for {held_up:?} of {all:?}");
    assert!(longest * 2 < all, "a wait of {longest:?} of {all:?}");
    // What AppKit needs to draw goes a moment later.
    ui.wait_for("the memory for one", || memory() < before + picture * 5 / 4);
    assert!(most < picture * 5 / 2, "{most} for {picture}");
    assert_eq!(ui.app.image_error(images[0]).unwrap(), None);
    expect_colors(&ui, images[0], [(0.5, 0.5)], [[0; 3]]);
    for node in images {
        ui.app.destroy(node).unwrap();
    }
    ui.settle();
    // AppKit lets go of what it has drawn when it draws the window again.
    ui.wait_for("the memory", || memory() < before + picture / 4);
}

fn a_damaged_file_shows_nothing_and_takes_no_room() {
    let ui = Ui::new();
    let large = grey(1_000, 1_000, |_, _| 0);
    let small = image(&ui, &PNG[..60]);
    let slow = image(&ui, &large[..40]);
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

fn screen_readers_hear_of_an_image_only_with_a_name() {
    let ui = Ui::new();
    let node = image(&ui, PNG);
    ui.window(&[node]);
    ui.settle();
    let heard = || {
        let view = ui.view(node);
        (
            view.isAccessibilityElement(),
            view.accessibilityRole().map(|role| role.to_string()),
            view.accessibilityLabel().map(|name| name.to_string()),
        )
    };
    let role = Some("AXImage".to_owned());
    assert_eq!(heard(), (false, role.clone(), None));
    ui.set(node, PropertyId::AccessibleLabel, "Quarters");
    ui.settle();
    assert_eq!(heard(), (true, role.clone(), Some("Quarters".to_owned())));
    ui.set(node, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_eq!(heard(), (false, role, None));
}

/// What is behind it gets the wheel and the clicks.
fn the_mouse_goes_through_an_image() {
    let ui = Ui::new();
    let node = image(&ui, PNG);
    let (window, _) = ui.window(&[node]);
    ui.settle();
    let content = ui.native(window).contentView().unwrap();
    let hit = content.hitTest(ui.middle(node)).unwrap();
    assert!(!std::ptr::eq(&*hit, &*ui.view(node)));
}

/// What shows through is the background of the window, also after that has changed.
fn a_window_that_gets_dark_shows_through_a_picture() {
    let ui = Ui::new();
    let node = image(&ui, PNG);
    let (window, _) = ui.window(&[node]);
    ui.settle();
    // SAFETY: constants of the system.
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    for (name, is_dark) in names.into_iter().zip([false, true]) {
        let appearance = NSAppearance::appearanceNamed(name);
        ui.native(window).setAppearance(appearance.as_deref());
        ui.settle();
        let nothing = background(&ui, window);
        assert_eq!(nothing[0] < 100, is_dark);
        expect_colors(&ui, node, QUARTERS, [RED, GREEN, BLUE, nothing]);
    }
}
