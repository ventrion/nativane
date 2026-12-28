//! The tests of select.rs that change a setting of the session.

use crate::common::looks::{contrast, luminance};
use crate::common::select::*;
use crate::support::{Ui, outer, send};
use crate::user::bring_to_front;
use nativane_core::{Align, PropertyId};
use nativane_win32::windows::Win32::Foundation::{HWND, RECT};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HDC, IntersectClipRect, ReleaseDC,
    SRCCOPY, SelectObject,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

/// What is on the screen there, as rows of red, green and blue.
pub fn on_screen(area: RECT) -> Vec<Vec<[u8; 3]>> {
    drawn(size(area), |context, screen| {
        let (width, height) = size(area);
        let (x, y) = (area.left, area.top);
        // SAFETY: both contexts are there while this runs.
        unsafe { BitBlt(context, 0, 0, width, height, Some(screen), x, y, SRCCOPY) }.unwrap();
    })
}

/// What a control prints of itself, but for what is right of `right`, which is not
/// to be drawn on, as if it were off the screen.
fn printed(control: HWND, right: Option<i32>) -> Vec<Vec<[u8; 3]>> {
    let (width, height) = size(outer(control));
    drawn((width, height), |context, _| {
        if let Some(right) = right {
            // SAFETY: the context is there while this runs.
            unsafe { IntersectClipRect(context, 0, 0, right, height) };
        }
        // `PRF_CLIENT`.
        send(control, wm::WM_PRINTCLIENT, context.0 as usize, 4);
    })
}

/// A picture of this size, which `draw` paints with a context for it and one of the
/// screen.
fn drawn((width, height): (i32, i32), draw: impl FnOnce(HDC, HDC)) -> Vec<Vec<[u8; 3]>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // From the top.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    // SAFETY: each object is deleted once, and there is room for all the pixels.
    let lines = unsafe {
        let screen = GetDC(None);
        let context = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(context, bitmap.into());
        draw(context, screen);
        SelectObject(context, before);
        let place = Some(bytes.as_mut_ptr().cast());
        let lines = GetDIBits(
            context,
            bitmap,
            0,
            height as u32,
            place,
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(context);
        ReleaseDC(None, screen);
        lines
    };
    assert_eq!(lines, height);
    let rows = bytes.chunks_exact(width as usize * 4);
    rows.map(|row| {
        let pixels = row.as_chunks::<4>().0.iter();
        pixels
            .map(|[blue, green, red, _]| [*red, *green, *blue])
            .collect()
    })
    .collect()
}

#[test]
fn a_select_and_its_list_can_be_read_in_dark_mode_and_in_a_contrast_theme() {
    for is_dark in [true, false] {
        let ui = if is_dark {
            Ui::dark()
        } else {
            Ui::high_contrast()
        };
        let [node, disabled] = [(); 2].map(|()| select(&ui, &["Letter", "Legal"], "Letter"));
        ui.set(disabled, PropertyId::Enabled, false);
        for node in [node, disabled] {
            ui.length(node, PropertyId::Width, 160.0);
        }
        let (window, column) = ui.window(&[node, disabled]);
        ui.set(column, PropertyId::Align, Align::Start);
        ui.settle();
        bring_to_front(&ui, window);
        let mut hard_to_read = Vec::new();
        for (name, node) in [("enabled", node), ("disabled", disabled)] {
            let (ground, ratio) = contrast(&ui.picture(node), 4..60);
            if luminance(ground) > 0.1 || ratio < 3.0 {
                hard_to_read.push(format!("{name}: {ratio:.2} on {ground:?}"));
            }
        }
        open(&ui, node);
        let area = outer(info(ui.handle(node)).hwndList);
        // The one that is not chosen. Windows may let the list appear slowly.
        let height = size(area).1 / 2;
        ui.wait_for("the list can be read", || {
            let (ground, ratio) = contrast(&on_screen(area)[height as usize..], 4..60);
            luminance(ground) <= 0.1 && ratio >= 4.5
        });
        key(&ui, node, VK_ESCAPE);
        assert!(hard_to_read.is_empty(), "dark {is_dark}: {hard_to_read:?}");
        if !is_dark {
            continue;
        }
        // The backend writes the text of the disabled one where Windows would.
        let tops = [node, disabled].map(|node| {
            ui.length(node, PropertyId::Height, 48.0);
            ui.settle();
            let picture = ui.picture(node);
            let ground = luminance(picture[40][70]);
            let mut rows = picture[4..40].iter();
            rows.position(|row| {
                let mut pixels = row[5..40].iter();
                pixels.any(|pixel| luminance(*pixel) - ground > 0.1)
            })
        });
        assert!(tops[0].is_some() && tops[0] == tops[1], "{tops:?}");
    }
}

#[test]
fn a_select_follows_a_change_between_light_and_dark() {
    let ui = Ui::dark();
    let [node, disabled] = [(); 2].map(|()| select(&ui, &["Letter", "Legal"], "Letter"));
    ui.set(disabled, PropertyId::Enabled, false);
    for node in [node, disabled] {
        ui.length(node, PropertyId::Width, 160.0);
    }
    let (window, column) = ui.window(&[node, disabled]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    bring_to_front(&ui, window);
    let is_of = |ground: [u8; 3], is_dark: bool| match is_dark {
        true => luminance(ground) <= 0.1,
        false => luminance(ground) >= 0.4,
    };
    for is_dark in [true, false, true] {
        // With the list open, which closes without a choice.
        open(&ui, node);
        key(&ui, node, VK_DOWN);
        ui.choose_dark(is_dark);
        if is_open(&ui, node) {
            key(&ui, node, VK_ESCAPE);
        }
        assert_eq!(shown(&ui, node), ("Letter".into(), 0), "dark {is_dark}");
        assert_eq!(ui.take_events(), [], "dark {is_dark}");
        ui.wait_for("the closed controls have the look", || {
            let (ground, ratio) = contrast(&ui.picture(node), 4..60);
            let (other, _) = contrast(&ui.picture(disabled), 4..60);
            is_of(ground, is_dark) && ratio >= 3.0 && is_of(other, is_dark)
        });
        open(&ui, node);
        let area = outer(info(ui.handle(node)).hwndList);
        let height = size(area).1 / 2;
        ui.wait_for("the list has the look", || {
            let (ground, ratio) = contrast(&on_screen(area)[height as usize..], 4..60);
            is_of(ground, is_dark) && ratio >= 4.5
        });
        key(&ui, node, VK_ESCAPE);
        assert_eq!(ui.take_events(), [], "dark {is_dark}");
    }
}

#[test]
fn a_disabled_dark_select_that_is_partly_off_the_screen_keeps_its_ground() {
    let ui = Ui::dark();
    let node = select(&ui, &["Letter"], "Letter");
    ui.set(node, PropertyId::Enabled, false);
    ui.length(node, PropertyId::Width, 160.0);
    ui.window(&[node]);
    ui.settle();
    let combo = ui.handle(node);
    let field = info(combo).rcItem;
    // A point of the field without text, and left of the corner.
    let (x, y) = ((field.right - 3) as usize, (field.top + 1) as usize);
    let ground = printed(combo, None)[y][x];
    assert!(luminance(ground) <= 0.1, "{ground:?}");
    assert_eq!(printed(combo, Some(field.right - 1))[y][x], ground);
}
