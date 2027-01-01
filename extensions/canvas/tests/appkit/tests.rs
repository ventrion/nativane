use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use nativane::{App, Ui};
use nativane_canvas::{Color, Pen, Rect, canvas};
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{msg_send, sel};
use objc2_app_kit::{NSColor, NSColorSpace, NSEvent, NSEventModifierFlags, NSPanel, NSView};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSString};

use super::support::{
    ALL_KEYS, ASKED, IS_VISIBLE, LESS_MOTION, LINKED, POSTED, Picture, Rgb, Shown, TICKS, find,
    picture, settle, turn, wait_until, window,
};

macro_rules! tests {
    ($($test:ident),* $(,)?) => {
        pub const ALL: &[(&str, fn())] = &[$((stringify!($test), $test)),*];
    };
}

tests![
    colours_follow_the_look_without_another_drawing,
    shapes_are_where_they_should_be_at_each_scale,
    a_text_is_that_of_a_label,
    the_chart_in_light_and_dark,
    what_a_letter_has_beyond_its_room_is_shown,
    the_largest_numbers_leave_the_rest_of_the_drawing,
    what_has_changed_asks_for_a_picture,
    no_picture_is_without_the_drawing_or_has_that_of_another_size,
    the_mouse_chooses_what_was_pressed,
    the_keys_choose_as_in_a_radio_group,
    a_click_that_is_cut_short_chooses_nothing,
    a_screen_reader_gets_radio_buttons,
    a_screen_reader_gets_a_picture_where_nothing_can_be_chosen,
    it_takes_the_first_focus_of_a_dialog,
    a_value_glides_and_then_all_is_still,
    nothing_glides_where_nobody_wants_or_sees_it,
    a_value_glides_with_the_clock_of_the_screen,
    a_canvas_can_go_while_it_glides,
    a_click_in_a_window_behind_chooses_and_gives_no_focus,
    a_picture_for_an_agent_leaves_the_screen_to_be_drawn,
    the_focus_and_a_choice_are_told_once,
    a_panic_in_a_drawing_does_not_go_through_appkit,
    a_panic_in_a_drawing_comes_out_of_run,
];

const OWN: Color = Color::Own(0xff0000, 0x0000ff);
const RED: Rgb = [255, 0, 0];
const WHITE: Rgb = [255; 3];
const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
const LOOKS: [&str; 4] = [
    "NSAppearanceNameAqua",
    "NSAppearanceNameDarkAqua",
    "NSAppearanceNameAccessibilityAqua",
    "NSAppearanceNameAccessibilityDarkAqua",
];

fn square(x: f64, y: f64, side: f64) -> Rect {
    Rect::new(x, y, side, side)
}

/// Parts of 15 pixels, side by side.
fn row(names: &'static [&'static str]) -> impl FnMut(&mut Pen) {
    move |pen| {
        for (at, name) in names.iter().enumerate() {
            let place = square(20.0 * at as f64 + 10.0, 10.0, 15.0);
            pen.part(name, &format!("Part {name}"), place);
        }
    }
}

#[track_caller]
fn assert_near(found: Rgb, expected: Rgb) {
    let is_near = found.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3);
    assert!(is_near, "{found:?} instead of {expected:?}");
}

/// What a colour of macOS is over white in the look of a view.
fn over_white(view: &NSView, color: impl Fn() -> Retained<NSColor> + 'static) -> Rgb {
    use objc2_app_kit::NSAppearanceCustomization as _;
    let found = std::rc::Rc::new(std::cell::Cell::new([0; 3]));
    let into = found.clone();
    let block = block2::RcBlock::new(move || {
        let color = color()
            .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
            .unwrap();
        let alpha = color.alphaComponent();
        let parts = [
            color.redComponent(),
            color.greenComponent(),
            color.blueComponent(),
        ];
        into.set(parts.map(|part| ((part * alpha + 1.0 - alpha) * 255.0).round() as u8));
    });
    view.effectiveAppearance()
        .performAsCurrentDrawingAppearance(&block);
    found.get()
}

