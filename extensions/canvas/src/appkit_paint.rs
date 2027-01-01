//! What the canvas of macOS shows: the shapes with Core Graphics, through the paths of AppKit,
//! and the texts as AppKit lays them out for a Label.

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSAttributedStringNSStringDrawing as _, NSBezierPath, NSColor, NSColorSpace, NSFont,
    NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext, NSLineJoinStyle,
    NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSStrokeWidthAttributeName, NSView,
    NSWritingDirection,
};
use objc2_core_graphics::CGContext;
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString,
};

use crate::library::{CanvasShape, ShapeColor};

pub fn rect([x, y, width, height]: [f64; 4]) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

/// A colour with its parts from 0 to 1, the last one how much it covers.
type Rgba = [f64; 4];

/// What this colour is in the look of the view that is drawn.
fn resolved(color: &NSColor) -> Rgba {
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace());
    color.map_or([0.0; 4], |color| {
        [
            color.redComponent(),
            color.greenComponent(),
            color.blueComponent(),
            color.alphaComponent(),
        ]
    })
}

/// The colours of the present look.
struct Palette {
    is_dark: bool,
    /// Accent, text, muted, background and separator.
    roles: [Rgba; 5],
}

impl Palette {
    fn of(view: &NSView) -> Palette {
        // SAFETY: constants of the system.
        let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let looks = NSArray::from_slice(&[light, dark]);
        let look = view.effectiveAppearance();
        let look = look.bestMatchFromAppearancesWithNames(&looks);
        Palette {
            is_dark: look.is_some_and(|look| *look == *dark),
            roles: [
                NSColor::controlAccentColor(),
                NSColor::labelColor(),
                NSColor::secondaryLabelColor(),
                NSColor::windowBackgroundColor(),
                NSColor::separatorColor(),
            ]
            .map(|color| resolved(&color)),
        }
    }

    fn color(&self, [light, dark]: [ShapeColor; 2], opacity: f64) -> Retained<NSColor> {
        let [red, green, blue, alpha] = match if self.is_dark { dark } else { light } {
            // The drawing was refused if there is no such role.
            ShapeColor::Role(role) => {
                let role = self.roles.get(role.saturating_sub(1) as usize);
                role.copied().unwrap_or_default()
            }
            ShapeColor::Rgba(code) => code.to_be_bytes().map(|part| f64::from(part) / 255.0),
        };
        let alpha = alpha * opacity.clamp(0.0, 1.0);
        NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha)
    }
}

/// How much is left of what is disabled: as much as of the text of a Label.
fn faded() -> f64 {
    let [text, disabled] =
        [NSColor::labelColor(), NSColor::disabledControlTextColor()].map(|of| resolved(&of)[3]);
    if text > 0.0 {
        (disabled / text).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// A text with the font of a Label, or with another size of it.
fn styled(text: &str, size: f64, look: Option<(&NSColor, f64)>) -> Retained<NSAttributedString> {
    let size = if size > 0.0 {
        size
    } else {
        NSFont::systemFontSize()
    };
    let font = NSFont::systemFontOfSize(size);
    let paragraph = NSMutableParagraphStyle::new();
    // As every text of Nativane.
    paragraph.setBaseWritingDirection(NSWritingDirection::LeftToRight);
    // SAFETY: constants of the system.
    let mut names = unsafe { vec![NSFontAttributeName, NSParagraphStyleAttributeName] };
    let mut values: Vec<Retained<AnyObject>> = vec![font.into(), paragraph.into()];
    if let Some((color, line)) = look {
        // SAFETY: as above.
        names.push(unsafe { NSForegroundColorAttributeName });
        values.push(objc2::Message::retain(color).into());
        if line > 0.0 {
            // In hundredths of the size of the font. The line has the colour of the text.
            // SAFETY: as above.
            names.push(unsafe { NSStrokeWidthAttributeName });
            values.push(NSNumber::new_f64(line * 100.0 / size).into());
        }
    }
    let values: Vec<&AnyObject> = values.iter().map(|value| &**value).collect();
    let attributes = NSDictionary::from_slices(&names, &values);
    let text = NSString::from_str(&text.replace('\0', ""));
    // SAFETY: each attribute has the type that belongs to it.
    unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &text,
            Some(&attributes),
        )
    }
}

pub fn measure(text: &str, size: f64) -> [f64; 2] {
    let room = styled(text, size, None).size();
    // AppKit gives a last line without letters no height.
    let is_open = text.is_empty() || text.ends_with('\n');
    let height = match is_open {
        true => styled(&format!("{text}x"), size, None).size().height,
        false => room.height,
    };
    [room.width, height]
}

