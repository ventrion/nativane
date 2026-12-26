//! From a request to its response, inside the application.

use std::error::Error as _;

use nativane_core::{
    Action, ActionError, Application, Capability, CaptureError, TurnError, Value, WidgetKind,
};

use crate::protocol::{
    ActionKind, ActionParams, ActionResult, Call, Error, ErrorData, MethodResult, Refusal, Request,
    Response, Scalar, Screenshot, ScreenshotParams, Tree, VALUE_FOR_SET_VALUE, codes,
};
use crate::snapshot::Snapshot;

/// How many turns a request waits for the application to settle. An
/// application may post to itself for ever, which is no error. The requests of
/// other clients do not count, as they ask for no turn while this one is
/// carried out.
const MAX_TURNS: usize = 100;

/// What came of a request.
#[derive(Debug)]
pub struct Answer {
    /// For the client.
    pub response: Response,
    /// The first error of the turns that the request has run. The caller
    /// handles it as the platform's loop handles the error of any turn.
    pub turn: Result<(), TurnError>,
    /// If both the turns that were pending and those after the action have
    /// failed, the first error of the latter, which the caller hands on as
    /// well.
    pub turn_after_action: Option<TurnError>,
}

/// Carries out a request on the UI thread.
///
/// It runs the turns that are pending first, so that the answer describes a
/// settled application, and after an action it runs turns until the
/// application has settled again. So it must not be called inside a turn,
/// which gives an error;
/// [`Poster::post_after_turn`](nativane_core::Poster::post_after_turn) finds the
/// right moment.
pub fn handle(app: &Application, request: Request) -> Answer {
    let before = settle(app);
    if before.error == Some(TurnError::Reentrant) {
        let message = "the inspection cannot be used inside a turn";
        let error = Error::new(codes::INTERNAL_ERROR, message);
        return Answer {
            response: Response::new(Some(request.id), Err(error)),
            turn: Ok(()),
            turn_after_action: None,
        };
    }
    let mut after = Settled::default();
    let result = match request.call {
        Call::Tree => Ok(MethodResult::Tree(tree(app))),
        Call::Issues => Ok(MethodResult::Issues(Snapshot::take(app).report_issues())),
        Call::Node(params) => {
            let snapshot = Snapshot::take(app);
            let found = snapshot.find(&params.target);
            found.map(|index| MethodResult::Node(Box::new(snapshot.report(index))))
        }
        Call::Action(params) => act(app, params, &before, &mut after)
            .map(|result| MethodResult::Action(Box::new(result)))
            .map_err(|mut error| {
                if let Some(pending) = before.pending_failure() {
                    error.message = format!("{}; {pending}", error.message);
                }
                error
            }),
        Call::Screenshot(params) => screenshot(app, params).map(MethodResult::Screenshot),
    };
    let (turn, turn_after_action) = match (before.error, after.error) {
        (Some(pending), after) => (Err(pending), after),
        (None, after) => (after.map_or(Ok(()), Err), None),
    };
    Answer {
        response: Response::new(Some(request.id), result),
        turn,
        turn_after_action,
    }
}

/// The outcome of running turns until none is requested.
#[derive(Default)]
struct Settled {
    error: Option<TurnError>,
    gave_up: bool,
}

fn settle(app: &Application) -> Settled {
    let mut settled = Settled::default();
    for _ in 0..MAX_TURNS {
        if let Err(error) = app.run_turn() {
            let is_final = error == TurnError::Reentrant;
            settled.error.get_or_insert(error);
            if is_final {
                return settled;
            }
        }
        if !app.is_turn_requested() {
            return settled;
        }
    }
    settled.gave_up = true;
    settled
}

impl Settled {
    fn message(&self) -> Option<String> {
        if let Some(error) = &self.error {
            return Some(with_causes(error));
        }
        self.gave_up.then(|| {
            format!("the application has not settled after {MAX_TURNS} turns and keeps going")
        })
    }

    /// What to tell the client about the turns that were pending.
    fn pending_failure(&self) -> Option<String> {
        let error = self.error.as_ref()?;
        Some(format!(
            "a turn that was pending failed: {}",
            with_causes(error)
        ))
    }
}

fn with_causes(error: &TurnError) -> String {
    let causes = std::iter::successors(error.source(), |&error| error.source());
    let causes = causes.map(|cause| format!(": {cause}"));
    error.to_string() + &causes.collect::<String>()
}

fn tree(app: &Application) -> Tree {
    let snapshot = Snapshot::take(app);
    let program = std::env::current_exe().ok();
    let name = program.as_ref().and_then(|program| program.file_stem());
    let info = app.backend_info();
    let capabilities = info.capabilities.iter();
    Tree {
        name: name.map(|name| name.to_string_lossy().into_owned()),
        backend: info.name.into(),
        capabilities: capabilities.map(|c| c.name().into()).collect(),
        roots: snapshot.roots.iter().map(|i| snapshot.report(*i)).collect(),
    }
}