fn colours_follow_the_look_without_another_drawing() {
    let shown = Shown::new([80, 20], |pen| {
        let roles = [
            Color::Accent,
            Color::Text,
            Color::Muted,
            Color::Background,
            Color::Separator,
            OWN,
        ];
        for (at, role) in roles.into_iter().enumerate() {
            pen.fill(role).rect(square(10.0 * at as f64, 0.0, 10.0));
        }
        pen.fill(OWN.opacity(0.5)).rect(square(60.0, 0.0, 10.0));
    });
    let roles: [fn() -> Retained<NSColor>; 5] = [
        NSColor::controlAccentColor,
        NSColor::labelColor,
        NSColor::secondaryLabelColor,
        NSColor::windowBackgroundColor,
        NSColor::separatorColor,
    ];
    shown.drawn.set(0);
    let mut texts = Vec::new();
    for name in LOOKS {
        shown.look(name);
        let picture = shown.picture(1, 0.0);
        for (at, role) in roles.into_iter().enumerate() {
            assert_near(picture.at(10 * at + 5, 5), over_white(&shown.view, role));
        }
        let (own, half) = match name.contains("Dark") {
            true => ([0, 0, 255], [128, 128, 255]),
            false => (RED, [255, 128, 128]),
        };
        assert_near(picture.at(55, 5), own);
        assert_near(picture.at(65, 5), half);
        assert_eq!(picture.alpha(75, 5), 0, "nothing is there");
        texts.push(picture.at(15, 5));

        // Disabled it fades as the text of a Label.
        shown.is_enabled.set(false);
        turn();
        turn();
        let faded = shown.picture(1, 0.0);
        let expected = over_white(&shown.view, NSColor::disabledControlTextColor);
        assert_near(faded.at(15, 5), expected);
        assert!(faded.alpha(55, 5) < 200);
        shown.is_enabled.set(true);
        turn();
        turn();
        assert_eq!(shown.picture(1, 0.0).at(15, 5), picture.at(15, 5));
    }
    assert_ne!(texts[0], texts[1]);
    assert_eq!(shown.drawn.get(), 0);
}

fn shapes_are_where_they_should_be_at_each_scale() {
    let shown = Shown::new([100, 60], |_| {});
    for scale in [1, 2] {
        let only = |draw: fn(&mut Pen)| {
            shown.draw(draw);
            shown.picture(scale, 0.0)
        };
        let at = |of: &Picture, x: usize, y: usize| of.at(x * scale, y * scale);
        let is_ink = |of: &Picture, edges: [usize; 4]| {
            assert_eq!(of.ink(), edges.map(|edge| edge * scale), "at {scale}");
        };
        let filled = only(|pen| pen.fill(OWN).rect(Rect::new(10.0, 6.0, 20.0, 10.0)));
        is_ink(&filled, [10, 6, 30, 16]);
        assert_near(at(&filled, 10, 6), RED);
        // Not moved to whole pixels: a half of one is a half of the colour.
        let half = only(|pen| pen.fill(OWN).rect(Rect::new(10.25, 5.0, 20.0, 10.0)));
        let expected = if scale == 1 {
            [255, 64, 64]
        } else {
            [255, 128, 128]
        };
        assert_near(at(&half, 10, 8), expected);
        // What lies beyond the canvas is not seen, also around it.
        let out = |pen: &mut Pen| pen.fill(OWN).rect(Rect::new(-10.0, 50.0, 500.0, 500.0));
        shown.draw(out);
        is_ink(&shown.picture(scale, 10.0), [10, 60, 110, 70]);

        let round = only(|pen| {
            pen.fill(OWN)
                .round_rect(Rect::new(20.0, 10.0, 30.0, 20.0), 8.0)
        });
        is_ink(&round, [20, 10, 50, 30]);
        assert_eq!((at(&round, 20, 10), at(&round, 35, 20)), (WHITE, RED));
        // It cannot be rounder than round.
        let whole = only(|pen| {
            pen.fill(OWN)
                .round_rect(Rect::new(20.0, 10.0, 30.0, 20.0), 99.0)
        });
        assert_eq!((at(&whole, 35, 11), at(&whole, 21, 11)), (RED, WHITE));
        // Half of the line is on each side of the edge, and the corner of a `rect` a corner.
        let line = only(|pen| pen.stroke(OWN, 4.0).rect(Rect::new(20.0, 10.0, 30.0, 20.0)));
        is_ink(&line, [18, 8, 52, 32]);
        assert_eq!((at(&line, 18, 8), at(&line, 35, 11)), (RED, RED));
        assert_eq!(at(&line, 35, 13), WHITE);
        let circle = only(|pen| pen.fill(OWN).circle(50.0, 30.0, 10.0));
        is_ink(&circle, [40, 20, 60, 40]);
        assert_eq!((at(&circle, 50, 30), at(&circle, 41, 21)), (RED, WHITE));
        let ring = only(|pen| pen.stroke(OWN, 2.0).circle(50.0, 30.0, 10.0));
        is_ink(&ring, [39, 19, 61, 41]);
        assert_eq!(at(&ring, 50, 30), WHITE);

        const POINTS: [(f64, f64); 3] = [(10.0, 10.0), (10.0, 50.0), (50.0, 50.0)];
        let area = only(|pen| pen.fill(OWN).polygon(&POINTS));
        assert_eq!((at(&area, 15, 45), at(&area, 45, 15)), (RED, WHITE));
        let open = only(|pen| pen.stroke(OWN, 4.0).polyline(&POINTS));
        let closed = only(|pen| pen.stroke(OWN, 4.0).polygon(&POINTS));
        // The joint is round, an open line ends with its last point and does not go back.
        is_ink(&open, [8, 10, 50, 52]);
        assert_ne!(at(&open, 8, 51), RED);
        assert_eq!((at(&open, 30, 30), at(&closed, 30, 30)), (WHITE, RED));

        // A radius below 0, as less than nothing of a size, shows nothing.
        let less = only(|pen| {
            let frame = Rect::new(20.0, 10.0, 30.0, 20.0);
            pen.fill(OWN).round_rect(frame, -5.0);
            pen.stroke(OWN, 4.0).round_rect(frame, -5.0);
        });
        assert_eq!(less.ink()[2..], [0, 0]);

        // Less than nothing, as in a small window, and lines without a width.
        let nothing = only(|pen| {
            let narrow = Rect::new(30.0, 10.0, -8.0, 10.0);
            let low = Rect::new(10.0, 30.0, 10.0, -8.0);
            pen.fill(OWN).rect(narrow);
            pen.fill(OWN).rect(low);
            pen.stroke(OWN, 3.0).rect(narrow);
            pen.stroke(OWN, 3.0).rect(low);
            pen.fill(OWN).round_rect(narrow, 3.0);
            pen.stroke(OWN, 3.0).round_rect(low, 3.0);
            pen.fill(OWN).circle(50.0, 30.0, -4.0);
            pen.stroke(OWN, 3.0).circle(50.0, 30.0, -4.0);
            pen.stroke(OWN, 0.0).polygon(&POINTS);
            pen.fill(OWN).polygon(&[]);
        });
        assert_eq!(nothing.ink()[2..], [0, 0]);
    }
}

