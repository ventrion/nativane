//! The CSS of section 5 of the architecture document.

use std::collections::HashMap;
use std::fmt::Write;

use nativane_core::grid::Cell;
use nativane_core::{Align, AlignSelf, EnumValue, PropertyId, ScrollAxis, Value, WidgetKind};

/// The longest length, in pixels. Larger ones count as this (section 5).
const MAX_LENGTH: f64 = 33_554_432.0;

/// The rules that hold for every node whatever its properties, adopted by the
/// shadow root. What depends on a property is written on the element itself.
///
/// The margins of the browser's style sheet go; the borders and paddings of
/// controls stay, as they are the decoration that is part of their size. The
/// `:host` rules keep pseudo-elements that the page puts on every element off
/// the host.
///
/// A ScrollView is three elements. The outer one is the item of the layout: the room
/// of the bar does not count there, as `shrink` counts from the size of the content
/// box, and the outer one can say how small it gets. In a horizontal one that is
/// what the grid is for: its column makes the `min-content` width zero, which no
/// other rule does, and leaves the `max-content` width as it is. The second one
/// scrolls. `overflow-x: scroll` keeps the room of its bar also while there is
/// nothing to scroll; `scrollbar-gutter` does that only for a vertical one. The
/// third one cuts off what sticks out across the axis: the second one could be
/// scrolled there, by the focus or a script, and the user could not scroll back.
///
/// The `:has` rule is the one of section 5 for the containers around a ScrollView
/// that does not fill its container on its axis, `nv-fills`. One that does has its
/// natural size there from the second element and not as a `width` or `height` of its
/// own, on which `stretch` would have no effect. For a width that takes `contain`:
/// the content width of a flexbox does not follow from `flex-basis`.
///
/// A Table gives way in both directions like a ScrollView, with the same grid around
/// it. What scrolls in it has the natural size of the Table as its own, whatever the
/// rows and the bars are. Its border is drawn over it and takes no room, as the columns
/// fill the Table. The header is 28 px high and a row, too, as `table/mod.rs` has it.
///
/// A List is as wide by nature as `nv-natural` in it, in the same grid, and as high as that
/// says or as a ScrollView that fills its container; what scrolls lies over that. Each row
/// is in an `nv-item`, whose height counts and not that of the row, once it is known.
///
/// Tabs are a row of tabs and all pages in one place. The row is in a grid of one column,
/// which has no `min-content` width, like a horizontal ScrollView. That of the pages is
/// `100%` wide and not `1fr`, or the widest page would not count for the smallest width.
/// A page that is not shown is there for the layout, and what the page around has put into it
/// cannot make itself visible again through `opacity`.
///
/// The element in a NativeHost gets the frame of the node, and the node the
/// natural size of the element. Only as an item along the main axis does an
/// element grow and shrink away from a size that its own style sheet gives it,
/// so that axis is the vertical one: a height is given more often than a width.
/// Without `min-height: 0` an element would not shrink below its content. An
/// element that is positioned absolutely is so in the frame, not in the page.
pub(crate) const STYLE_SHEET: &str = "
:host::before, :host::after { content: none !important; }
* { box-sizing: border-box; margin: 0; position: static; overflow: visible; }
[hidden] { display: none !important; }
div { border: 0; padding: 0; }
label { display: block; border: 0; padding: 0; }
.nv-window { display: flex; flex-direction: column; flex-wrap: nowrap; align-items: stretch;
    justify-content: flex-start; width: 100%; height: 100%; }
.nv-column { display: flex; flex-direction: column; flex-wrap: nowrap; }
.nv-row { display: flex; flex-direction: row; flex-wrap: nowrap; }
.nv-layout { display: grid; grid-auto-rows: max-content; justify-content: start;
    align-content: start; }
