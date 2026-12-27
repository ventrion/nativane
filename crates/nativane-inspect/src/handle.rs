//! From a request to its response, inside the application.

use std::error::Error as _;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

use nativane_core::{
    Action, ActionError, Application, Capability, CaptureError, Moment, NodeId, POST_BUDGET,
    TurnError, Value, WidgetKind,
};

use crate::protocol::{
    ActionKind, ActionParams, ActionResult, Call, Error, ErrorData, MethodResult, Refusal, Request,
    Response, SIZE_FORMAT, Scalar, Screenshot, ScreenshotParams, Tree, VALUE_FOR_SET_VALUE, codes,
    parse_size,
};
use crate::snapshot::Snapshot;

/// How many turns a request waits for the application to settle. An
/// application may post to itself for ever, which is no error. The requests of
/// other clients do not count, as they ask for no turn while this one is
/// carried out.
const MAX_TURNS: usize = 100;

/// How many turns of one request may take [`POST_BUDGET`] or longer and still ask
/// for another. Threads that post faster than the application works that off would
/// otherwise have the request run turns for most of a second, in which the platform
/// neither handles events nor draws. With this it is a tenth of a second, and an
/// application that has just a little more to do still settles.
///
/// It goes by the time and not by what is left, because a binding may hold back
/// what was posted to it, as that of Python does.
const MAX_LONG_TURNS: usize = 10;

/// Whether there is a clock: in a page, the one of the standard library panics.
/// Nor are there threads that post.
const HAS_CLOCK: bool = !cfg!(all(target_family = "wasm", target_os = "unknown"));

/// How often a request that waits for the platform puts its answer off because
/// the application has asked for one more turn. An application that changes
/// something for every picture always has.
const MAX_POSTPONEMENTS: u8 = 3;

/// What came of a request apart from its answer.
#[must_use]
#[derive(Debug)]
pub struct Handled {
    /// The first error of the turns that the request has run. The caller
    /// handles it as the platform's loop handles the error of any turn.
    pub turn: Result<(), TurnError>,
    /// If both the turns that were pending and those after the action have
    /// failed, the first error of the latter, which the caller hands on as
    /// well.
    pub turn_after_action: Option<TurnError>,
    /// `None` if the answer has been given. Otherwise it follows when the
    /// platform has drawn, which may never happen: the caller sets a limit and
    /// calls [`Waiting::give_up`] then.
    pub waiting: Option<Waiting>,
}

/// Carries out a request on the UI thread, and calls `reply` with the answer.
///
/// It runs the turns that are pending first, so that the answer describes a
/// settled application, and after an action it runs turns until the
/// application has settled again. So it must not be called inside a turn,
/// which gives an error;
/// [`Poster::post_after_turn`](nativane_core::Poster::post_after_turn) finds the
/// right moment.
///
/// The answer tells of what the platform shows after the last turn. If the
/// platform has not drawn that yet, this returns without having called `reply`,
/// because the platform draws in its own loop. `reply` is dropped without a call
/// if the application ends before.
pub fn handle(
    app: &Application,
    request: Request,
    reply: impl FnOnce(Response) + Send + 'static,
) -> Handled {
    let id = request.id;
    let reply = move |result| reply(Response::new(Some(id), result));
    let mut patience = MAX_LONG_TURNS;
    let before = settle(app, &mut patience);
    if before.error == Some(TurnError::Reentrant) {
        let message = "the inspection cannot be used inside a turn";
        reply(Err(Error::new(codes::INTERNAL_ERROR, message)));
        return Handled {
            turn: Ok(()),
            turn_after_action: None,
            waiting: None,
        };
    }
    let mut after = Settled::default();
    let question = match request.call {
        Call::Tree => Ok(Question::Tree),
        Call::Issues => Ok(Question::Issues),
        Call::Node(params) => Ok(Question::Node(params.target)),
        Call::Action(params) => {
            act(app, params, &mut patience, &before, &mut after).map_err(|mut error| {
                if let Some(pending) = before.pending_failure() {
                    error.message = format!("{}; {pending}", error.message);
                }
                error
            })
        }
        Call::Screenshot(params) => Ok(Question::Screenshot(params)),
    };
    let waiting = match question {
        Ok(question) => Pending::start(app, question, Box::new(reply)),
        Err(error) => {
            reply(Err(error));
            None
        }
    };
    let (turn, turn_after_action) = match (before.error, after.error) {
        (Some(pending), after) => (Err(pending), after),
        (None, after) => (after.map_or(Ok(()), Err), None),
    };
    Handled {
        turn,
        turn_after_action,
        waiting,
    }
}

/// A request whose answer waits until the platform has drawn. It does not keep
/// the request alive: that ends with the application.
#[derive(Clone)]
pub struct Waiting(Weak<Mutex<Option<Pending>>>);

impl std::fmt::Debug for Waiting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Waiting").finish_non_exhaustive()
    }
}