fn a_text_is_that_of_a_label() {
    let measured = std::rc::Rc::new(std::cell::Cell::new([0.0; 4]));
    let into = measured.clone();
    let draw = move |pen: &mut Pen| {
        pen.fill(Color::Text).text(0.0, 0.0, "Jan 40");
        let (small, two) = (pen.measure("Jan 40"), pen.measure("Jan 40\nab"));
        pen.text_size(26.0);
        let large = pen.measure("Jan 40");
        into.set([small.width, small.height, two.height, large.width]);
    };
    let mut label = None;
    let shown = Shown::with([120, 40], Box::new(draw), |ui, all| {
        let new = ui.label().text("Jan 40");
        all.child(new);
        label = Some(new);
    });
    let content = shown.window.contentView().unwrap();
    let field = find(&content, "LabelField").unwrap();
    let mut area = field.alignmentRectForFrame(field.bounds());
    let [width, height, two, large] = measured.get();
    assert_eq!(height, area.size.height, "as high as the Label");
    assert_eq!(width.ceil(), area.size.width);
    assert_eq!(two, 2.0 * height);
    assert!(
        (large - 2.0 * width).abs() < 0.15 * large,
        "{large} {width}"
    );
    area.size.width = width.ceil();
    for scale in [1, 2] {
        let (own, of_label) = (shown.picture(scale, 0.0), picture(&field, area, scale));
        let [right, bottom] = [area.size.width, area.size.height].map(|side| side as usize * scale);
        // Into such a picture AppKit draws a Label twice, one over the other, on some versions.
        let far = |twice: bool| {
            let of = |x: usize, y: usize| {
                let clear = f64::from(255 - own.alpha(x, y)) / 255.0;
                255.0 * (1.0 - if twice { clear * clear } else { clear })
            };
            let all = (0..right).flat_map(|x| (0..bottom).map(move |y| (x, y)));
            let far = all.map(|(x, y)| (of(x, y) - f64::from(of_label.alpha(x, y))).abs());
            far.fold(0.0, f64::max)
        };
        let far = far(false).min(far(true));
        assert!(far < 6.0, "{far} of 255, with {scale} pixels for a point");
    }
    // Of another size, at another place, and as an outline.
    shown.draw(|pen| {
        pen.text_size(40.0);
        pen.stroke(OWN, 1.0).text(30.0, -5.0, "I");
    });
    let outline = shown.picture(2, 0.0);
    let [left, top, right, bottom] = outline.ink();
    assert!(
        left >= 60 && right > left + 4 && bottom > top + 40,
        "{:?}",
        outline.ink()
    );
    assert_eq!(outline.alpha(left.midpoint(right), top.midpoint(bottom)), 0);
}

/// That of the example, for whoever wants to see it: `NATIVANE_CANVAS_PICTURES` names a
/// directory for the pictures.
fn the_chart_in_light_and_dark() {
    let shown = Shown::new([268, 112], |pen| {
        let sold = [("Jan", 40.0), ("Feb", 65.0), ("Mar", 82.0), ("Apr", 54.0)];
        for (at, (name, high)) in sold.into_iter().enumerate() {
            let bar = Rect::new(at as f64 * 67.0, 90.0 - high, 59.0, high);
            let color = match pen.part(name, name, bar) {
                true => Color::Accent,
                false => Color::Muted,
            };
            pen.fill(color).round_rect(bar, 3.0);
            pen.fill(Color::Text).text(bar.x, 94.0, name);
        }
    });
    shown.value.set("Mar".into());
    for (look, file) in LOOKS.iter().zip(["macos-light.png", "macos-dark.png"]) {
        shown.look(look);
        let picture = shown.picture(1, 0.0);
        assert_near(
            picture.at(150, 50),
            over_white(&shown.view, NSColor::controlAccentColor),
        );
        let app = shown.ui.application().unwrap();
        let png = app.capture(shown.canvas.node_id().unwrap()).unwrap().png;
        if let Some(place) = std::env::var_os("NATIVANE_CANVAS_PICTURES") {
            std::fs::write(std::path::Path::new(&place).join(file), png).unwrap();
        }
    }
}

