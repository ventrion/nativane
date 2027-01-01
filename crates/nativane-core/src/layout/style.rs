//! The style that Taffy gets for the properties of a node: the table "As CSS"
//! in section 5 of the architecture document.

use taffy::prelude as tf;
use taffy::{MaybeResolve, ResolveOrZero};

use crate::grid::Cell;
use crate::{
    Align, AlignSelf, EnumValue, Insets, Justify, Length, PropertyId, ScrollAxis, Value, WidgetKind,
};

/// The largest length in logical pixels, a larger one counts as this. No sum of
/// lengths then leaves the range of `f32`. Browsers have such a limit too, of
/// the same magnitude.
pub const MAX_LENGTH: f64 = 33_554_432.0;

/// The same for `grow` and `shrink`, which are multiplied with lengths.
const MAX_FACTOR: f64 = 1e20;

/// Taffy computes in `f32`.
pub(super) fn pixels(length: f64) -> f32 {
    length.min(MAX_LENGTH) as f32
}

/// The number of a `length`, `None` for `auto`.
pub(super) fn px(value: &Value) -> Option<f32> {
    match value {
        Value::Length(length) => Length::as_px(*length).map(pixels),
        _ => None,
    }
}

fn factor(value: &Value) -> f32 {
    match value {
        Value::F64(number) => number.min(MAX_FACTOR) as f32,
        _ => 0.0,
    }
}

/// The style of a node before its properties: every default of Nativane, and of
/// CSS where Nativane has no property, written out. That of a Window is the style
/// of a content area.
pub(super) fn base(kind: WidgetKind) -> tf::Style {
    let direction = match kind {
        WidgetKind::Row => tf::FlexDirection::Row,
        WidgetKind::Window
        | WidgetKind::Dialog
        | WidgetKind::Message
        | WidgetKind::OpenDialog
        | WidgetKind::SaveDialog
        | WidgetKind::Column
        | WidgetKind::Grid
        | WidgetKind::ScrollView
        | WidgetKind::Tabs
        | WidgetKind::Tab
        | WidgetKind::Label
        | WidgetKind::Button
        | WidgetKind::TextInput
        | WidgetKind::TextArea
        | WidgetKind::Checkbox
        | WidgetKind::Toggle
        | WidgetKind::Slider
        | WidgetKind::ProgressBar
        | WidgetKind::Image
        | WidgetKind::Select
        | WidgetKind::RadioGroup
        | WidgetKind::Table
        | WidgetKind::TableColumn
        | WidgetKind::List
        | WidgetKind::Separator
        | WidgetKind::Menu
        | WidgetKind::MenuItem
        | WidgetKind::NativeHost => tf::FlexDirection::Column,
    };
    let auto = tf::Size {
        width: tf::LengthPercentageAuto::auto(),
        height: tf::LengthPercentageAuto::auto(),
    };
    tf::Style {
        display: tf::Display::Flex,
        box_sizing: tf::BoxSizing::BorderBox,
        overflow: taffy::Point {
            x: taffy::Overflow::Visible,
            y: taffy::Overflow::Visible,
        },
        size: tf::Size::auto(),
        min_size: auto,
        max_size: auto,
        margin: tf::Rect::zero(),
        padding: tf::Rect::zero(),
        border: tf::Rect::zero(),
        gap: tf::Size::zero(),
        flex_direction: direction,
        flex_wrap: tf::FlexWrap::NoWrap,
        flex_basis: tf::Dimension::auto(),
        flex_grow: 0.0,
        flex_shrink: 1.0,
        align_items: match kind {
            WidgetKind::Window | WidgetKind::Dialog | WidgetKind::ScrollView | WidgetKind::Tab => {
                tf::AlignItems::STRETCH
            }
            _ => tf::AlignItems::FLEX_START,
        },
        align_self: auto_align(kind),
        justify_content: tf::JustifyContent::FLEX_START,
        // Only a Grid has rows to place: what it has in height, they do not take.
        align_content: tf::AlignContent::FLEX_START,
        // A row is as high as its highest child, also in a Grid that is lower.
        grid_auto_rows: match kind {
            WidgetKind::Grid => vec![tf::max_content()],
            _ => Vec::new(),
        },
        ..tf::Style::default()
    }
}

