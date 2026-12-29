//! The looks of Tabs that need a setting of the session, and a change of it.

use nativane_core::{NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::HWND;

use crate::common::layout::rescale;
use crate::common::looks::{contrast, luminance};
use crate::common::tabs::{Page, arrows, tab_rect, tabs};
use crate::support::{Ui, outer};
use crate::user::move_the_pointer_away;

type Picture = Vec<Vec<[u8; 3]>>;

struct Shown {
    window: NodeId,
    tabs: NodeId,
    pages: Vec<Page>,
    /// A label that is on no page.
    beside: NodeId,
}

/// Three pages, of which the last is disabled.
fn shown(ui: &Ui) -> Shown {
    let (node, pages) = tabs(ui, &["Some words", "Some words ", "Some words  "]);
    ui.set(pages[2].tab, PropertyId::Enabled, false);
    ui.length(node, PropertyId::Width, 330.0);
    let beside = ui.text(WidgetKind::Label, "Some words");
    let (window, _) = ui.window(&[node, beside]);
    ui.settle();
    move_the_pointer_away();
    Shown {
        window,
        tabs: node,
        pages,
        beside,
    }
}

/// The part of a picture of the control where the text of a tab is.
fn tab(picture: &Picture, control: HWND, tab: usize) -> Picture {
    let area = tab_rect(control, tab);
    let rows = &picture[area.top as usize + 1..area.bottom as usize - 1];
    let columns = area.left as usize + 5..area.right as usize - 5;
    rows.iter()
        .map(|row| row[columns.clone()].to_vec())
        .collect()
}

/// How bright what is behind each of the tabs, the label and the page is, and how the
/// texts stand out from it.
#[track_caller]
fn check(ui: &Ui, shown: &Shown, is_dark: bool) {
    let control = ui.handle(shown.tabs);
    let picture = ui.picture(shown.tabs);
    let mut ratios = Vec::new();
    for place in 0..3 {
        let tab = tab(&picture, control, place);
        let (ground, ratio) = contrast(&tab, 0..tab[0].len());
        assert_eq!(luminance(ground) < 0.1, is_dark, "tab {place}: {ground:?}");
        ratios.push(ratio);
    }
    assert!(ratios[0] > 7.0 && ratios[1] > 7.0, "{ratios:?}");
    assert!((2.0..ratios[1] - 2.0).contains(&ratios[2]), "{ratios:?}");
    let label = ui.picture(shown.pages[0].label);
    let (ground, ratio) = contrast(&label, 0..label[0].len());
    assert_eq!(luminance(ground) < 0.1, is_dark, "{ground:?}");
    assert!(ratio > 7.0, "{ratio}");
    let page = ui.picture(shown.pages[0].tab);
    assert_eq!(page[page.len() - 1][page[0].len() - 1], ground);
}

#[test]
fn tabs_follow_dark_mode_also_while_they_are_open() {
    let ui = Ui::dark();
    let shown = shown(&ui);
    check(&ui, &shown, true);
    ui.choose_dark(false);
    check(&ui, &shown, false);
    ui.choose_dark(true);
    check(&ui, &shown, true);
    rescale(&ui, shown.window, 192);
    ui.settle();
    check(&ui, &shown, true);
    // The buttons that scroll the tabs are dark as well.
    ui.length(shown.tabs, PropertyId::Width, 120.0);
    ui.settle();
    let control = ui.handle(shown.tabs);
    let (all, place) = (outer(control), outer(arrows(control).unwrap()));
    let picture = ui.picture(shown.tabs);
    let rows = (place.top - all.top) as usize..(place.bottom - all.top) as usize;
    let columns = (place.left - all.left) as usize..(place.right - all.left) as usize;
    let part: Picture = picture[rows]
        .iter()
        .map(|row| row[columns.clone()].to_vec())
        .collect();
    let (ground, ratio) = contrast(&part, 0..part[0].len());
    assert!(luminance(ground) < 0.1, "{ground:?}");
    assert!(ratio > 3.0, "{ratio}");
}

/// Windows draws them with its own colours there, all but the text of a disabled one.
#[test]
fn tabs_have_the_colours_of_a_contrast_theme() {
    let ui = Ui::dark();
    let shown = shown(&ui);
    ui.choose_contrast(true);
    let control = ui.handle(shown.tabs);
    let picture = ui.picture(shown.tabs);
    let label = ui.picture(shown.pages[0].label);
    let (ground, ratio) = contrast(&label, 0..label[0].len());
    assert!(ratio > 7.0, "{ratio} on {ground:?}");
    let texts = [0, 1, 2].map(|place| {
        let tab = tab(&picture, control, place);
        contrast(&tab, 0..tab[0].len())
    });
    assert!(texts.iter().all(|(_, ratio)| *ratio > 4.0), "{texts:?}");
    assert_ne!(
        texts[1].1, texts[2].1,
        "the disabled one looks like the others"
    );
    let page = ui.picture(shown.pages[0].tab);
    assert_eq!(page[page.len() - 1][page[0].len() - 1], ground);
    // Light or dark is then what Windows has for the theme before.
    ui.choose_contrast(false);
    check_beside(&ui, &shown);
}

/// The same with the look that the window has, where a light page has a colour of its own.
#[track_caller]
fn check_beside(ui: &Ui, shown: &Shown) {
    let ground = |node| {
        let picture = ui.picture(node);
        contrast(&picture, 0..picture[0].len()).0
    };
    let around = ground(shown.beside);
    let is_dark = luminance(around) < 0.1;
    check(ui, shown, is_dark);
    assert_eq!(ground(shown.pages[0].label) != around, !is_dark);
}

#[test]
fn a_light_page_has_its_own_colour_again_after_a_contrast_theme() {
    let ui = Ui::new();
    let shown = shown(&ui);
    check_beside(&ui, &shown);
    for _ in 0..2 {
        ui.choose_contrast(true);
        ui.choose_contrast(false);
        check_beside(&ui, &shown);
    }
}