impl Waiting {
    /// Gives the answer with what the platform shows now, marked as outdated.
    /// To be called on the UI thread and, like [`handle`], not inside a turn.
    /// Does nothing if the answer has been given.
    pub fn give_up(&self, app: &Application) {
        if let Some(mut pending) = self.take() {
            pending.snapshot = Snapshot::take(app);
            pending.answer(app);
        }
    }

    /// Drops the request, and `reply` with it. May be called on any thread.
    pub fn cancel(&self) {
        drop(self.take());
    }

    /// Whether the request is answered or dropped.
    pub fn is_over(&self) -> bool {
        self.0.upgrade().is_none_or(|slot| lock(&slot).is_none())
    }

    fn take(&self) -> Option<Pending> {
        let slot = self.0.upgrade()?;
        lock(&slot).take()
    }
}

fn lock(slot: &Mutex<Option<Pending>>) -> MutexGuard<'_, Option<Pending>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the answer is to tell. It can be found again after every turn.
enum Question {
    Tree,
    Issues,
    Node(String),
    Screenshot(ScreenshotParams),
    /// An action that has been carried out.
    Action {
        node: NodeId,
        turn_error: Option<String>,
    },
}

type Reply = Box<dyn FnOnce(Result<MethodResult, Error>) + Send>;

/// A question that is not answered yet.
struct Pending {
    question: Question,
    /// The application after the last turn.
    snapshot: Snapshot,
    postponements: u8,
    reply: Reply,
}

impl Pending {
    /// Answers at once if the platform has drawn everything.
    fn start(app: &Application, question: Question, reply: Reply) -> Option<Waiting> {
        let pending = Pending {
            question,
            snapshot: Snapshot::take(app),
            postponements: 0,
            reply,
        };
        for root in pending.roots(app) {
            // Fails only for a node that is gone, which nobody waits for.
            let _ = app.request_drawing(root);
        }
        if pending.is_drawn(app) {
            pending.answer(app);
            return None;
        }
        let slot = Arc::new(Mutex::new(Some(pending)));
        let waiting = Waiting(Arc::downgrade(&slot));
        app.watch(move |app, moment| {
            let mut place = lock(&slot);
            let Some(pending) = place.as_mut() else {
                return ControlFlow::Break(());
            };
            if !pending.follow(app, moment) {
                return ControlFlow::Continue(());
            }
            let pending = place.take();
            drop(place);
            if let Some(pending) = pending {
                pending.answer(app);
            }
            ControlFlow::Break(())
        });
        Some(waiting)
    }

    /// Returns whether it is time to answer.
    fn follow(&mut self, app: &Application, moment: Moment) -> bool {
        if moment == Moment::Turn {
            self.snapshot = Snapshot::take(app);
        }
        if !self.is_drawn(app) {
            if moment == Moment::Turn {
                for root in self.roots(app) {
                    if app.is_current(root) == Ok(false) {
                        let _ = app.request_drawing(root);
                    }
                }
            }
            return false;
        }
        // The size that the platform has given a window may need another turn.
        if app.is_turn_requested() && self.postponements < MAX_POSTPONEMENTS {
            self.postponements += 1;
            return false;
        }
        true
    }

    /// The roots that the answer is about; none if it is an error.
    fn roots(&self, app: &Application) -> Vec<NodeId> {
        let snapshot = &self.snapshot;
        let index = match &self.question {
            Question::Tree | Question::Issues => {
                let roots = snapshot.roots.iter();
                return roots.map(|root| snapshot.entries[*root].node).collect();
            }
            Question::Node(target) => snapshot.find(target).ok(),
            Question::Screenshot(params) => to_capture(app, snapshot, params).ok(),
            Question::Action { node, .. } => snapshot.position(*node),
        };
        let root = index.map(|index| snapshot.entries[snapshot.root(index)].node);
        root.into_iter().collect()
    }

    fn is_drawn(&self, app: &Application) -> bool {
        let roots = self.roots(app);
        roots.iter().all(|root| app.is_current(*root) != Ok(false))
    }

    fn answer(mut self, app: &Application) {
        self.snapshot.look(app);
        let snapshot = &self.snapshot;
        let result = match self.question {
            Question::Tree => Ok(MethodResult::Tree(tree(app, snapshot))),
            Question::Issues => Ok(MethodResult::Issues(snapshot.report_issues())),
            Question::Node(target) => {
                let found = snapshot.find(&target);
                found.map(|index| MethodResult::Node(Box::new(snapshot.report(index))))
            }
            Question::Screenshot(params) => {
                screenshot(app, snapshot, &params).map(MethodResult::Screenshot)
            }
            Question::Action { node, turn_error } => {
                let index = snapshot.position(node);
                Ok(MethodResult::Action(Box::new(ActionResult {
                    node: index.map(|index| snapshot.report(index)),
                    turn_error,
                })))
            }
        };
        (self.reply)(result);
    }
}

