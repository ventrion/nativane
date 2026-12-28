//! The CSS of section 5 of the architecture document.

use std::collections::HashMap;
use std::fmt::Write;

use nativane_core::{PropertyId, Value, WidgetKind};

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
.nv-label { overflow-wrap: normal; }
button, input { font: inherit; letter-spacing: inherit; }
button { white-space: pre; }
.nv-button, .nv-text-input { display: flex; flex-direction: column; }
.nv-button > button, .nv-text-input > input { flex: 1 1 auto; min-width: 0; min-height: 0; }
.nv-checkbox { display: flex; flex-direction: row; align-items: center; gap: 6px; white-space: pre; }
.nv-checkbox > input { flex: none; }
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
::slotted(*) { min-height: 0; flex: 1 1 auto !important; align-self: stretch !important; }
";

/// The inline style of a node, with every property of section 5 written out.
/// `fills_root` is whether it is the child of a Window.
pub(crate) fn inline_style(
    kind: WidgetKind,
    properties: &HashMap<PropertyId, Value>,
    fills_root: bool,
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
        let _ = write!(css, "{css_name}:{};", length(property, auto));
    }

    // A Separator has no length unless it is stretched.
    let auto_align = match kind {
        WidgetKind::Separator => "stretch",
        _ => "auto",
    };
    let (grow, shrink, align_self) = if fills_root {
        let auto_height = length(PropertyId::Height, "auto") == "auto";
        let factor = if auto_height { 1.0 } else { 0.0 };
        (factor, factor, auto_align)
    } else {
        let align_self = match name(PropertyId::AlignSelf) {
            "auto" => auto_align,
            other => css_keyword(other),
        };
        (
            number(PropertyId::Grow),
            number(PropertyId::Shrink),
            align_self,
        )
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
        WidgetKind::Label => {
            let wrap = value(PropertyId::Wrap) == Value::Bool(true);
            let white_space = if wrap { "pre-wrap" } else { "pre" };
            let _ = write!(css, "white-space:{white_space};");
        }
        WidgetKind::Window
        | WidgetKind::Button
        | WidgetKind::TextInput
        | WidgetKind::Checkbox
        | WidgetKind::Toggle
        | WidgetKind::Separator
        | WidgetKind::NativeHost => {}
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
        let css = inline_style(WidgetKind::Label, &properties, false);
        assert!(css.starts_with("width:33554432px;height:auto;"), "{css}");
    }

    #[test]
    fn a_separator_is_stretched_unless_it_says_otherwise() {
        for fills_root in [false, true] {
            let css = inline_style(WidgetKind::Separator, &HashMap::new(), fills_root);
            assert!(css.contains("align-self:stretch;"), "{css}");
        }
    }

    #[test]
    fn the_child_of_a_window_grows_only_without_a_height() {
        let auto = inline_style(WidgetKind::Column, &HashMap::new(), true);
        assert!(auto.contains("flex-grow:1;flex-shrink:1;"), "{auto}");

        let height = Length::px(10.0).map(Value::Length);
        let properties = height
            .map(|height| HashMap::from([(PropertyId::Height, height)]))
            .unwrap_or_default();
        let fixed = inline_style(WidgetKind::Column, &properties, true);
        assert!(fixed.contains("flex-grow:0;flex-shrink:0;"), "{fixed}");
    }
}
