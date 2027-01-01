//! The pointer and keys for the widget in a NativeHost, from the request to the core.

use nativane_core::{
    ActionError, Application, HostInput, Inputting, KeyPress, Modifiers, NodeId, Place,
    PointerButton, WidgetKind,
};

use crate::handle::{in_front, reason_of, refused as refusal};
use crate::protocol::{ActionKind, ActionParams, Argument, Button, Error, codes};
use crate::snapshot::Snapshot;

/// Has the platform begin with it.
pub(crate) fn begin(
    app: &Application,
    params: &ActionParams,
) -> Result<(NodeId, Inputting), Error> {
    let input = read(params).map_err(|why| {
        let message = format!("{:?}: {why}", params.action.name());
        Error::new(codes::INVALID_PARAMS, message)
    })?;
    let (node, kind) = {
        let snapshot = Snapshot::take(app);
        let entry = &snapshot.entries[snapshot.find(&params.target)?];
        (entry.node, entry.kind)
    };
    let begun = app.input(node, &input);
    let inputting = begun.map_err(|error| match error {
        ActionError::Unsupported if kind != WidgetKind::NativeHost => {
            let message = format!(
                "{}: {:?} is for the widget in a NativeHost only{}",
                params.target,
                params.action.name(),
                instead(kind)
            );
            refusal(reason_of(&error), message)
        }
        error => refused(app, &params.target, &error),
    })?;
    Ok((node, inputting))
}

/// What tests a node of this kind.
fn instead(kind: WidgetKind) -> String {
    let action = match kind {
        WidgetKind::Button
        | WidgetKind::TableColumn
        | WidgetKind::MenuItem
        | WidgetKind::Message => "click",
        WidgetKind::Checkbox | WidgetKind::Toggle => "toggle",
        WidgetKind::TextInput
        | WidgetKind::TextArea
        | WidgetKind::Slider
        | WidgetKind::Select
        | WidgetKind::RadioGroup
        | WidgetKind::Table
        | WidgetKind::Tabs
        | WidgetKind::OpenDialog
        | WidgetKind::SaveDialog => "set_value",
        WidgetKind::List => "scroll_to",
        _ => return String::new(),
    };
    format!("; {} has {action:?}", kind.with_article())
}

/// The answer for input that the widget has not got, or not all of it.
pub(crate) fn refused(app: &Application, target: &str, error: &ActionError) -> Error {
    let why = |error: &ActionError| match error {
        ActionError::Covered(front) => in_front(app, *front),
        error => error.to_string(),
    };
    let ActionError::Partly { given, error } = error else {
        return refusal(reason_of(error), format!("{target}: {}", why(error)));
    };
    let message = format!("{target}: {given}: {}", why(error));
    let mut refused = refusal(reason_of(error), message);
    if let Some(data) = &mut refused.data {
        data.done = Some(given.done);
    }
    refused
}

const A_PLACE: &str = "it needs a place as its \"value\": \"30,12\", in logical pixels from the top \
                       left corner of the host, or the name of a part";

/// What the request asks for, or why it asks for nothing that there is.
fn read(params: &ActionParams) -> Result<HostInput, String> {
    let action = params.action;
    let texts = match &params.value {
        Some(Argument::String(text)) => std::slice::from_ref(text),
        Some(Argument::Strings(texts)) => texts,
        _ => &[],
    };
    let takes_button = matches!(action, ActionKind::Press | ActionKind::Drag);
    if !takes_button && (params.with.is_some() || params.button.is_some()) {
        return Err("\"with\" and \"button\" are for \"press\" and \"drag\" only".into());
    }
    if params.double.is_some() && action != ActionKind::Press {
        return Err("\"double\" is for \"press\" only".into());
    }
    let with = match &params.with {
        Some(with) => with.parse().map_err(|error| format!("{error}"))?,
        None => Modifiers::default(),
    };
    let button = match params.button {
        Some(Button::Right) => PointerButton::Secondary,
        Some(Button::Left) | None => PointerButton::Primary,
    };
    match (action, texts) {
        (ActionKind::Hover, [place]) => Ok(HostInput::Hover(Place::parse(place))),
        (ActionKind::Press, [place]) => Ok(HostInput::Press {
            place: Place::parse(place),
            button,
            with,
            is_double: params.double == Some(true),
        }),
        (ActionKind::Drag, places @ [_, _, ..]) => Ok(HostInput::Drag {
            places: places.iter().map(|place| Place::parse(place)).collect(),
            button,
            with,
        }),
        (ActionKind::Drag, _) => {
            Err("it needs a list of two places at least, such as [\"10,12\", \"92,12\"]".into())
        }
        (ActionKind::Wheel, [place, notches]) => {
            let notches = notches
                .parse()
                .ok()
                .filter(|n: &i32| (1..=100).contains(&n.abs()));
            let notches = notches.ok_or("the notches are a number from 1 to 100, or below 0")?;
            let place = Place::parse(place);
            Ok(HostInput::Wheel { place, notches })
        }
        (ActionKind::Wheel, _) => {
            Err("it needs a list of a place and the notches, such as [\"92,12\", \"3\"]".into())
        }
        (ActionKind::Key, [_, ..]) => {
            let keys = texts.iter().map(|text| text.parse::<KeyPress>());
            let keys = keys.collect::<Result<_, _>>();
            Ok(HostInput::Keys(keys.map_err(|error| error.to_string())?))
        }
        (ActionKind::Key, _) => Err("it needs a key as its \"value\", or a list of them".into()),
        (ActionKind::Type, [text]) if !text.is_empty() => Ok(HostInput::Text(text.clone())),
        (ActionKind::Type, _) => Err("it needs a text as its \"value\", not an empty one".into()),
        _ => Err(A_PLACE.into()),
    }
}