/// The outcome of running turns until none is requested.
#[derive(Default)]
struct Settled {
    error: Option<TurnError>,
    /// Why it was not waited any longer, if it has not settled.
    gave_up: Option<String>,
}

/// Runs at least one turn, which handles all input. `patience` is what is left of
/// [`MAX_LONG_TURNS`].
fn settle(app: &Application, patience: &mut usize) -> Settled {
    let mut settled = Settled::default();
    for _ in 0..MAX_TURNS {
        let start = HAS_CLOCK.then(Instant::now);
        if let Err(error) = app.run_turn() {
            let is_final = error == TurnError::Reentrant;
            settled.error.get_or_insert(error);
            if is_final {
                return settled;
            }
        }
        // Other threads may still ask for turns when it is over.
        if !app.is_turn_requested() || app.is_finished() {
            return settled;
        }
        if start.is_some_and(|start| start.elapsed() >= POST_BUDGET) {
            *patience = patience.saturating_sub(1);
            if *patience == 0 {
                let reason = "the application has not settled, as more is posted to it than it \
                              gets done";
                settled.gave_up = Some(reason.into());
                return settled;
            }
        }
    }
    settled.gave_up = Some(format!(
        "the application has not settled after {MAX_TURNS} turns and keeps going"
    ));
    settled
}

impl Settled {
    /// Adds what came of the turns that have run since.
    fn add(&mut self, later: Settled) {
        self.error = self.error.take().or(later.error);
        self.gave_up = self.gave_up.take().or(later.gave_up);
    }

    fn message(&self) -> Option<String> {
        if let Some(error) = &self.error {
            return Some(with_causes(error));
        }
        self.gave_up.clone()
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

fn tree(app: &Application, snapshot: &Snapshot) -> Tree {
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
    patience: &mut usize,
    before: &Settled,
    after: &mut Settled,
) -> Result<Question, Error> {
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
        (ActionKind::Resize, Some(value)) => {
            let size = match &value {
                Scalar::String(value) => parse_size(value),
                _ => None,
            };
            let Some((width, height)) = size else {
                return Err(Error::new(codes::INVALID_PARAMS, SIZE_FORMAT));
            };
            Action::Resize { width, height }
        }
        (ActionKind::SetValue | ActionKind::Resize, None) | (_, Some(_)) => {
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
            _ if reason == Refusal::Unsupported && matches!(action, Action::Resize { .. }) => {
                format!("{}: {}", params.target, no_resize(app, kind))
            }
            _ => format!("{}: {error}", params.target),
        };
        refused(reason, message)
    })?;
    *after = settle(app, patience);
    if matches!(action, Action::Resize { .. }) {
        // The height that a window needs at its new width is known only after
        // the layout, and a platform may give it that with its next picture.
        // Fails only for a node that is gone.
        let _ = app.request_drawing(node);
        after.add(settle(app, patience));
    }
    let failures: Vec<_> = before
        .pending_failure()
        .into_iter()
        .chain(after.message())
        .collect();
    Ok(Question::Action {
        node,
        turn_error: (!failures.is_empty()).then(|| failures.join("; ")),
    })
}

/// Why `resize` is not for a node of this kind here, and what to do.
fn no_resize(app: &Application, kind: WidgetKind) -> String {
    let capabilities = &app.backend_info().capabilities;
    // A platform that shows one window inside something else decides its size.
    if kind == WidgetKind::Window && !capabilities.contains(&Capability::MultipleWindows) {
        let message = "the page decides the size of a Window; whoever controls the page should \
                       change the size of its viewport or of the element with the application \
                       instead, for example with Playwright's setViewportSize";
        return message.into();
    }
    format!("only a Window can be resized, not a {}", kind.name())
}

/// The node of which `screenshot` wants a picture.
fn to_capture(
    app: &Application,
    snapshot: &Snapshot,
    params: &ScreenshotParams,
) -> Result<usize, Error> {
    let info = app.backend_info();
    if !info.capabilities.contains(&Capability::Screenshot) {
        let message = format!("the backend {:?} cannot take screenshots", info.name);
        return Err(refused(Refusal::Unsupported, message));
    }
    match (&params.target, &snapshot.roots[..]) {
        (Some(target), _) => snapshot.find(target),
        (None, [root]) => Ok(*root),
        (None, []) => {
            let message = "the application shows nothing";
            Err(Error::new(codes::TARGET_NOT_FOUND, message))
        }
        (None, roots) => Err(snapshot.ambiguous("the application shows", roots)),
    }
}

fn screenshot(
    app: &Application,
    snapshot: &Snapshot,
    params: &ScreenshotParams,
) -> Result<Screenshot, Error> {
    let index = to_capture(app, snapshot, params)?;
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
    Ok(Screenshot {
        png: image.png,
        outdated: snapshot.is_outdated(index),
    })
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
