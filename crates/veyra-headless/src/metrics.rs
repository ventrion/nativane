//! The sizes of the headless controls: the table in the crate documentation.

use veyra_core::{AvailableSpace, MeasureRequest, PropertyId, Size, Value, WidgetKind};

use crate::Properties;

const CHARACTER: f64 = 8.0;
const LINE: f64 = 16.0;
const BUTTON_PADDING: [f64; 2] = [8.0, 4.0];
const TEXT_INPUT: Size = Size {
    width: 160.0,
    height: 24.0,
};
const CHECK_BOX: f64 = 16.0;
const CHECK_SPACING: f64 = 8.0;
const NATIVE_HOST: Size = Size {
    width: 32.0,
    height: 32.0,
};

/// The answer to `measure`.
pub(crate) fn measure(kind: WidgetKind, properties: &Properties, request: MeasureRequest) -> Size {
    let limit = match request.width {
        AvailableSpace::Exact(width) | AvailableSpace::AtMost(width) => Some(width),
        AvailableSpace::MinContent => Some(0.0),
        AvailableSpace::MaxContent => None,
    };
    let mut size = natural(kind, properties, limit);
    if let AvailableSpace::Exact(width) = request.width {
        size.width = width;
    }
    if let AvailableSpace::Exact(height) = request.height {
        size.height = height;
    }
    size
}

/// The size of a leaf's content and decoration, with a text that may wrap
/// wrapped to `limit`. Zero for a container.
pub(crate) fn natural(kind: WidgetKind, properties: &Properties, limit: Option<f64>) -> Size {
    let text = match properties.get(&PropertyId::Text) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    };
    match kind {
        WidgetKind::Label => {
            let wraps = properties.get(&PropertyId::Wrap) != Some(&Value::Bool(false));
            // How many characters fit; a huge limit saturates.
            let limit = limit
                .filter(|_| wraps)
                .map(|width| (width / CHARACTER) as usize);
            let (characters, lines) = lines(text, limit);
            Size {
                width: characters as f64 * CHARACTER,
                height: lines as f64 * LINE,
            }
        }
        WidgetKind::Button => Size {
            width: line_width(text) + 2.0 * BUTTON_PADDING[0],
            height: LINE + 2.0 * BUTTON_PADDING[1],
        },
        WidgetKind::TextInput => TEXT_INPUT,
        WidgetKind::Checkbox => Size {
            width: if text.is_empty() {
                CHECK_BOX
            } else {
                CHECK_BOX + CHECK_SPACING + line_width(text)
            },
            height: LINE,
        },
        WidgetKind::NativeHost => NATIVE_HOST,
        WidgetKind::Window | WidgetKind::Column | WidgetKind::Row => Size::default(),
    }
}

fn line_width(text: &str) -> f64 {
    text.chars().count() as f64 * CHARACTER
}

/// The length of the longest line, in characters, and the number of lines.
/// Lines end at `\n` and, to stay within `limit`, at a space, which then
/// counts for neither line. A longer word gets a line of its own.
fn lines(text: &str, limit: Option<usize>) -> (usize, usize) {
    let (mut longest, mut count) = (0, 0);
    for paragraph in text.split('\n') {
        let mut words = paragraph.split(' ').map(|word| word.chars().count());
        // `split` yields at least one item.
        let mut line = words.next().unwrap_or(0);
        for word in words {
            if limit.is_some_and(|limit| line + 1 + word > limit) {
                longest = longest.max(line);
                count += 1;
                line = word;
            } else {
                line += 1 + word;
            }
        }
        longest = longest.max(line);
        count += 1;
    }
    (longest, count)
}
