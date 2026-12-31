//! The sizes of the headless controls: the table in the crate documentation.

use nativane_core::{
    Answer, EnumValue, ImageFile, MeasureRequest, PropertyId, Size, TextStyle, Value, WidgetKind,
};

use crate::{Properties, StandIn};

const CHARACTER: f64 = 8.0;
const LINE: f64 = 16.0;
/// Of a Label that is a heading, and of one that is a title.
const HEADING_CHARACTER: f64 = 9.0;
const TITLE_CHARACTER: f64 = 12.0;
const TITLE_LINE: f64 = 24.0;
const BUTTON_PADDING: [f64; 2] = [8.0, 4.0];
/// A Slider, whatever its numbers.
const SLIDER: Size = Size {
    width: 160.0,
    height: 16.0,
};
/// A ProgressBar, whatever its numbers.
const PROGRESS_BAR: Size = Size {
    width: 160.0,
    height: 8.0,
};
const TEXT_INPUT: Size = Size {
    width: 160.0,
    height: 24.0,
};
/// The room that a scroll bar takes beside the content.
pub(crate) const SCROLL_BAR: f64 = 12.0;
pub(crate) const TABLE_HEADER: f64 = 24.0;
/// The height of the row of tabs, and the frame around the pages.
pub(crate) const TAB_ROW: f64 = 30.0;
pub(crate) const TABS_FRAME: f64 = 2.0;
pub(crate) const TABLE_ROW: f64 = 20.0;
/// How many rows the natural height of a Table shows.
pub(crate) const TABLE_ROWS: f64 = 10.0;
/// How many lines a TextArea shows by nature.
const TEXT_AREA_LINES: f64 = 4.0;
const CHECK_BOX: f64 = 16.0;
const CHECK_SPACING: f64 = 8.0;
/// Between the options of a RadioGroup.
const RADIO_SPACING: f64 = 4.0;
const SWITCH_WIDTH: f64 = 32.0;
const SWITCH_SPACING: f64 = 8.0;
/// Next to the longest option of a Select.
const SELECT_ARROW: f64 = 16.0;
const SEPARATOR: Size = Size {
    width: 1.0,
    height: 1.0,
};

/// How many characters a line of a Message has.
const MESSAGE_LINE: usize = 40;

/// How much smaller than a line a width may be and still hold it. The core
/// adds and subtracts lengths as `f32`.
const ROUNDING: f64 = 0.01;

/// The answer to `measure` for the stand-in in a NativeHost.
pub(crate) fn measure_content(content: &StandIn, request: MeasureRequest) -> Size {
    let width = match request {
        MeasureRequest::MinContent => content.min_width.min(content.natural.width),
        MeasureRequest::MaxContent | MeasureRequest::Width(_) => content.natural.width,
    };
    Size {
        width,
        height: content.natural.height,
    }
}

/// The answer to `measure` for any other leaf.
pub(crate) fn measure(kind: WidgetKind, properties: &Properties, request: MeasureRequest) -> Size {
    let limit = match request {
        MeasureRequest::MinContent => Some(0.0),
        MeasureRequest::MaxContent => None,
        MeasureRequest::Width(width) => Some(width),
    };
    natural(kind, properties, limit)
}

