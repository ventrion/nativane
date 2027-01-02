//! How a shape is written into a drawing, for the writers in all languages: they differ
//! only in how they spell it.

use super::{Shape, ShapeField, ShapeType};
use crate::Type;

/// One step of writing a shape.
pub(super) enum Step {
    /// Adds these numbers to the list.
    Numbers(Vec<String>),
    /// Adds two numbers for each point of the field of this name.
    Points(String),
    /// Adds the bytes of the field of this name to the text.
    Text(String),
}

/// How a language spells the numbers of a field.
pub(super) struct Spelling {
    /// A truth value as a number.
    pub flag: fn(&str) -> String,
    /// An enum as a number.
    pub code: fn(&str) -> String,
    /// How many bytes a text has, or points a list, as a number.
    pub text_len: fn(&str) -> String,
    pub points_len: fn(&str) -> String,
    /// A number of a point, a rect or a colour.
    pub item: fn(&str, &ShapeType, usize) -> String,
}

/// The steps for a shape. `name` is how the language spells the name of a field.
pub(super) fn steps(shape: &Shape, name: fn(&str) -> String, spelling: &Spelling) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut numbers = vec![shape.code.to_string()];
    let mut texts = Vec::new();
    for ShapeField { name: own, ty, .. } in &shape.fields {
        let own = name(own);
        let items = |count| (0..count).map(|at| (spelling.item)(&own, ty, at)).collect();
        let more: Vec<String> = match ty {
            ShapeType::Value(Type::Bool) => vec![(spelling.flag)(&own)],
            ShapeType::Value(Type::Enum(_)) => vec![(spelling.code)(&own)],
            ShapeType::Value(_) => vec![own.clone()],
            ShapeType::Text => {
                texts.push(Step::Text(own.clone()));
                vec![(spelling.text_len)(&own)]
            }
            ShapeType::Point | ShapeType::Color => items(2),
            ShapeType::Rect => items(4),
            ShapeType::Points => vec![(spelling.points_len)(&own)],
        };
        numbers.extend(more);
        if *ty == ShapeType::Points {
            steps.push(Step::Numbers(std::mem::take(&mut numbers)));
            steps.push(Step::Points(own));
        }
    }
    if !numbers.is_empty() {
        steps.push(Step::Numbers(numbers));
    }
    steps.extend(texts);
    steps
}

/// What a field takes in every language, after its documentation.
pub(super) fn note(ty: &ShapeType) -> &'static str {
    match ty {
        ShapeType::Point => " As x and y.",
        ShapeType::Rect => " As x, y, width and height.",
        ShapeType::Points => " Each as x and y.",
        ShapeType::Color => " For a light and a dark look, each `0xRRGGBBAA` or a role below 0.",
        ShapeType::Value(_) | ShapeType::Text => "",
    }
}