/// What `align_self` `auto` means for a kind: as the container's `align` says,
/// except for a Separator, which has no length unless it is stretched.
fn auto_align(kind: WidgetKind) -> Option<tf::AlignSelf> {
    (kind == WidgetKind::Separator).then_some(tf::AlignSelf::STRETCH)
}

/// The sums of the horizontal and of the vertical padding.
pub(super) fn padding(style: &tf::Style) -> [f32; 2] {
    let padding = style.padding.resolve_or_zero(None, |_, _| 0.0);
    [padding.left + padding.right, padding.top + padding.bottom]
}

pub(super) fn set_padding(style: &mut tf::Style, insets: Insets) {
    let side = |px: f64| tf::LengthPercentage::length(pixels(px.max(0.0)));
    style.padding = tf::Rect {
        left: side(insets.left()),
        right: side(insets.right()),
        top: side(insets.top()),
        bottom: side(insets.bottom()),
    };
}

/// The pixels of a `min_*` or `max_*`, `None` for `auto`.
pub(super) fn limit(limit: tf::LengthPercentageAuto) -> Option<f32> {
    limit.maybe_resolve(None, |_, _| 0.0)
}

/// No border box is smaller than its padding. Taffy 0.17 keeps that for the
/// flex base size, but not for an item that shrinks to a `min_*` or `max_*`
/// below it.
pub(super) fn floor_at_padding(style: &mut tf::Style) {
    let [width, height] = padding(style);
    for size in [&mut style.min_size, &mut style.max_size] {
        let floor = |bound: &mut tf::LengthPercentageAuto, least: f32| {
            if let Some(px) = limit(*bound) {
                *bound = tf::LengthPercentageAuto::length(px.max(least));
            }
        };
        floor(&mut size.width, width);
        floor(&mut size.height, height);
    }
    let floor = |size: &mut tf::Dimension, least: f32| {
        if !size.is_auto() {
            *size = tf::Dimension::length(size.value().max(least));
        }
    };
    floor(&mut style.size.width, width);
    floor(&mut style.size.height, height);
}