fn what_a_letter_has_beyond_its_room_is_shown() {
    let text = |x: f64| {
        move |pen: &mut Pen| {
            pen.text_size(60.0);
            pen.fill(OWN).text(x, 0.0, "j");
        }
    };
    let shown = Shown::new([100, 70], text(0.0));
    let ink = shown.picture(1, 15.0).ink();
    assert!(ink[0] < 15 && ink[0] > 0, "the hook is there: {ink:?}");
    // But what is itself beyond the edge is cut off there.
    shown.draw(text(-3.0));
    assert_eq!(shown.picture(1, 15.0).ink()[0], 15);
}

fn the_largest_numbers_leave_the_rest_of_the_drawing() {
    let shown = Shown::new([100, 60], |_| {});
    for far in [16_777_216.0, -16_777_216.0] {
        shown.draw(move |pen| {
            let most = 16_777_216.0;
            let green = Color::Own(0x00ff00, 0x00ff00);
            for brush in [pen.fill(green), pen.stroke(green, most)] {
                brush.round_rect(Rect::new(far, far, most, most), most);
            }
            pen.fill(green).circle(far, far, most);
            pen.fill(green)
                .polygon(&[(far, far), (0.0, far), (far, 0.0)]);
            pen.text_size(8192.0);
            pen.fill(green).text(0.0, 0.0, &"wide ".repeat(100));
            pen.fill(OWN).rect(square(90.0, 50.0, 10.0));
        });
        assert_near(shown.picture(1, 0.0).at(95, 55), RED);
    }
}

/// The other tests take a picture themselves, for which the view draws in any case.
fn what_has_changed_asks_for_a_picture() {
    let shown = Shown::new([60, 40], row(&["a"]));
    let asks = |what: &str, work: &dyn Fn()| {
        (0..5).for_each(|_| turn());
        ASKED.store(0, Ordering::Relaxed);
        work();
        wait_until(what, || ASKED.load(Ordering::Relaxed) > 0);
    };
    asks("a picture that fades", &|| shown.is_enabled.set(false));
    asks("one that does not", &|| shown.is_enabled.set(true));
    asks("the dark one", &|| shown.look(LOOKS[1]));
    asks("the other drawing", &|| shown.draw(row(&["b"])));
}

fn no_picture_is_without_the_drawing_or_has_that_of_another_size() {
    let draw = |pen: &mut Pen| {
        pen.fill(OWN).rect(square(pen.width() - 10.0, 0.0, 10.0));
    };
    let shown = Shown::new([60, 40], draw);
    assert_eq!(shown.picture(1, 0.0).ink(), [50, 0, 60, 10]);
    // With the new size at once, and once.
    shown.drawn.set(0);
    shown.width.set(90);
    wait_until("the new size", || shown.view.frame().size.width == 90.0);
    assert_eq!(shown.drawn.get(), 1);
    assert_eq!(shown.picture(1, 0.0).ink(), [80, 0, 90, 10]);
    settle(&shown.drawn);
    // A picture of the inspection has it too.
    let app = shown.ui.application().unwrap();
    let png = app.capture(shown.canvas.node_id().unwrap()).unwrap().png;
    let data = objc2_foundation::NSData::with_bytes(&png);
    let image = objc2_app_kit::NSBitmapImageRep::imageRepWithData(&data).unwrap();
    let per_point = image.pixelsWide() / 90;
    let color = image.colorAtX_y(85 * per_point, 5 * per_point).unwrap();
    assert!(color.redComponent() > 0.9 && color.greenComponent() < 0.3);
    assert_eq!(shown.drawn.get(), 1, "a picture is no reason for a drawing");
}

fn the_mouse_chooses_what_was_pressed() {
    let shown = Shown::new([100, 40], |pen| {
        pen.part("below", "Below", Rect::new(0.0, 0.0, 50.0, 40.0));
        pen.part("above", "Above", Rect::new(20.0, 0.0, 200.0, 40.0));
    });
    let click = |from: f64, to: f64| {
        shown.press(from, 5.0);
        shown.release(to, 5.0)
    };
    assert_eq!(click(30.0, 40.0), ["above"], "the upper one of two");
    assert_eq!(click(5.0, 5.0), ["below"]);
    // Neither on another part, nor beyond the canvas, on either side.
    for [from, to] in [[5.0, 30.0], [90.0, 110.0], [5.0, -3.0], [110.0, 90.0]] {
        assert_eq!(click(from, to), [""; 0]);
    }
    assert!(
        !shown.has_focus(),
        "no button of macOS takes it with a click"
    );
    // It has moved, and its name is what was pressed.
    shown.press(90.0, 5.0);
    shown.draw(|pen| {
        pen.part("above", "Above", Rect::new(0.0, 0.0, 20.0, 40.0));
    });
    assert_eq!(shown.release(5.0, 5.0), ["above"]);
}