fn act(
    app: &Application,
    params: ActionParams,
    before: &Settled,
    after: &mut Settled,
) -> Result<ActionResult, Error> {
    let action = match (params.action, params.value) {
        (ActionKind::Click, None) => Action::Click,
        (ActionKind::SetValue, Some(value)) => Action::SetValue(match value {
            Scalar::Bool(value) => Value::Bool(value),
            Scalar::Number(value) => Value::F64(value),
            Scalar::String(value) => Value::String(value),
        }),
        (ActionKind::Toggle, None) => Action::Toggle,
        (ActionKind::Submit, None) => Action::Submit,
        (ActionKind::Focus, None) => Action::Focus,
        (ActionKind::Close, None) => Action::Close,
        (ActionKind::SetValue, None) | (_, Some(_)) => {
            return Err(Error::new(codes::INVALID_PARAMS, VALUE_FOR_SET_VALUE));
        }
    };
    let (node, kind) = {
        let snapshot = Snapshot::take(app);
        let entry = &snapshot.entries[snapshot.find(&params.target)?];
        (entry.node, entry.kind)
    };
    // The backend would only say that it has failed.
    if let (WidgetKind::TextInput, Action::SetValue(value)) = (kind, &action) {
        let sent = match value {
            Value::String(_) => None,
            Value::Bool(_) => Some("a boolean"),
            _ => Some("a number"),
        };
        if let Some(sent) = sent {
            let message = format!(
                "{}: \"value\" for a TextInput must be a string, not {sent}",
                params.target
            );
            return Err(Error::new(codes::INVALID_PARAMS, message));
        }
    }
    app.perform(node, &action).map_err(|error| {
        let reason = match error {
            ActionError::Hidden => Refusal::Hidden,
            ActionError::Disabled => Refusal::Disabled,
            ActionError::Unsupported => Refusal::Unsupported,
            ActionError::NotReady => Refusal::NotReady,
            ActionError::StaleNode(_) | ActionError::Failed(_) => Refusal::Failed,
        };
        let instead = match (kind, &action) {
            (WidgetKind::Checkbox, Action::SetValue(_)) => Some("toggle"),
            (WidgetKind::Button, Action::SetValue(_)) => Some("click"),
            _ => None,
        };
        let message = match instead {
            Some(instead) if reason == Refusal::Unsupported => format!(
                "{}: a {} has no \"set_value\", use \"{instead}\"",
                params.target,
                kind.name()
            ),
            _ => format!("{}: {error}", params.target),
        };
        refused(reason, message)
    })?;
    *after = settle(app);
    let snapshot = Snapshot::take(app);
    let index = snapshot.entries.iter().position(|entry| entry.node == node);
    let failures: Vec<_> = before
        .pending_failure()
        .into_iter()
        .chain(after.message())
        .collect();
    Ok(ActionResult {
        node: index.map(|index| snapshot.report(index)),
        turn_error: (!failures.is_empty()).then(|| failures.join("; ")),
    })
}

fn screenshot(app: &Application, params: ScreenshotParams) -> Result<Screenshot, Error> {
    let info = app.backend_info();
    if !info.capabilities.contains(&Capability::Screenshot) {
        let message = format!("the backend {:?} cannot take screenshots", info.name);
        return Err(refused(Refusal::Unsupported, message));
    }
    let snapshot = Snapshot::take(app);
    let index = match (params.target, &snapshot.roots[..]) {
        (Some(target), _) => snapshot.find(&target)?,
        (None, [root]) => *root,
        (None, []) => {
            let message = "the application shows nothing";
            return Err(Error::new(codes::TARGET_NOT_FOUND, message));
        }
        (None, roots) => return Err(snapshot.ambiguous("the application shows", roots)),
    };
    let entry = &snapshot.entries[index];
    if entry.observed.is_none() {
        let message = format!("{}: the node is not shown", snapshot.path(index));
        return Err(refused(Refusal::Hidden, message));
    }
    let image = app.capture(entry.node).map_err(|error| {
        let reason = match error {
            CaptureError::Unsupported => Refusal::Unsupported,
            CaptureError::NotReady => Refusal::NotReady,
            CaptureError::StaleNode(_) | CaptureError::Failed(_) => Refusal::Failed,
        };
        refused(reason, format!("{}: {error}", snapshot.path(index)))
    })?;
    Ok(Screenshot { png: image.png })
}

fn refused(reason: Refusal, message: String) -> Error {
    Error {
        code: codes::REFUSED,
        message,
        data: Some(ErrorData {
            reason: Some(reason),
            paths: Vec::new(),
        }),
    }
}