/// The size of a leaf's content and decoration, with a text that may wrap
/// wrapped to `limit`. Zero for a container and an empty NativeHost.
pub(crate) fn natural(kind: WidgetKind, properties: &Properties, limit: Option<f64>) -> Size {
    let text = match properties.get(&PropertyId::Text) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    };
    match kind {
        WidgetKind::Label => {
            let wraps = properties.get(&PropertyId::Wrap) != Some(&Value::Bool(false));
            let (character, line) = match properties.get(&PropertyId::Style) {
                Some(Value::Enum(EnumValue::TextStyle(TextStyle::Heading))) => {
                    (HEADING_CHARACTER, LINE)
                }
                Some(Value::Enum(EnumValue::TextStyle(TextStyle::Title))) => {
                    (TITLE_CHARACTER, TITLE_LINE)
                }
                _ => (CHARACTER, LINE),
            };
            // How many characters fit; a huge limit saturates.
            let limit = limit
                .filter(|_| wraps)
                .map(|width| ((width + ROUNDING) / character) as usize);
            let (characters, lines) = lines(text, limit);
            Size {
                width: characters as f64 * character,
                height: lines as f64 * line,
            }
        }
        WidgetKind::Button => Size {
            width: line_width(text) + 2.0 * BUTTON_PADDING[0],
            height: LINE + 2.0 * BUTTON_PADDING[1],
        },
        WidgetKind::TextInput => TEXT_INPUT,
        WidgetKind::TextArea => Size {
            height: TEXT_AREA_LINES * LINE + TEXT_INPUT.height - LINE,
            ..TEXT_INPUT
        },
        WidgetKind::Checkbox => Size {
            width: if text.is_empty() {
                CHECK_BOX
            } else {
                CHECK_BOX + CHECK_SPACING + line_width(text)
            },
            height: LINE,
        },
        // Its options one below the other, each like a Checkbox.
        WidgetKind::RadioGroup => {
            let options = options(properties);
            let widest = options.iter().map(|text| line_width(text));
            let widest = widest.fold(0.0, f64::max);
            let count = options.len() as f64;
            Size {
                width: if options.is_empty() {
                    0.0
                } else {
                    CHECK_BOX + CHECK_SPACING + widest
                },
                height: (count * (LINE + RADIO_SPACING) - RADIO_SPACING).max(0.0),
            }
        }
        WidgetKind::Toggle => Size {
            width: if text.is_empty() {
                SWITCH_WIDTH
            } else {
                line_width(text) + SWITCH_SPACING + SWITCH_WIDTH
            },
            height: LINE,
        },
        // Follows from its columns, which are other controls.
        // What is in a menu has no place in the window.
        WidgetKind::Table | WidgetKind::Menu | WidgetKind::MenuItem => Size::default(),
        // Asked for only as the content of its header, or of its tab.
        WidgetKind::TableColumn | WidgetKind::List | WidgetKind::Tab => Size {
            width: line_width(text) + 2.0 * BUTTON_PADDING[0],
            height: TABLE_HEADER,
        },
        WidgetKind::Select => {
            let options = options(properties).iter().map(|text| line_width(text));
            Size {
                width: options.fold(0.0, f64::max) + 2.0 * BUTTON_PADDING[0] + SELECT_ARROW,
                height: LINE + 2.0 * BUTTON_PADDING[1],
            }
        }
        // Title and text above a row of buttons.
        WidgetKind::Message => {
            let shown = |property| match properties.get(&property) {
                Some(Value::String(text)) => text.as_str(),
                _ => "",
            };
            let block = |text: &str| match text.is_empty() {
                true => 0.0,
                false => lines(text, Some(MESSAGE_LINE)).1 as f64 * LINE,
            };
            let [horizontal, vertical] = BUTTON_PADDING;
            let buttons = Answer::ALL.map(|answer| match shown(answer.property()) {
                "" => 0.0,
                text => line_width(text) + 2.0 * horizontal,
            });
            let line = lines(text, Some(MESSAGE_LINE)).0 as f64 * CHARACTER;
            let title = lines(shown(PropertyId::Title), Some(MESSAGE_LINE)).0 as f64 * CHARACTER;
            Size {
                width: line.max(title).max(buttons.iter().sum()),
                height: block(shown(PropertyId::Title)) + block(text) + LINE + 4.0 * vertical,
            }
        }
        // The core asks for nothing of them.
        WidgetKind::OpenDialog | WidgetKind::SaveDialog => Size::default(),
        WidgetKind::Separator => SEPARATOR,
        WidgetKind::Slider => SLIDER,
        WidgetKind::ProgressBar => PROGRESS_BAR,
        WidgetKind::Image => {
            // There is no decoder, so it is as if all that follows a header were good.
            let picture = match properties.get(&PropertyId::Data) {
                Some(Value::Bytes(file)) => ImageFile::read(file).ok(),
                _ => None,
            };
            let request = limit.map_or(MeasureRequest::MaxContent, MeasureRequest::Width);
            ImageFile::measure(picture, request)
        }
        WidgetKind::Window
        | WidgetKind::Dialog
        | WidgetKind::Column
        | WidgetKind::Row
        | WidgetKind::Grid
        | WidgetKind::ScrollView
        | WidgetKind::Tabs
        | WidgetKind::NativeHost => Size::default(),
    }
}

/// The options of a Select or a RadioGroup.
pub(crate) fn options(properties: &Properties) -> &[String] {
    match properties.get(&PropertyId::Options) {
        Some(Value::Strings(options)) => options,
        _ => &[],
    }
}

fn line_width(text: &str) -> f64 {
    text.chars().count() as f64 * CHARACTER
}

/// The length of the longest line, in characters, and the number of lines.
/// Lines end at `\n` and, to stay within `limit`, after spaces, which then
/// count for neither line. A longer word gets a line of its own.
fn lines(text: &str, limit: Option<usize>) -> (usize, usize) {
    let (mut longest, mut count) = (0, 0);
    for paragraph in text.split('\n') {
        // The line so far, and its length without the spaces at its end.
        let (mut line, mut end) = (0, 0);
        count += 1;
        for part in paragraph.split_inclusive(' ') {
            let word = part.trim_end_matches(' ').chars().count();
            if word > 0 {
                if line > 0 && limit.is_some_and(|limit| line + word > limit) {
                    longest = longest.max(end);
                    count += 1;
                    line = 0;
                }
                end = line + word;
            }
            line += part.chars().count();
        }
        // Spaces at the end of a paragraph count as far as they fit.
        longest = longest.max(limit.map_or(line, |limit| line.min(limit)).max(end));
    }
    (longest, count)
}
