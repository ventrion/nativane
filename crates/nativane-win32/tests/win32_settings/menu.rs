//! The tests of menu.rs that change a setting of the session.

use nativane_core::{NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    ACTIVATE_KEYBOARD_LAYOUT_FLAGS, ActivateKeyboardLayout, GetKeyboardLayout, HKL, KLF_ACTIVATE,
    LoadKeyboardLayoutW, UnloadKeyboardLayout, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_E, VK_MENU,
    VK_OEM_MINUS, VK_OEM_PLUS, VK_S, VK_SHIFT, VK_W, VK_Y,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging::{self as wm, NONCLIENTMETRICSW};
use nativane_win32::windows::core::{PCWSTR, w};

use crate::common::looks::{contrast, luminance};
use crate::common::menu::*;
use crate::common::resize::until;
use crate::support::{Ui, client, content, outer};
use crate::user::{move_pointer, press};

/// The keyboard of a country while this lives.
struct Keyboard {
    before: HKL,
    own: HKL,
}

impl Keyboard {
    fn of(name: PCWSTR) -> Keyboard {
        // SAFETY: the name ends with a zero.
        unsafe {
            let before = GetKeyboardLayout(0);
            let own = LoadKeyboardLayoutW(name, KLF_ACTIVATE).unwrap();
            ActivateKeyboardLayout(own, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)).unwrap();
            Keyboard { before, own }
        }
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        // SAFETY: takes the handles that Windows has given.
        unsafe {
            let _ = ActivateKeyboardLayout(self.before, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0));
            if self.own != self.before {
                let _ = UnloadKeyboardLayout(self.own);
            }
        }
    }
}

/// Keys that are held, one that is pressed, and what they choose.
type Stroke<'a> = (&'a [VIRTUAL_KEY], VIRTUAL_KEY, Option<NodeId>);

const ZERO: VIRTUAL_KEY = VIRTUAL_KEY(b'0' as u16);
const ONE: VIRTUAL_KEY = VIRTUAL_KEY(b'1' as u16);
const SIX: VIRTUAL_KEY = VIRTUAL_KEY(b'6' as u16);

#[test]
fn a_shortcut_is_the_letter_of_the_keyboard() {
    let scene = Scene::new();
    let ui = &scene.ui;
    let item = |shortcut| scene.item(scene.file, &[titled(shortcut), keys(shortcut)]);
    let [close, first, plus, minus, last, euro] = [
        "Ctrl+W",
        "Ctrl+1",
        "Ctrl+Plus",
        "Ctrl+Minus",
        "Ctrl+Alt+Y",
        "Ctrl+Alt+E",
    ]
    .map(item);
    let all: &[(PCWSTR, &[Stroke])] = &[
        (
            w!("00000409"),
            &[
                (&[VK_CONTROL], ONE, Some(first)),
                (&[VK_CONTROL, VK_SHIFT], ONE, None),
                (&[VK_CONTROL], VK_OEM_PLUS, Some(plus)),
                (&[VK_CONTROL, VK_SHIFT], VK_OEM_PLUS, Some(plus)),
                (&[VK_CONTROL, VK_MENU], VK_E, Some(euro)),
            ],
        ),
        (
            w!("00000407"),
            &[
                (&[VK_CONTROL], ONE, Some(first)),
                (&[VK_CONTROL], VK_OEM_PLUS, Some(plus)),
                // Types `=`, and has nothing to do with `+` here.
                (&[VK_CONTROL, VK_SHIFT], ZERO, None),
                (&[VK_CONTROL], VK_OEM_MINUS, Some(minus)),
                (&[VK_CONTROL, VK_MENU], VK_Y, Some(last)),
            ],
        ),
        (
            w!("0000040c"),
            &[
                // A digit needs Shift.
                (&[VK_CONTROL, VK_SHIFT], ONE, Some(first)),
                (&[VK_CONTROL], ONE, None),
                (&[VK_CONTROL], SIX, Some(minus)),
                (&[VK_CONTROL], VK_OEM_PLUS, Some(plus)),
                (&[VK_CONTROL, VK_SHIFT], VK_OEM_PLUS, Some(plus)),
            ],
        ),
    ];
    scene.show();
    for (keyboard, strokes) in all {
        let _keyboard = Keyboard::of(*keyboard);
        for (held, key, item) in *strokes {
            press(held, *key);
            // It comes after whatever the key before has done.
            press(&[VK_CONTROL], VK_W);
            let expected: Vec<_> = item.iter().copied().chain([close]).collect();
            // SAFETY: the name ends with a zero.
            let name = unsafe { keyboard.to_string() }.unwrap();
            let what = format!("{name}: {held:?} {key:?}");
            assert_eq!(scene.chosen(expected.len()), expected, "{what}");
        }
    }

    // AltGr, which is Ctrl and Alt, and a letter.
    let _keyboard = Keyboard::of(w!("00000407"));
    press(&[VK_CONTROL, VK_MENU], VK_E);
    assert_eq!(scene.chosen(1), [euro]);
    scene.focus_input();
    press(&[VK_CONTROL, VK_MENU], VK_E);
    press(&[VK_CONTROL, VK_MENU], VK_Y);
    assert_eq!(scene.chosen(1), [last]);
    assert_eq!(content(scene.control()), "€");
    // The names of the keys are those of the keyboard.
    ui.set(close, PropertyId::Text, "Close");
    ui.settle();
    assert_eq!(scene.bar().menu(0).entry(0).0, "Close\tStrg+W");
}