/// The name of the part with the focus, as a screen reader gets it.
fn focused(shown: &Shown) -> Option<String> {
    // SAFETY: a method of every element, with its type.
    let is_focused = |of: &Retained<AnyObject>| unsafe { msg_send![of, isAccessibilityFocused] };
    shown
        .elements()
        .iter()
        .find(|one| is_focused(one))
        .map(|one| label(one))
}

fn label(of: &AnyObject) -> String {
    // SAFETY: a method of every element, with its type.
    let label: Option<Retained<NSString>> = unsafe { msg_send![of, accessibilityLabel] };
    label.unwrap().to_string()
}

fn the_keys_choose_as_in_a_radio_group() {
    let shown = Shown::new([100, 40], row(&["a", "b", "c"]));
    assert!(shown.view.acceptsFirstResponder());
    // Tab stops there as at a radio button.
    for has_all in [true, false] {
        ALL_KEYS.store(has_all, Ordering::Relaxed);
        assert_eq!(shown.view.canBecomeKeyView(), has_all);
    }
    // On the first if none is chosen, which chooses nothing.
    shown.focus();
    assert_eq!(focused(&shown).as_deref(), Some("Part a"));
    assert_eq!(shown.choices(), [""; 0]);
    // SAFETY: AppKit asks for the ring too.
    let ring = || shown.view.focusRingMaskBounds().origin.x;
    assert_eq!(ring(), 10.0);
    for (key, expected) in [(124, "b"), (125, "c"), (124, "a"), (123, "c"), (126, "b")] {
        assert_eq!(shown.key(key, NONE), [expected]);
        assert_eq!(focused(&shown), Some(format!("Part {expected}")));
    }
    assert_eq!(ring(), 30.0);
    // The focus follows what the application chooses, and Space chooses the one with it.
    shown.value.set("c".into());
    turn();
    turn();
    assert_eq!(focused(&shown).as_deref(), Some("Part c"));
    shown.value.set(String::new());
    turn();
    turn();
    assert_eq!(shown.key(49, NONE), ["c"]);
    for held in [
        NSEventModifierFlags::Command,
        NSEventModifierFlags::Control,
        NSEventModifierFlags::Option,
        NSEventModifierFlags::Shift,
    ] {
        assert_eq!(shown.key(123, held), [""; 0]);
    }
    assert_eq!(shown.key(36, NONE), [""; 0]);
    // With other parts it stays in the canvas, on the first if the chosen one is gone.
    shown.draw(row(&["z", "c"]));
    assert_eq!(focused(&shown).as_deref(), Some("Part c"));
    shown.draw(row(&["z", "y"]));
    assert_eq!(focused(&shown).as_deref(), Some("Part z"));
    shown.draw(|_| {});
    assert!(!shown.has_focus() && !shown.view.acceptsFirstResponder());
    // Other views take it back from there.
    shown.canvas.focus();
    turn();
    assert!(!shown.has_focus());
}

fn a_click_that_is_cut_short_chooses_nothing() {
    let shown = Shown::new([100, 40], row(&["a", "b"]));
    let calm = || (0..3).for_each(|_| turn());
    // Disabled while the button is down, and before.
    shown.press(15.0, 15.0);
    shown.is_enabled.set(false);
    calm();
    assert_eq!(shown.release(15.0, 15.0), [""; 0]);
    shown.press(15.0, 15.0);
    assert_eq!(shown.release(15.0, 15.0), [""; 0]);
    shown.is_enabled.set(true);
    calm();
    // A Dialog comes up meanwhile, which is a sheet.
    shown.press(15.0, 15.0);
    let sheet = NSPanel::new(objc2::MainThreadMarker::new().unwrap());
    shown.window.beginSheet_completionHandler(&sheet, None);
    wait_until("the sheet", || shown.window.attachedSheet().is_some());
    assert_eq!(shown.release(15.0, 15.0), [""; 0]);
    shown.window.endSheet(&sheet);
    wait_until("its end", || shown.window.attachedSheet().is_none());
    shown.press(15.0, 15.0);
    assert_eq!(shown.release(15.0, 15.0), ["a"]);
    // A click on the chosen part, from which a screen reader has moved the focus.
    shown.focus();
    // SAFETY: a method of every element, with its type.
    let () = unsafe { msg_send![&shown.elements()[1], setAccessibilityFocused: true] };
    assert_eq!(focused(&shown).as_deref(), Some("Part b"));
    shown.press(15.0, 15.0);
    assert_eq!(shown.release(15.0, 15.0), [""; 0], "it is chosen already");
    assert_eq!(focused(&shown).as_deref(), Some("Part a"));
}