.nv-box { display: flex; flex-direction: column; flex-wrap: nowrap; align-items: flex-start; }
.nv-column, .nv-row, .nv-horizontal, .nv-layout { min-height: auto; }
:is(.nv-column, .nv-row, .nv-horizontal, .nv-content, .nv-tabs):has(:is(.nv-vertical:not(.nv-fills), .nv-table, .nv-list:not(.nv-fills)):not(.nv-vertical.nv-fills *, .nv-list.nv-fills *, [hidden], [hidden] *)) {
    min-height: 0; }
.nv-vertical { display: flex; flex-direction: column; min-height: 0; }
.nv-horizontal { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); min-width: 0; }
.nv-scroller { display: flex; flex: 1 1 auto; min-width: 0; min-height: 0; overflow-anchor: none; }
.nv-vertical > .nv-scroller { flex-direction: column; overflow: hidden auto;
    scrollbar-gutter: stable; }
.nv-vertical.nv-fills > .nv-scroller { flex-basis: 100px; }
.nv-horizontal.nv-fills { display: flex; flex-direction: row; }
.nv-horizontal.nv-fills > .nv-scroller { contain: inline-size; contain-intrinsic-width: 100px; }
.nv-horizontal > .nv-scroller { flex-direction: row; overflow: scroll hidden; }
.nv-scrolled { display: flex; flex: 1 0 auto; align-items: stretch; }
.nv-vertical > * > .nv-scrolled { flex-direction: column; overflow: clip visible; }
.nv-horizontal > * > .nv-scrolled { flex-direction: row; overflow: visible clip; }
.nv-dialog:modal { position: fixed; inset: 0; margin: auto; }
.nv-dialog[open] { display: flex; flex-direction: column; flex-wrap: nowrap; align-items: stretch;
    width: fit-content; height: fit-content; max-width: calc(100% - 16px);
    max-height: calc(100% - 16px); overflow: auto; padding: 0; border-radius: 8px;
    border: 1px solid light-dark(#0000002e, #ffffff3d); background: Canvas; color: CanvasText;
    box-shadow: 0 8px 32px #0006; }
.nv-dialog::backdrop { background: light-dark(#00000052, #000000a6); }
.nv-title { flex: none; padding: 12px 16px 0; font-size: 15px; font-weight: 600;
    overflow-wrap: anywhere; }
.nv-content { display: flex; flex-direction: column; flex-wrap: nowrap; align-items: stretch;
    flex: 0 1 auto; min-width: min-content; min-height: min-content; max-width: 100%; }
.nv-message[open] { min-width: min(280px, calc(100% - 16px)); max-width: min(480px, calc(100% - 16px)); }
.nv-said { flex: 0 1 auto; min-height: 48px; overflow: auto; padding: 16px 16px 0;
    overflow-wrap: anywhere; }
.nv-said > .nv-title { padding: 0; white-space: pre-wrap; }
.nv-text { margin: 0; white-space: pre-wrap; }
.nv-title:not([hidden]) + .nv-text { margin-top: 8px; }
.nv-buttons { display: flex; flex-flow: row wrap; justify-content: flex-end; gap: 8px;
    flex: none; padding: 16px; }
.nv-buttons > .nv-button { max-width: 100%; min-width: 72px; }
.nv-buttons button { white-space: pre-wrap; overflow-wrap: anywhere; padding: 2px 12px; }
.nv-buttons > [hidden] { display: none; }
.nv-label { overflow-wrap: normal; }
.nv-h1 { font-size: 2em; line-height: 1.25; font-weight: bold; }
.nv-h2 { font-size: 1.5em; line-height: 1.25; font-weight: bold; }
button, input, select, textarea { font: inherit; letter-spacing: inherit; }
button, select { white-space: pre; }
.nv-button, .nv-text-input, .nv-text-area, .nv-select { display: flex; flex-direction: column; }
.nv-button > button, .nv-text-input > input, .nv-select > select {
    flex: 1 1 auto; min-width: 0; min-height: 0; }
.nv-text-area > input { flex: none; min-width: 0; height: 0; border-block: 0; padding-block: 0;
    visibility: hidden; }
.nv-text-area > textarea { flex: 1 1 auto; width: 0; min-width: 100%; min-height: 0; resize: none;
    overflow: auto; white-space: inherit; overflow-wrap: break-word; }
.nv-button > button.nv-primary { border: 2px solid light-dark(#0067d8, #99c8ff); padding: 1px 6px;
    border-radius: 4px; background: light-dark(#0067d8, #99c8ff);
    color: light-dark(#fff, #10243d); }
.nv-button > button.nv-primary:hover { filter: brightness(0.92); }
.nv-button > button.nv-primary:active { filter: brightness(0.84); }
.nv-button > button.nv-primary:focus-visible { outline: 2px solid light-dark(#0067d8, #99c8ff);
    outline-offset: 2px; }
.nv-button > button.nv-primary:disabled { filter: none; border-color: #80808040;
    background: #80808026; color: GrayText; }
@media (forced-colors: active) {
    .nv-button > button.nv-primary:enabled { forced-color-adjust: none; border-color: Highlight;
        background: Highlight; color: HighlightText; }
}
.nv-slider, .nv-progress-bar { display: flex; flex-direction: column; justify-content: center; }
.nv-slider > input, .nv-progress-bar > progress { min-width: 0; min-height: 0; width: auto;
    contain: inline-size; contain-intrinsic-inline-size: 160px; }
.nv-slider > input { flex: 1 1 auto; }
.nv-image { position: relative; overflow: clip; }
.nv-image > div { width: 100%; }
.nv-image > img { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
.nv-image > img[hidden] { display: none; }
.nv-checkbox { display: flex; flex-direction: row; align-items: center; gap: 6px; white-space: pre; }
.nv-checkbox > input { flex: none; }
.nv-radio-group { display: flex; flex-direction: column; white-space: pre; }
.nv-radio-group > label { display: flex; flex-direction: row; align-items: center; gap: 6px; }
.nv-radio-group > label > input { flex: none; }
.nv-checkbox > input:disabled + span, .nv-radio-group input:disabled + span { color: GrayText; }
.nv-toggle { display: flex; flex-direction: row; align-items: center; justify-content: flex-end;
    gap: 12px; white-space: pre; }
.nv-toggle > span { margin-right: auto; min-width: 0; overflow: hidden; }
.nv-toggle > span:has(+ input:disabled) { color: GrayText; }
.nv-toggle > input { flex: none; appearance: none; width: 36px; height: 20px; border-radius: 10px;
    border: 1px solid light-dark(#767676, #8f8f8f); background:
    radial-gradient(circle closest-side, light-dark(#5c5c5c, #c4c4c4) 70%, transparent 78%)
    left / 18px 100% no-repeat light-dark(#fff, #2b2b2b); }
.nv-toggle > input:hover { filter: brightness(0.92); }
.nv-toggle > input:checked { border-color: light-dark(#0075ff, #99c8ff); background:
    radial-gradient(circle closest-side, light-dark(#fff, #10243d) 70%, transparent 78%)
    right / 18px 100% no-repeat light-dark(#0075ff, #99c8ff); }
.nv-toggle > input:disabled { filter: none; opacity: 0.4; }
@media (forced-colors: active) {
    .nv-toggle > input { forced-color-adjust: none; border-color: ButtonText; background:
        radial-gradient(circle closest-side, ButtonText 70%, transparent 78%)
        left / 18px 100% no-repeat Canvas; }
    .nv-toggle > input:checked { border-color: Highlight; background:
        radial-gradient(circle closest-side, HighlightText 70%, transparent 78%)
        right / 18px 100% no-repeat Highlight; }
    .nv-toggle > input:disabled { border-color: GrayText; opacity: 1; background:
        radial-gradient(circle closest-side, GrayText 70%, transparent 78%)
        left / 18px 100% no-repeat Canvas; }
    .nv-toggle > input:checked:disabled {
        background-position: right; }
}
.nv-table { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); min-width: 0;
    min-height: 0; position: relative; isolation: isolate; }
.nv-table::after { content: ''; position: absolute; inset: 0; z-index: 2; pointer-events: none;
    border: 1px solid light-dark(#00000040, #ffffff4d); }
.nv-table:has(> .nv-grid:focus-visible)::after { border: 2px solid light-dark(#0067d8, #99c8ff); }
.nv-grid { contain: size; min-width: 0; min-height: 0; overflow: auto; overflow-anchor: none;
    outline: none; background: light-dark(#fff, #1e1e1e); user-select: none;
    -webkit-user-select: none; }
.nv-headers { display: flex; position: sticky; top: 0; z-index: 1; height: 28px;
    min-width: var(--nv-width); background: light-dark(#f3f3f3, #2d2d2d);
    border-bottom: 1px solid light-dark(#0003, #fff3); }
.nv-header { display: flex; align-items: center; gap: 4px; position: relative; min-width: 0;
    padding: 0 8px; overflow: hidden; white-space: pre; font-weight: 600; }
.nv-header > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.nv-header[aria-sort]::after { flex: none; font-size: 9px; }
.nv-header[aria-sort=ascending]::after { content: '▲'; content: '▲' / ''; }
.nv-header[aria-sort=descending]::after { content: '▼'; content: '▼' / ''; }
.nv-clickable:hover { background: light-dark(#0000000f, #ffffff14); }
.nv-clickable:active { background: light-dark(#0000001f, #ffffff24); }
.nv-grip { position: absolute; top: 0; right: 0; bottom: 0; width: 8px; cursor: col-resize;
    touch-action: none; border-right: 1px solid light-dark(#0003, #fff3); }
.nv-rows { position: relative; min-width: var(--nv-width); }
.nv-slice { position: sticky; }
.nv-line { display: flex; height: 28px; contain: strict; }
.nv-apart { position: absolute; left: 0; right: 0; }
.nv-cell { min-width: 0; padding: 4px 8px; overflow: hidden; white-space: pre;
    text-overflow: ellipsis; }
.nv-line:hover { background: light-dark(#0000000a, #ffffff0f); }
.nv-line[aria-selected=true] { background: light-dark(#dcdcdc, #4a4a4a); }
.nv-grid:focus > * > * > .nv-line[aria-selected=true], .nv-grid:focus > * > .nv-line[aria-selected=true] {
    background: light-dark(#cce4ff, #1d4a78); }
.nv-grid:focus-visible .nv-line[data-active] { outline: 2px solid light-dark(#0067d8, #99c8ff);
    outline-offset: -2px; }
.nv-grid[aria-disabled] { pointer-events: none; color: GrayText; background: transparent; }
@media (forced-colors: active) {
    .nv-grid .nv-line[aria-selected=true], .nv-grid:focus > * > * > .nv-line[aria-selected=true],
    .nv-grid:focus > * > .nv-line[aria-selected=true] { forced-color-adjust: none;
        background: Highlight; color: HighlightText; }
    .nv-grid:focus-visible .nv-line[data-active] { outline-color: CanvasText; }
    .nv-grid[aria-disabled] .nv-line[aria-selected=true] { background: GrayText; color: Canvas; }
}
.nv-list { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); min-width: 0;
    min-height: 0; position: relative; }
.nv-natural { contain: size; contain-intrinsic-width: 240px; min-width: 0; min-height: 0; }
.nv-list.nv-fills > .nv-natural { contain-intrinsic-height: 100px !important; }
.nv-view { position: absolute; inset: 0; overflow: hidden auto; scrollbar-gutter: stable;
    overflow-anchor: none; outline: none; }
.nv-list:has(> .nv-view:focus-visible)::after { content: ''; position: absolute; inset: 0;
    pointer-events: none; border: 2px solid light-dark(#0067d8, #99c8ff); }
.nv-all { position: relative; isolation: isolate; }
.nv-known > .nv-item { position: absolute; left: 0; right: 0; height: var(--nv-row);
    overflow: hidden; }
.nv-known > .nv-item > * { height: 100% !important; min-height: 0 !important;
    max-height: none !important; }
.nv-tabs { display: flex; flex-direction: column; min-height: auto; overflow: clip; }
.nv-tab-row { display: grid; grid-template: auto / minmax(0, 1fr); flex: none; }
.nv-tab-row > div { display: flex; position: relative; overflow: auto hidden; scrollbar-width: none;
    background: light-dark(#0000000a, #ffffff0f); }
.nv-tab-row button { flex: none; appearance: none; border: 0; padding: 6px 14px;
    background: transparent; color: inherit; outline-offset: -2px; }
.nv-tab-row button:hover { background: light-dark(#0000000f, #ffffff14); }
.nv-tab-row button[aria-selected=true] { background: Canvas;
    box-shadow: inset 0 -2px light-dark(#0067d8, #99c8ff); }
.nv-tab-row button:is(:disabled, [aria-disabled]) { background: transparent; color: GrayText; }
.nv-tab-row button[aria-selected=true]:is(:disabled, [aria-disabled]) {
    box-shadow: inset 0 -2px GrayText; }
@media (forced-colors: active) {
    .nv-tab-row button[aria-selected=true] { forced-color-adjust: none; background: Highlight;
        color: HighlightText; }
    .nv-tab-row button[aria-selected=true]:is(:disabled, [aria-disabled]) {
        background: GrayText; color: Canvas; }
}
.nv-pages { flex: 1 1 auto; min-height: 0; display: grid; grid-template: minmax(0, 1fr) / 100%;
    border: 1px solid light-dark(#0003, #fff3); }
.nv-tab { grid-area: 1 / 1; display: flex; flex-direction: column; flex-wrap: nowrap;
    align-items: stretch; min-height: 0; overflow: clip; }
.nv-tab:not(.nv-shown) { visibility: hidden; opacity: 0; }
.nv-separator { display: flex; flex-direction: column; justify-content: center; }
.nv-separator::before { content: ''; flex: none; min-width: 1px; height: 1px;
    background: light-dark(#0003, #fff3); }
.nv-separator[aria-orientation=vertical] { flex-direction: row; }
.nv-separator[aria-orientation=vertical]::before { min-width: 0; min-height: 1px; width: 1px;
    height: auto; }
@media (forced-colors: active) {
    .nv-separator::before { forced-color-adjust: none; background: CanvasText; }
}
.nv-native-host { display: flex; flex-direction: row; position: relative; }
.nv-native-host > slot { display: flex; flex-direction: column; flex: 1 1 auto; min-width: 0; }
/* Chromium goes on scrolling an iframe with the wheel after it has become inert, and not
   again after that is over, until it has to draw the place anew. So one that is disabled
   looks different by too little to see. */
.nv-native-host[inert] { opacity: 0.999; }
::slotted(*) { min-height: 0; flex: 1 1 auto !important; align-self: stretch !important; }
";

/// What a node is in, as far as its style depends on that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    /// Anything whose children are ordinary items below each other, or nothing. And
    /// whether `align` stretches them.
    Column { stretches: bool },
    /// The same next to each other.
    Row { stretches: bool },
    /// A Window, which its child fills.
    Window,
    /// A ScrollView, whose child fills it and may be larger on this axis.
    ScrollView(ScrollAxis),
    /// A List, in which every row fills an area of its own. Its style counts only as long
    /// as it decides how high all rows are.
    List,
    /// A cell of a Grid, in which the child lies as in a Column, but for `grow`, which fills
    /// the width, and the `align` of the Grid, which places it in the height.
    Cell { align: Align },
}

/// The axis of a ScrollView.
pub(crate) fn axis(properties: &HashMap<PropertyId, Value>) -> ScrollAxis {
    match properties.get(&PropertyId::Axis) {
        Some(Value::Enum(EnumValue::ScrollAxis(axis))) => *axis,
        _ => ScrollAxis::Vertical,
    }
}

/// Whether a ScrollView fills its container along its own axis, so that its content
/// does not count for its size there. Along the main axis of the container `grow`
/// decides, across it `stretch`.
fn fills(properties: &HashMap<PropertyId, Value>, place: Place) -> bool {
    let (main, stretches) = match place {
        Place::Column { stretches } => (ScrollAxis::Vertical, stretches),
        Place::Row { stretches } => (ScrollAxis::Horizontal, stretches),
        Place::Window | Place::ScrollView(_) | Place::List | Place::Cell { .. } => return false,
    };
    if axis(properties) == main {
        return matches!(properties.get(&PropertyId::Grow), Some(Value::F64(grow)) if *grow > 0.0);
    }
    match properties.get(&PropertyId::AlignSelf) {
        Some(Value::Enum(EnumValue::AlignSelf(AlignSelf::Auto))) | None => stretches,
        Some(value) => *value == AlignSelf::Stretch.into(),
    }
}

/// The inline style of the box of a Dialog's child, which has the size that the
/// application asks for. It is never smaller than its content needs, see the
/// style sheet.
pub(crate) fn dialog_style(properties: &HashMap<PropertyId, Value>) -> String {
    let length = |property| match properties.get(&property) {
        Some(Value::Length(length)) => length.as_px().map_or_else(|| "auto".to_owned(), pixels),
        _ => "auto".to_owned(),
    };
    let width = length(PropertyId::Width);
    let height = length(PropertyId::Height);
    format!("width:{width};height:{height};")
}

/// The classes of the outer element of a ScrollView or a List.
pub(crate) fn view_class(
    kind: WidgetKind,
    properties: &HashMap<PropertyId, Value>,
    place: Place,
) -> &'static str {
    if kind == WidgetKind::List {
        return match fills(properties, place) {
            true => "nv-list nv-fills",
            false => "nv-list",
        };
    }
    match (axis(properties), fills(properties, place)) {
        (ScrollAxis::Vertical, false) => "nv-vertical",
        (ScrollAxis::Vertical, true) => "nv-vertical nv-fills",
        (ScrollAxis::Horizontal, false) => "nv-horizontal",
        (ScrollAxis::Horizontal, true) => "nv-horizontal nv-fills",
    }
}

/// The inline style of a node, with every property of section 5 written out.
pub(crate) fn inline_style(
    kind: WidgetKind,
    properties: &HashMap<PropertyId, Value>,
    place: Place,
) -> String {
    let mut css = String::new();
    // A Window has no item properties: it fills the element it is mounted in.
    if kind == WidgetKind::Window {
        return css;
    }
    let value = |property: PropertyId| {
        properties
            .get(&property)
            .cloned()
            .unwrap_or_else(|| property.default_value())
    };
    let length = |property, auto: &str| match value(property) {
        Value::Length(length) => length.as_px().map_or_else(|| auto.to_owned(), pixels),
        _ => auto.to_owned(),
    };
    let number = |property| match value(property) {
        Value::F64(number) => number.min(MAX_LENGTH),
        _ => 0.0,
    };
    let name = |property| match value(property) {
        Value::Enum(value) => value.name(),
        _ => "",
    };

    for (css_name, property, auto) in [
        ("width", PropertyId::Width, "auto"),
        ("height", PropertyId::Height, "auto"),
        ("min-width", PropertyId::MinWidth, "auto"),
        ("min-height", PropertyId::MinHeight, "auto"),
        ("max-width", PropertyId::MaxWidth, "none"),
        ("max-height", PropertyId::MaxHeight, "none"),
    ] {
        let is_width = css_name.ends_with("width");
        if place == Place::List && is_width {
            continue;
        }
        let length = length(property, auto);
        // The style sheet says what the automatic minimum is.
        if length == auto && matches!(css_name, "min-width" | "min-height") {
            continue;
        }
        let _ = write!(css, "{css_name}:{length};");
    }

    // A Separator has no length unless it is stretched.
    let auto_align = match kind {
        WidgetKind::Separator => "stretch",
        _ => "auto",
    };
    let fills = |property| match length(property, "auto").as_str() {
        "auto" => 1.0,
        _ => 0.0,
    };
    let (grow, shrink, align_self) = match place {
        Place::Window => {
            let factor = fills(PropertyId::Height);
            (factor, factor, auto_align)
        }
        Place::List => (1.0, 1.0, auto_align),
        Place::ScrollView(ScrollAxis::Vertical) => (fills(PropertyId::Height), 0.0, auto_align),
        Place::ScrollView(ScrollAxis::Horizontal) => (fills(PropertyId::Width), 0.0, auto_align),
        Place::Cell { align } => {
            let height = length(PropertyId::Height, "auto");
            let stretches = in_height(kind, properties, align) == Align::Stretch;
            let factor = f64::from(u8::from(stretches && height == "auto"));
            let across = match number(PropertyId::Grow) > 0.0 {
                true => "stretch",
                false => "flex-start",
            };
            (factor, factor, across)
        }
        Place::Column { .. } | Place::Row { .. } => (
            number(PropertyId::Grow),
            number(PropertyId::Shrink),
            match name(PropertyId::AlignSelf) {
                "auto" => auto_align,
                other => css_keyword(other),
            },
        ),
    };
    let _ = write!(
        css,
        "flex-grow:{grow};flex-shrink:{shrink};flex-basis:auto;align-self:{align_self};"
    );

    match kind {
        WidgetKind::Column | WidgetKind::Row => {
            let padding = match value(PropertyId::Padding) {
                Value::Insets(insets) => {
                    [insets.top(), insets.right(), insets.bottom(), insets.left()]
                }
                _ => [0.0; 4],
            };
            let [top, right, bottom, left] = padding.map(pixels);
            let _ = write!(
                css,
                "gap:{};padding:{top} {right} {bottom} {left};align-items:{};justify-content:{};",
                pixels(number(PropertyId::Gap)),
                css_keyword(name(PropertyId::Align)),
                css_keyword(name(PropertyId::Justify)),
            );
        }
        WidgetKind::Grid => {
            let padding = match value(PropertyId::Padding) {
                Value::Insets(insets) => {
                    [insets.top(), insets.right(), insets.bottom(), insets.left()]
                }
                _ => [0.0; 4],
            };
            let [top, right, bottom, left] = padding.map(pixels);
            let _ = write!(
                css,
                "gap:{};padding:{top} {right} {bottom} {left};",
                pixels(number(PropertyId::Gap)),
            );
        }
        // The `textarea` in it takes that over.
        WidgetKind::Label | WidgetKind::TextArea => {
            let wrap = value(PropertyId::Wrap) == Value::Bool(true);
            let white_space = if wrap { "pre-wrap" } else { "pre" };
            let _ = write!(css, "white-space:{white_space};");
        }
        WidgetKind::Window
        | WidgetKind::Dialog
        | WidgetKind::Message
        | WidgetKind::ScrollView
        | WidgetKind::Table
        | WidgetKind::Tabs
        | WidgetKind::Tab
        | WidgetKind::List
        | WidgetKind::TableColumn
        | WidgetKind::Button
        | WidgetKind::TextInput
        | WidgetKind::Checkbox
        | WidgetKind::Toggle
        | WidgetKind::Slider
        | WidgetKind::ProgressBar
        | WidgetKind::Image
        | WidgetKind::Select
        | WidgetKind::RadioGroup
        | WidgetKind::Separator
        | WidgetKind::NativeHost => {}
        WidgetKind::Menu
        | WidgetKind::MenuItem
        | WidgetKind::OpenDialog
        | WidgetKind::SaveDialog => css.push_str("display:none;"),
    }
    css
}

/// Where a child of a Grid lies in the height of its cell: its `align_self`, or the
/// `align` of the Grid if that is `auto`.
pub(crate) fn in_height(
    kind: WidgetKind,
    properties: &HashMap<PropertyId, Value>,
    align: Align,
) -> Align {
    match properties.get(&PropertyId::AlignSelf) {
        Some(Value::Enum(EnumValue::AlignSelf(own))) => match own {
            AlignSelf::Start => Align::Start,
            AlignSelf::Center => Align::Center,
            AlignSelf::End => Align::End,
            AlignSelf::Stretch => Align::Stretch,
            AlignSelf::Auto if kind == WidgetKind::Separator => Align::Stretch,
            AlignSelf::Auto => align,
        },
        _ if kind == WidgetKind::Separator => Align::Stretch,
        _ => align,
    }
}

/// The `grid-template-columns` of a Grid.
pub(crate) fn columns_style(columns: &[Option<f64>]) -> String {
    let mut css = String::from("grid-template-columns:");
    for column in columns {
        match column {
            None => css.push_str(" auto"),
            // As the core's layout computes with it.
            Some(factor) => {
                let _ = write!(css, " {}fr", *factor as f32);
            }
        }
    }
    css.push(';');
    css
}

/// The inline style of one cell of a Grid. `in_height` is where the child lies in it.
pub(crate) fn cell_style(cell: Option<Cell>, in_height: Align) -> String {
    let Some(cell) = cell else {
        return "display:none;".to_owned();
    };
    // A child that stretches fills the cell from the top.
    let justify = match in_height {
        Align::Center => "center",
        Align::End => "flex-end",
        Align::Start | Align::Stretch => "flex-start",
    };
    let mut css = format!(
        "grid-row:{};grid-column:{} / span {};justify-content:{justify};",
        cell.row + 1,
        cell.column + 1,
        cell.span,
    );
    // It is as wide as its columns, and counts for none of them.
    if cell.span > 1 {
        css.push_str("width:0;min-width:100%;");
    }
    css
}

fn pixels(length: f64) -> String {
    format!("{}px", length.min(MAX_LENGTH))
}

/// The CSS keyword for a value of `align`, `align_self` or `justify`.
fn css_keyword(name: &str) -> &str {
    match name {
        "start" => "flex-start",
        "end" => "flex-end",
        "space_between" => "space-between",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use nativane_core::Length;

    use super::*;

    #[test]
    fn a_length_the_browser_could_not_hold_counts_as_the_largest() {
        let length = Length::px(1e300).map(Value::Length);
        let properties = length
            .map(|length| HashMap::from([(PropertyId::Width, length)]))
            .unwrap_or_default();
        let css = inline_style(
            WidgetKind::Label,
            &properties,
            Place::Column { stretches: false },
        );
        assert!(css.starts_with("width:33554432px;height:auto;"), "{css}");
    }

    #[test]
    fn a_separator_is_stretched_unless_it_says_otherwise() {
        for place in [
            Place::Column { stretches: false },
            Place::Row { stretches: false },
            Place::Window,
            Place::ScrollView(ScrollAxis::Vertical),
        ] {
            let css = inline_style(WidgetKind::Separator, &HashMap::new(), place);
            assert!(css.contains("align-self:stretch;"), "{css}");
        }
    }

    #[test]
    fn the_child_of_a_window_grows_only_without_a_height() {
        let auto = inline_style(WidgetKind::Column, &HashMap::new(), Place::Window);
        assert!(auto.contains("flex-grow:1;flex-shrink:1;"), "{auto}");

        let height = Length::px(10.0).map(Value::Length);
        let properties = height
            .map(|height| HashMap::from([(PropertyId::Height, height)]))
            .unwrap_or_default();
        let fixed = inline_style(WidgetKind::Column, &properties, Place::Window);
        assert!(fixed.contains("flex-grow:0;flex-shrink:0;"), "{fixed}");
    }
}