/// Windows has no documented colours for a dark menu, so the backend draws it.
#[test]
fn a_menu_is_dark_where_the_user_wants_that() {
    let scene = Scene::with(Ui::dark());
    let ui = &scene.ui;
    let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
    scene.item(
        scene.file,
        &[titled("Wrap"), (PropertyId::Checked, true.into())],
    );
    let off = scene.item(scene.file, &[titled("Disabled")]);
    ui.set(off, PropertyId::Enabled, false);
    scene.add(scene.file, WidgetKind::Separator, &[]);
    let more = scene.add(scene.file, WidgetKind::Menu, &[titled("More")]);
    scene.item(more, &[titled("Inner")]);
    scene.add(scene.window, WidgetKind::Menu, &[titled("View")]);
    scene.show();
    move_pointer(0, 0);
    let handle = scene.handle();
    for is_dark in [true, false, true] {
        ui.choose_dark(is_dark);
        assert_eq!(client(handle), (300, 200));
        let is_right = move |area| {
            let picture = screen(area);
            let (ground, ratio) = contrast(&picture, 2..picture[0].len() - 2);
            (luminance(ground) < 0.1) == is_dark && ratio >= 3.0
        };
        for place in 0..2 {
            let entry = || scene.bar().area(Some(handle), place);
            ui.wait_for("the look of the bar", || is_right(entry()));
        }
        // Also behind the entries, and below them, where Windows has a line.
        let entry = scene.bar().area(Some(handle), 1);
        let mut rest = entry;
        rest.left = entry.right + 5;
        rest.right = rest.left + 50;
        rest.bottom = outer(ui.handle(scene.input)).top;
        assert!(rest.bottom >= entry.bottom);
        for row in screen(rest) {
            assert_eq!(luminance(row[0]) < 0.1, is_dark, "{row:?}");
        }
        scene.in_menu(move |user| {
            user.press_for(VK_DOWN, || user.open() == 1);
            user.press_for(VK_DOWN, || user.bar.menu(0).is_marked(1));
            for place in [0, 1, 4] {
                until(|| is_right(user.bar.menu(0).area(None, place)));
            }
        });
    }
    press(&[VK_CONTROL], VK_S);
    assert_eq!(scene.chosen(1), [save]);
}

#[test]
fn dark_entries_are_named_for_assistive_technology() {
    named_and_found(Scene::with(Ui::dark()));
}