fn a_screen_reader_gets_radio_buttons() {
    let shown = Shown::new([100, 40], row(&["a", "b", "c"]));
    shown.value.set("b".into());
    turn();
    turn();
    let role = |of: &AnyObject| {
        // SAFETY: a method of every element, with its type.
        let role: Option<Retained<NSString>> = unsafe { msg_send![of, accessibilityRole] };
        role.unwrap().to_string()
    };
    assert_eq!(
        (role(&shown.view), label(&shown.view)),
        ("AXRadioGroup".into(), "Sold".into())
    );
    let all = shown.elements();
    let names: Vec<_> = all.iter().map(|one| label(one)).collect();
    assert_eq!(names, ["Part a", "Part b", "Part c"]);
    // SAFETY: the methods of every element, with their types.
    unsafe {
        for (at, one) in all.iter().enumerate() {
            assert_eq!(role(one), "AXRadioButton");
            let value: Retained<NSNumber> = msg_send![one, accessibilityValue];
            let is_chosen: bool = msg_send![one, isAccessibilitySelected];
            assert_eq!((value.as_isize() == 1, is_chosen), (at == 1, at == 1));
            assert!(msg_send![one, isAccessibilityEnabled]);
            let parent: Retained<AnyObject> = msg_send![one, accessibilityParent];
            assert!(std::ptr::addr_eq(Retained::as_ptr(&parent), &*shown.view));
            // On the screen, which counts from the bottom.
            let frame: NSRect = msg_send![one, accessibilityFrame];
            let place = shown.window.convertRectFromScreen(frame);
            let place = shown.view.convertRect_fromView(place, None);
            let left = 20.0 * at as f64 + 10.0;
            assert_eq!([place.origin.x, place.origin.y], [left, 10.0]);
            assert_eq!([place.size.width, place.size.height], [15.0, 15.0]);
            let middle = NSPoint::new(frame.origin.x + 5.0, frame.origin.y + 5.0);
            let hit: Retained<AnyObject> = msg_send![&shown.view, accessibilityHitTest: middle];
            assert_eq!(label(&hit), names[at]);
        }
        assert!(msg_send![&all[2], accessibilityPerformPress]);
        assert_eq!(shown.choices(), ["c"]);
        assert!(!shown.has_focus());
        let () = msg_send![&all[0], setAccessibilityFocused: true];
        assert!(shown.has_focus());
        let focus: Retained<AnyObject> = msg_send![&shown.view, accessibilityFocusedUIElement];
        assert_eq!(label(&focus), "Part a");
        // The same element for the same name, in another drawing.
        shown.draw(row(&["b", "c"]));
        assert!(std::ptr::eq(&*shown.elements()[1], &*all[2]));
        shown.is_enabled.set(false);
        (0..3).for_each(|_| turn());
        assert!(!msg_send![&all[2], isAccessibilityEnabled]);
        assert!(!msg_send![&all[2], accessibilityPerformPress]);
        assert_eq!(shown.choices(), [""; 0]);
    }
}

fn a_screen_reader_gets_a_picture_where_nothing_can_be_chosen() {
    let shown = Shown::new([100, 40], |pen| pen.fill(OWN).circle(20.0, 20.0, 10.0));
    // SAFETY: the methods of every view, with their types.
    unsafe {
        let role: Retained<NSString> = msg_send![&shown.view, accessibilityRole];
        assert_eq!(
            (role.to_string(), label(&shown.view)),
            ("AXImage".into(), "Sold".into())
        );
        assert!(msg_send![&shown.view, isAccessibilityElement]);
    }
    assert!(shown.elements().is_empty());
}

fn it_takes_the_first_focus_of_a_dialog() {
    fn two(pen: &mut Pen, _: &()) {
        pen.part("a", "A", square(5.0, 5.0, 40.0));
        pen.part("b", "B", square(60.0, 5.0, 40.0));
    }
    fn nothing(pen: &mut Pen, _: &()) {
        pen.fill(OWN).circle(10.0, 10.0, 5.0);
    }
    type Draw = fn(&mut Pen, &());
    for has_all in [true, false] {
        ALL_KEYS.store(has_all, Ordering::Relaxed);
        for (draw, has_parts) in [(two as Draw, true), (nothing, false)] {
            let running = App::new("dev.nativane.Canvas")
                .on_error(|error| panic!("{error}"))
                .start(|ui: Ui| {
                    let main = ui.window().title("Behind").width(300).height(200);
                    let all = ui.column();
                    all.child(canvas(ui, ui.state(()), draw).width(120).height(50));
                    all.child(ui.text_input().width(200));
                    ui.dialog().title("Dialog").child(all).open(main);
                })
                .unwrap();
            let sheet = || window("Behind").and_then(|window| window.attachedSheet());
            wait_until("the dialog", || sheet().is_some());
            (0..5).for_each(|_| turn());
            let focus = sheet().unwrap().firstResponder().unwrap();
            let is_canvas = focus.class().name() == c"NativaneCanvas";
            // Also without the setting, as any view in a NativeHost that takes the focus.
            assert_eq!(is_canvas, has_parts, "{has_all} {has_parts}");
            running.quit();
            wait_until("the end", || window("Behind").is_none());
        }
    }
}