/// Writes one property into the style of a node of `kind`.
pub(super) fn set(style: &mut tf::Style, kind: WidgetKind, property: PropertyId, value: &Value) {
    let size = || px(value).map_or(tf::Dimension::auto(), tf::Dimension::length);
    let bound = || {
        px(value).map_or(
            tf::LengthPercentageAuto::auto(),
            tf::LengthPercentageAuto::length,
        )
    };
    match property {
        PropertyId::Visible => {
            style.display = if *value == Value::Bool(false) {
                tf::Display::None
            } else {
                tf::Display::Flex
            };
        }
        PropertyId::Width => style.size.width = size(),
        PropertyId::Height => style.size.height = size(),
        PropertyId::MinWidth => style.min_size.width = bound(),
        PropertyId::MinHeight => style.min_size.height = bound(),
        PropertyId::MaxWidth => style.max_size.width = bound(),
        PropertyId::MaxHeight => style.max_size.height = bound(),
        PropertyId::Grow => style.flex_grow = factor(value),
        PropertyId::Shrink => style.flex_shrink = factor(value),
        PropertyId::AlignSelf => {
            style.align_self = match value {
                Value::Enum(EnumValue::AlignSelf(align)) => match align {
                    AlignSelf::Auto => auto_align(kind),
                    AlignSelf::Start => Some(tf::AlignSelf::FLEX_START),
                    AlignSelf::Center => Some(tf::AlignSelf::CENTER),
                    AlignSelf::End => Some(tf::AlignSelf::FLEX_END),
                    AlignSelf::Stretch => Some(tf::AlignSelf::STRETCH),
                },
                _ => None,
            };
        }
        PropertyId::Align => {
            if let Value::Enum(EnumValue::Align(align)) = value {
                style.align_items = match align {
                    Align::Start => tf::AlignItems::FLEX_START,
                    Align::Center => tf::AlignItems::CENTER,
                    Align::End => tf::AlignItems::FLEX_END,
                    Align::Stretch => tf::AlignItems::STRETCH,
                };
            }
        }
        PropertyId::Justify => {
            if let Value::Enum(EnumValue::Justify(justify)) = value {
                style.justify_content = match justify {
                    Justify::Start => tf::JustifyContent::FLEX_START,
                    Justify::Center => tf::JustifyContent::CENTER,
                    Justify::End => tf::JustifyContent::FLEX_END,
                    Justify::SpaceBetween => tf::JustifyContent::SPACE_BETWEEN,
                };
            }
        }
        // The content lies on the main axis, on which it may be larger.
        PropertyId::Axis => {
            if let Value::Enum(EnumValue::ScrollAxis(axis)) = value {
                style.flex_direction = match axis {
                    ScrollAxis::Vertical => tf::FlexDirection::Column,
                    ScrollAxis::Horizontal => tf::FlexDirection::Row,
                };
            }
        }
        PropertyId::Gap => {
            if let Value::F64(gap) = value {
                let gap = tf::LengthPercentage::length(pixels(*gap));
                style.gap = tf::Size {
                    width: gap,
                    height: gap,
                };
            }
        }
        PropertyId::Padding => {
            if let Value::Insets(insets) = value {
                set_padding(style, *insets);
            }
        }
        // Without influence on the style. Those that change the natural size
        // of a leaf say so in the API spec.
        PropertyId::Id
        | PropertyId::AccessibleLabel
        | PropertyId::AccessibleDescription
        | PropertyId::Enabled
        | PropertyId::Title
        | PropertyId::Text
        | PropertyId::Wrap
        | PropertyId::Style
        | PropertyId::Names
        | PropertyId::Value
        | PropertyId::Key
        | PropertyId::Number
        | PropertyId::Minimum
        | PropertyId::Maximum
        | PropertyId::Step
        | PropertyId::Data
        | PropertyId::Fit
        | PropertyId::Indeterminate
        | PropertyId::HostedValue
        | PropertyId::KindName
        | PropertyId::Placeholder
        | PropertyId::Primary
        | PropertyId::Confirm
        | PropertyId::Extensions
        | PropertyId::Folder
        | PropertyId::FileName
        | PropertyId::Reject
        | PropertyId::Cancel
        | PropertyId::Options
        | PropertyId::Checked
        | PropertyId::Selection
        | PropertyId::RowHeight
        | PropertyId::Multiple
        | PropertyId::TextAlign
        | PropertyId::Sort
        | PropertyId::Shortcut
        | PropertyId::Role
        // They say where the children of a Grid lie, see `Engine::place_cells`.
        | PropertyId::Columns
        | PropertyId::ColumnSpan => {}
    }
}

/// The box of one cell of a Grid, which its child lies in as in a Column.
pub(super) fn cell(at: Option<Cell>, justify: tf::JustifyContent) -> tf::Style {
    let mut style = tf::Style {
        display: tf::Display::None,
        // The cell fills its area, whatever the `align` of the Grid.
        align_self: Some(tf::AlignSelf::STRETCH),
        justify_self: Some(tf::AlignSelf::STRETCH),
        justify_content: justify,
        ..base(WidgetKind::Column)
    };
    let Some(at) = at else {
        return style;
    };
    style.display = tf::Display::Flex;
    // Both counts have the limits of `nativane_core::grid`, which `i16` holds.
    let line = |index: usize| tf::line(index as i16 + 1);
    style.grid_row = taffy::Line {
        start: line(at.row),
        end: tf::span(1),
    };
    style.grid_column = taffy::Line {
        start: line(at.column),
        end: tf::span(at.span as u16),
    };
    if at.span > 1 {
        // It is as wide as its columns, and counts for none of them.
        style.size.width = tf::Dimension::length(0.0);
        style.min_size.width = tf::LengthPercentageAuto::percent(1.0);
    }
    style
}

/// The columns of a Grid, as [`crate::grid::place`] has found them.
pub(super) fn columns(columns: &[Option<f64>]) -> Vec<tf::GridTemplateComponent<String>> {
    let track = |column: &Option<f64>| match column {
        None => tf::auto(),
        Some(factor) => tf::fr(*factor as f32),
    };
    columns.iter().map(track).collect()
}