#[test]
fn a_dark_window_that_fills_the_screen_stays_so_at_another_scale() {
    at_another_scale_with_the_whole_screen(|| Scene::with(Ui::dark()));
}

#[test]
fn a_dark_bar_has_its_lines_at_another_scale() {
    the_bar_at_another_scale(|| Scene::with(Ui::dark()));
}

/// A larger font of the menus while this lives, as a user may choose it. Nothing is
/// written into the profile, so Windows announces nothing.
struct LargerMenus(NONCLIENTMETRICSW);

impl LargerMenus {
    fn new() -> LargerMenus {
        let mut before = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: it says how large it is, and is there for the call to write into.
        let read = unsafe {
            wm::SystemParametersInfoW(
                wm::SPI_GETNONCLIENTMETRICS,
                before.cbSize,
                Some((&raw mut before).cast()),
                wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        read.unwrap();
        let mut larger = before;
        larger.lfMenuFont.lfHeight *= 2;
        larger.iMenuHeight *= 2;
        // Made before the choice, so that it is taken back whatever follows.
        let chosen = LargerMenus(before);
        choose_metrics(&larger);
        chosen
    }
}

impl Drop for LargerMenus {
    fn drop(&mut self) {
        choose_metrics(&self.0);
    }
}

fn choose_metrics(metrics: &NONCLIENTMETRICSW) {
    // SAFETY: it says how large it is, and is there until the call returns.
    let written = unsafe {
        wm::SystemParametersInfoW(
            wm::SPI_SETNONCLIENTMETRICS,
            metrics.cbSize,
            Some((&raw const *metrics).cast_mut().cast()),
            wm::SPIF_SENDCHANGE,
        )
    };
    written.unwrap();
}

/// Windows makes the window as much higher as one line grows, but not for more lines,
/// nor what a maximized window goes back to.
#[test]
fn a_larger_font_of_the_menus_takes_nothing_from_the_content() {
    for (is_dark, more) in [(false, 9), (false, 0), (true, 9), (true, 0)] {
        let scene = Scene::with(if is_dark { Ui::dark() } else { Ui::new() });
        for n in 0..more {
            let title = titled(&format!("Menu {n}"));
            scene.add(scene.window, WidgetKind::Menu, &[title]);
        }
        let ui = &scene.ui;
        ui.settle();
        let handle = scene.handle();
        let height = || {
            let area = outer(handle);
            area.bottom - area.top
        };
        let before = height();
        let inside = || {
            let frame = ui.observe(scene.window).frame;
            (client(handle), (frame.width, frame.height))
        };
        let kept = ((300, 200), (300.0, 200.0));
        let what = format!("dark: {is_dark}, {more} more Menus");
        assert_eq!(inside(), kept, "{what}");
        let menus = LargerMenus::new();
        ui.announce_settings();
        assert!(height() > before, "{what}: the bar is as it was");
        assert_eq!(inside(), kept, "{what}");
        drop(menus);
        ui.announce_settings();
        assert_eq!(inside(), kept, "{what}, as before");
        assert_eq!(height(), before, "{what}, as before");

        // The same while the window fills the screen, for a bar of one line.
        if more > 0 {
            continue;
        }
        show_as(ui, handle, wm::SW_MAXIMIZE);
        let menus = LargerMenus::new();
        ui.announce_settings();
        show_as(ui, handle, wm::SW_RESTORE);
        assert_eq!(inside(), kept, "{what}, maximized");
        show_as(ui, handle, wm::SW_MAXIMIZE);
        drop(menus);
        ui.announce_settings();
        show_as(ui, handle, wm::SW_RESTORE);
        assert_eq!(inside(), kept, "{what}, maximized, as before");

        // A program may change the font and announce nothing. Then the backend hears of
        // it as the window is restored, which has not the size that it had.
        show_as(ui, handle, wm::SW_MAXIMIZE);
        let menus = LargerMenus::new();
        show_as(ui, handle, wm::SW_RESTORE);
        assert_eq!(inside(), kept, "{what}, unannounced");
        drop(menus);
    }
}