/// A bar that glides to 80, and what was seen on the way.
fn gliding() -> (Shown, std::rc::Rc<std::cell::RefCell<Vec<f64>>>) {
    let shown = Shown::new([100, 40], |pen| {
        pen.glide("bar", 0.0, 0.3);
    });
    // The first picture, where macOS makes none while the screen is locked.
    shown.picture(1, 0.0);
    let seen = std::rc::Rc::<std::cell::RefCell<Vec<f64>>>::default();
    TICKS.store(0, Ordering::Relaxed);
    (shown, seen)
}

fn a_value_glides_and_then_all_is_still() {
    let (shown, seen) = gliding();
    let into = seen.clone();
    shown.draw(move |pen| into.borrow_mut().push(pen.glide("bar", 80.0, 0.6)));
    wait_until("the end of it", || seen.borrow().last() == Some(&80.0));
    let all = seen.take();
    assert!(all.len() > 2 && all.is_sorted(), "{all:?}");
    assert!(all[1] > 0.0 && all[1] < 80.0, "{all:?}");
    // Nothing runs any more.
    let (ticks, since) = (TICKS.load(Ordering::Relaxed), Instant::now());
    assert!(ticks > 0);
    wait_until("some time", || since.elapsed() > Duration::from_millis(600));
    assert_eq!(TICKS.load(Ordering::Relaxed), ticks);
    assert!(seen.borrow().is_empty());
}

fn nothing_glides_where_nobody_wants_or_sees_it() {
    for (what, unseen) in [(&LESS_MOTION, true), (&IS_VISIBLE, false)] {
        let (shown, seen) = gliding();
        what.store(unseen, Ordering::Relaxed);
        let into = seen.clone();
        shown.draw(move |pen| into.borrow_mut().push(pen.glide("bar", 80.0, 5.0)));
        assert_eq!(seen.take(), [80.0]);
        what.store(!unseen, Ordering::Relaxed);
        // It is gone from sight on the way.
        let into = seen.clone();
        shown.begin(move |pen| into.borrow_mut().push(pen.glide("bar", 0.0, 60.0)));
        assert!(seen.borrow().last().unwrap() > &70.0);
        what.store(unseen, Ordering::Relaxed);
        wait_until("the end of it", || seen.borrow().last() == Some(&0.0));
        what.store(!unseen, Ordering::Relaxed);
    }
}