/// Draws the shapes into the picture that AppKit makes.
pub fn paint(view: &NSView, shapes: &[CanvasShape], is_enabled: bool) {
    let context = NSGraphicsContext::currentContext().map(|context| context.CGContext());
    let context = context.as_deref();
    if !is_enabled {
        CGContext::save_g_state(context);
        CGContext::set_alpha(context, faded());
        // As one picture, so that what is below another shape does not come through.
        // SAFETY: without a dictionary there is none with a wrong type.
        unsafe { CGContext::begin_transparency_layer(context, None) };
    }
    let palette = Palette::of(view);
    let size = view.frame().size;
    for shape in shapes {
        CGContext::save_g_state(context);
        draw(shape, &palette, [size.width, size.height]);
        CGContext::restore_g_state(context);
    }
    if !is_enabled {
        CGContext::end_transparency_layer(context);
        CGContext::restore_g_state(context);
    }
}

fn draw(shape: &CanvasShape, palette: &Palette, size: [f64; 2]) {
    let whole = rect([0.0, 0.0, size[0], size[1]]);
    match *shape {
        CanvasShape::Rect {
            color,
            opacity,
            width,
            frame,
        } => {
            NSBezierPath::clipRect(whole);
            rounded(&palette.color(color, opacity), width, frame, 0.0);
        }
        CanvasShape::RoundRect {
            color,
            opacity,
            width,
            frame,
            radius,
        } => {
            NSBezierPath::clipRect(whole);
            rounded(&palette.color(color, opacity), width, frame, radius);
        }
        CanvasShape::Circle {
            color,
            opacity,
            width,
            center: [x, y],
            radius,
        } => {
            NSBezierPath::clipRect(whole);
            let frame = [x - radius, y - radius, 2.0 * radius, 2.0 * radius];
            if radius >= 0.0 {
                let circle = NSBezierPath::bezierPathWithOvalInRect(rect(frame));
                show(&circle, &palette.color(color, opacity), width);
            }
        }
        CanvasShape::Polyline {
            color,
            opacity,
            width,
            ref points,
        } => {
            NSBezierPath::clipRect(whole);
            lines(&palette.color(color, opacity), width, points, false);
        }
        CanvasShape::Polygon {
            color,
            opacity,
            width,
            ref points,
        } => {
            NSBezierPath::clipRect(whole);
            lines(&palette.color(color, opacity), width, points, true);
        }
        CanvasShape::Text {
            color,
            opacity,
            width,
            at,
            size: font,
            ref text,
        } => {
            if width == 0.0 || text.is_empty() {
                return;
            }
            let color = palette.color(color, opacity);
            let text_size = if font > 0.0 {
                font
            } else {
                NSFont::systemFontSize()
            };
            let text = styled(text, font, Some((&color, width)));
            let room = text.size();
            NSBezierPath::clipRect(rect(around_letters(
                at,
                [room.width, room.height],
                size,
                text_size,
            )));
            text.drawAtPoint(NSPoint::new(at[0], at[1]));
        }
        CanvasShape::Part { .. } => {}
    }
}

/// What is seen of a text at this place in a canvas of this size. A letter may be larger than
/// the room that it has in its line: a J begins before it. A Label shows that, and so does the
/// canvas, on each side where the room of the text itself is inside.
fn around_letters(at: [f64; 2], room: [f64; 2], size: [f64; 2], font: f64) -> [f64; 4] {
    // No letter reaches further than this beyond its room.
    let before = [0, 1].map(|side| if at[side] >= 0.0 { font } else { 0.0 });
    // The smallest part of a pixel is no reason to cut something off.
    let is_inside = |side: usize| at[side] + room[side] <= size[side] + 0.01;
    let after = [0, 1].map(|side| if is_inside(side) { font } else { 0.0 });
    [
        -before[0],
        -before[1],
        size[0] + before[0] + after[0],
        size[1] + before[1] + after[1],
    ]
}

/// A rectangle, whose corners may be so round that it is a circle.
fn rounded(color: &NSColor, line: f64, frame: [f64; 4], radius: f64) {
    let [_, _, width, height] = frame;
    if width < 0.0 || height < 0.0 || radius < 0.0 {
        return;
    }
    let radius = radius.min(width.min(height) / 2.0);
    let path = match radius > 0.0 {
        true => {
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect(frame), radius, radius)
        }
        false => NSBezierPath::bezierPathWithRect(rect(frame)),
    };
    show(&path, color, line);
}

fn lines(color: &NSColor, line: f64, points: &[[f64; 2]], is_closed: bool) {
    let path = NSBezierPath::bezierPath();
    for (at, [x, y]) in points.iter().enumerate() {
        match at {
            0 => path.moveToPoint(NSPoint::new(*x, *y)),
            _ => path.lineToPoint(NSPoint::new(*x, *y)),
        }
    }
    if points.is_empty() {
        return;
    }
    if is_closed {
        path.closePath();
    }
    path.setLineJoinStyle(NSLineJoinStyle::Round);
    show(&path, color, line);
}

/// Fills a path, or draws a line along it, with one half on each side.
fn show(path: &NSBezierPath, color: &NSColor, line: f64) {
    if line < 0.0 {
        color.setFill();
        path.fill();
    } else if line > 0.0 {
        color.setStroke();
        path.setLineWidth(line);
        path.stroke();
    }
}
