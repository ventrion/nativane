//! From a request to its response, inside the application.

use std::error::Error as _;

use nativane_core::{Action, ActionError, Application, Capability, CaptureError, TurnError, Value};

use crate::protocol::{
    ActionKind, ActionParams, ActionResult, Call, Error, ErrorData, MethodResult, Refusal, Request,
    Response, Scalar, Screenshot, ScreenshotParams, Tree, codes,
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
        };
    }
    let mut after = Settled::default();
    let result = match request.call {
        Call::Tree => Ok(MethodResult::Tree(tree(app))),
        Call::Issues => Ok(MethodResult::Issues(Snapshot::take(app).report_issues())),
        Call::Node(params) => {
            let snapshot = Snapshot::take(app);
            let found = snapshot.find(&params.target);
            found.map(|index| MethodResult::Node(snapshot.report(index)))
        }
        Call::Action(params) => act(app, params, &mut after).map(MethodResult::Action),
        Call::Screenshot(params) => screenshot(app, params).map(MethodResult::Screenshot),
    };
    Answer {
        response: Response::new(Some(request.id), result),
        turn: before.error.or(after.error).map_or(Ok(()), Err),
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
            let causes = std::iter::successors(error.source(), |&error| error.source());
            let causes = causes.map(|cause| format!(": {cause}"));
            return Some(error.to_string() + &causes.collect::<String>());
        }
        self.gave_up.then(|| {
            format!("the application has not settled after {MAX_TURNS} turns and keeps going")
        })
    }
}

fn tree(app: &Application) -> Tree {
    let snapshot = Snapshot::take(app);
    let program = std::env::current_exe().ok();
    let name = program.as_ref().and_then(|program| program.file_stem());
    Tree {
        name: name.map(|name| name.to_string_lossy().into_owned()),
        backend: app.backend_info().name.into(),
        roots: snapshot.roots.iter().map(|i| snapshot.report(*i)).collect(),
    }
}

fn act(
    app: &Application,
    params: ActionParams,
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
            let message = "\"set_value\" needs a \"value\", and no other action takes one";
            return Err(Error::new(codes::INVALID_PARAMS, message));
        }
    };
    let node = {
        let snapshot = Snapshot::take(app);
        snapshot.entries[snapshot.find(&params.target)?].node
    };
    app.perform(node, &action).map_err(|error| {
        let reason = match error {
            ActionError::Hidden => Refusal::Hidden,
            ActionError::Disabled => Refusal::Disabled,
            ActionError::Unsupported => Refusal::Unsupported,
            ActionError::NotReady => Refusal::NotReady,
            ActionError::StaleNode(_) | ActionError::Failed(_) => Refusal::Failed,
        };
        refused(reason, format!("{}: {error}", params.target))
    })?;
    *after = settle(app);
    let snapshot = Snapshot::take(app);
    let index = snapshot.entries.iter().position(|entry| entry.node == node);
    Ok(ActionResult {
        node: index.map(|index| snapshot.report(index)),
        turn_error: after.message(),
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