fn a_value_glides_with_the_clock_of_the_screen() {
    let (shown, seen) = gliding();
    // SAFETY: the view has this method of macOS 14, which takes the clock.
    let has_link = shown
        .view
        .respondsToSelector(sel!(displayLinkWithTarget:selector:));
    // A clock of the screen does not run where no screen is on.
    let probe = has_link.then(|| {
        // SAFETY: as above.
        let probe = unsafe {
            shown
                .view
                .displayLinkWithTarget_selector(&shown.view, sel!(nativaneTick:))
        };
        // SAFETY: the loop is that of this thread, and the mode a constant of the system.
        unsafe { probe.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        probe
    });
    LINKED.store(0, Ordering::Relaxed);
    let since = Instant::now();
    wait_until("some time", || since.elapsed() > Duration::from_millis(300));
    let runs = LINKED.load(Ordering::Relaxed) > 0;
    if let Some(probe) = probe {
        probe.invalidate();
    }
    if !runs {
        eprintln!("no clock of a screen runs here");
        return;
    }
    LINKED.store(0, Ordering::Relaxed);
    let into = seen.clone();
    shown.draw(move |pen| into.borrow_mut().push(pen.glide("bar", 80.0, 0.6)));
    wait_until("the end of it", || seen.borrow().last() == Some(&80.0));
    // The timer alone would bring three pictures.
    let (all, linked) = (seen.take(), LINKED.load(Ordering::Relaxed));
    assert!(linked > 6 && all.len() > 6, "{linked} {all:?}");
}

fn a_canvas_can_go_while_it_glides() {
    let mut shown = autoreleasepool(|_| gliding().0);
    let seen = Rc::<RefCell<Vec<f64>>>::default();
    let into = seen.clone();
    shown.begin(move |pen| {
        pen.part("a", "A", square(0.0, 0.0, 40.0));
        into.borrow_mut().push(pen.glide("bar", 80.0, 60.0));
    });
    let element = autoreleasepool(|_| shown.elements().remove(0));
    let view = Weak::from_retained(&shown.view);
    autoreleasepool(|_| {
        shown.canvas.destroy();
        (0..5).for_each(|_| turn());
    });
    // SAFETY: AppKit keeps a view as long as another one is in it.
    assert!(unsafe { shown.view.superview() }.is_none());
    let (ticks, since) = (TICKS.load(Ordering::Relaxed), Instant::now());
    wait_until("some time", || since.elapsed() > Duration::from_millis(400));
    assert_eq!(TICKS.load(Ordering::Relaxed), ticks);
    // A screen reader may still hold the part.
    // SAFETY: a method of every element, with its type.
    assert!(!unsafe { msg_send![&element, accessibilityPerformPress] });
    // Nothing holds the view but this test, and then not it either, nor what it has drawn with.
    autoreleasepool(|_| shown.view = shown.window.contentView().unwrap());
    wait_until("the end of the view", || view.load().is_none());
    assert_eq!(Rc::strong_count(&shown.drawn), 1);
}

fn a_click_in_a_window_behind_chooses_and_gives_no_focus() {
    let shown = Shown::new([120, 40], row(&["a", "b"]));
    assert!(!shown.window.isKeyWindow());
    // SAFETY: a method of every view, with its type, which takes no event too.
    let takes: bool = unsafe { msg_send![&shown.view, acceptsFirstMouse: None::<&NSEvent>] };
    assert!(takes);
    shown.press(37.0, 17.0);
    assert_eq!(shown.release(37.0, 17.0), ["b"]);
    assert!(!shown.has_focus());
}

fn a_picture_for_an_agent_leaves_the_screen_to_be_drawn() {
    let shown = Shown::new([120, 40], row(&["a", "b"]));
    let element = shown.elements().remove(1);
    // SAFETY: a method of every element, with its type.
    assert!(unsafe { msg_send![&element, accessibilityPerformPress] });
    // A picture for an agent that comes first draws what is due. The screen has still to be.
    let drawn = shown.drawn.get();
    shown.picture(1, 0.0);
    assert!(shown.drawn.get() > drawn, "the picture has drawn");
    let asked = ASKED.load(Ordering::Relaxed);
    (0..3).for_each(|_| turn());
    assert!(ASKED.load(Ordering::Relaxed) > asked);
}

fn the_focus_and_a_choice_are_told_once() {
    let shown = Shown::new([120, 40], row(&["a", "b"]));
    let told = || {
        (0..5).for_each(|_| turn());
        let all = std::mem::take(&mut *POSTED.lock().unwrap());
        let count = |what: &str| all.iter().filter(|told| told.contains(what)).count();
        (count("FocusedUIElement"), count("SelectedChildren"), all)
    };
    told();
    shown.focus();
    let (focus, chosen, all) = told();
    assert_eq!((focus, chosen), (1, 0), "{all:?}");
    shown.key(124, NSEventModifierFlags::empty());
    let (focus, chosen, all) = told();
    assert_eq!((focus, chosen), (1, 1), "{all:?}");
}

/// A drawing that panics once when it is told to.
fn fragile(panics: &Rc<Cell<bool>>) -> impl FnMut(&mut Pen) + 'static {
    let panics = panics.clone();
    let mut parts = row(&["a", "b"]);
    move |pen| {
        assert!(!panics.take(), "the drawing has failed");
        parts(pen);
    }
}

fn a_panic_in_a_drawing_does_not_go_through_appkit() {
    let panics = Rc::new(Cell::new(false));
    let shown = Shown::new([120, 40], fragile(&panics));
    let element = shown.elements().remove(1);
    panics.set(true);
    // SAFETY: a method of every element, with its type.
    assert!(unsafe { msg_send![&element, accessibilityPerformPress] });
    // As the loop would call it.
    let wake = std::panic::AssertUnwindSafe(|| {
        // SAFETY: the view has this method.
        let () = unsafe { msg_send![&shown.view, nativaneWake] };
    });
    assert!(std::panic::catch_unwind(wake).is_ok());
    assert!(!panics.get(), "it has panicked");
    // Also the turn that takes the panic, where no `run` of Nativane is there for it.
    (0..5).for_each(|_| turn());
    // It draws again, and asks for pictures again.
    let (drawn, asked) = (shown.drawn.get(), ASKED.load(Ordering::Relaxed));
    shown.begin(row(&["c"]));
    assert!(shown.drawn.get() != drawn || ASKED.load(Ordering::Relaxed) > asked);
    assert!(ASKED.load(Ordering::Relaxed) > asked);
}

fn a_panic_in_a_drawing_comes_out_of_run() {
    let run = std::panic::catch_unwind(|| {
        App::new("dev.nativane.Canvas").run(|ui| {
            let main = ui.window().title("Fails").width(300).height(200);
            let draw = |_: &mut Pen, _: &()| panic!("the drawing has failed");
            main.child(canvas(ui, ui.state(()), draw).width(100).height(50));
        })
    });
    let Err(panic) = run else {
        panic!("run goes on with it");
    };
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"the drawing has failed")
    );
    wait_until("the end", || window("Fails").is_none());
}
