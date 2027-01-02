//! From a request to its response, inside the application.

use std::error::Error as _;
use std::ops::{ControlFlow, Range};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

use nativane_core::{
    Action, ActionError, Application, Capability, CaptureError, Inputting, Moment, NodeId,
    POST_BUDGET, Poster, PropertyId, TurnError, Value, WidgetKind,
};

use crate::host_input;

use crate::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Error, ErrorData, Frame, MethodResult,
    ROWS_FORMAT, Refusal, Request, Response, Rows, SIZE_FORMAT, Screenshot, ScreenshotParams, Tree,
    VALUE_FOR_SET_VALUE, codes, parse_rows, parse_size,
};
use crate::snapshot::Snapshot;

/// How many turns a request runs itself before it leaves them to the platform's loop.
/// An application that settles at once is so answered at once. The turns of this
/// also end when they have taken [`POST_BUDGET`], as the platform neither handles
/// events nor draws meanwhile. Whether the application will settle, neither tells.
const TURNS_AT_ONCE: usize = 10;

/// Whether there is a clock: in a page, the one of the standard library panics.
const HAS_CLOCK: bool = !cfg!(all(target_family = "wasm", target_os = "unknown"));

/// How often a request that waits for the platform puts its answer off because
/// the application has asked for one more turn. An application that changes
/// something for every picture always has.
const MAX_POSTPONEMENTS: u8 = 3;

/// What came of a part of a request apart from the answer.
#[must_use]
#[derive(Debug)]
pub struct Handled {
    /// The first error of the turns that this part has run. The caller
    /// handles it as the platform's loop handles the error of any turn.
    pub turn: Result<(), TurnError>,
    /// If both the turns before the action and those after it have failed in this
    /// part, the first error of the latter, which the caller hands on as well.
    pub turn_after_action: Option<TurnError>,
    /// Whether the request is over, and what to do if not.
    pub progress: Progress,
}

/// How far a request is.
#[must_use]
#[derive(Debug)]
pub enum Progress {
    /// The application has more to do. The request goes on after the next turn,
    /// which the platform's loop runs: call [`Handling::go_on`] then.
    Settling,
    /// Everything is done, and the answer follows when the platform has drawn,
    /// which may never happen: the caller sets a limit and calls
    /// [`Waiting::give_up`] or [`Waiting::expire`] then.
    Drawing(Waiting),
    /// The answer has been given.
    Answered,
}

type Reply = Box<dyn FnOnce(Result<MethodResult, Error>) + Send>;

/// A request on its way through the application.
///
/// An application that ends before the request has acted or answered is not asked
/// any more, and the answer is that it is ending.
///
/// The answer describes a settled application: one that asks for no further turn.
/// So a request runs the turns that are pending first, and after an action those
/// that the action has caused. It runs a few of them itself. If the application has
/// more to do than that, the platform's loop runs them, so that it goes on to handle
/// events and to draw, and the request waits.
///
/// That may go on for ever, which is no error: an application may post to itself in
/// every turn, and threads may post faster than it works that off. Nothing tells
/// this from much work that comes to an end. So the caller sets a limit, after which
/// the request goes on with what there is.
///
/// [`Poster::follow_turns`](nativane_core::Poster::follow_turns) calls
/// [`go_on`](Self::go_on) at the right moments, and keeps the requests in their
/// order.
///
/// `reply` is dropped without a call if this is, or if the application ends before
/// the platform has drawn.
pub struct Handling {
    stage: Stage,
    /// The first error of the turns before the action.
    before: Option<TurnError>,
    /// The first error of the turns after the action.
    after: Option<TurnError>,
    is_late: Box<dyn FnMut() -> bool + Send>,
    /// `None` once the answer is given or waits for the platform.
    reply: Option<Reply>,
}

/// What the request waits for the application to settle for.
enum Stage {
    /// Nothing has happened yet.
    New(Call),
    /// To carry out the call.
    Pending(Call),
    /// The platform gives the widget in a NativeHost the pointer or keys, which takes some
    /// turns of its loop.
    Inputting {
        node: NodeId,
        target: String,
        inputting: Inputting,
    },
    /// To tell what has come of an action.
    Acted {
        node: NodeId,
        /// Whether a drawing is still to be asked for, as the action was `resize`.
        /// The height that a window needs at its new width is known only after the
        /// layout, and a platform may give it that with its next picture.
        is_resized: bool,
        /// What the action was to give the widget in a NativeHost.
        asked: Option<Asked>,
    },
    Over,
}

/// The errors of the turns that a part of a request has run.
#[derive(Default)]
struct OwnErrors {
    before: Option<TurnError>,
    after: Option<TurnError>,
}

impl OwnErrors {
    fn with(self, progress: Progress) -> Handled {
        let (turn, turn_after_action) = match (self.before, self.after) {
            (Some(before), after) => (Err(before), after),
            (None, after) => (after.map_or(Ok(()), Err), None),
        };
        Handled {
            turn,
            turn_after_action,
            progress,
        }
    }
}

impl Handling {
    /// `is_late` is asked when the request would have to wait for the application to
    /// settle, the first time before it does so, and then after every turn. When it
    /// returns `true`, the request does not wait any longer. `reply` is called with
    /// the answer, on the UI thread.
    pub fn new(
        request: Request,
        is_late: impl FnMut() -> bool + Send + 'static,
        reply: impl FnOnce(Response) + Send + 'static,
    ) -> Handling {
        let id = request.id;
        Handling {
            stage: Stage::New(request.call),
            before: None,
            after: None,
            is_late: Box::new(is_late),
            reply: Some(Box::new(move |result| {
                reply(Response::new(Some(id), result));
            })),
        }
    }

    /// Carries the request out as far as possible. To be called on the UI thread
    /// after a turn, of which `turn` is the result, until the progress is no longer
    /// [`Settling`](Progress::Settling); after that it does nothing.
    ///
    /// It runs turns, so inside a turn the answer is an error.
    pub fn go_on(&mut self, app: &Application, turn: &Result<(), TurnError>) -> Handled {
        let mut own = OwnErrors::default();
        let mut stage = std::mem::replace(&mut self.stage, Stage::Over);
        let mut is_settled = is_settled(app);
        match stage {
            Stage::New(call) => {
                let ran = run_turns(app);
                if ran.error == Some(TurnError::Reentrant) {
                    let message = "the inspection cannot be used inside a turn";
                    self.answer(Err(Error::new(codes::INTERNAL_ERROR, message)));
                    return own.with(Progress::Answered);
                }
                self.before.clone_from(&ran.error);
                own.before = ran.error;
                is_settled = ran.is_settled;
                stage = Stage::Pending(call);
            }
            // The loop has the error already.
            Stage::Pending(_) => note(&mut self.before, turn.as_ref().err()),
            Stage::Inputting { .. } | Stage::Acted { .. } => {
                note(&mut self.after, turn.as_ref().err());
            }
            Stage::Over => {}
        }
        loop {
            if let Stage::Inputting {
                node,
                target,
                inputting,
            } = &stage
            {
                match inputting.result() {
                    // The backend sets the limits for it, and a turn follows.
                    None if !app.is_finished() => {
                        self.stage = stage;
                        return own.with(Progress::Settling);
                    }
                    Some(Err(error)) => {
                        let mut error = host_input::refused(app, target, &error);
                        if let Some(failure) = self.turn_error(true) {
                            error.message = format!("{}; {failure}", error.message);
                        }
                        self.answer(Err(error));
                        return own.with(Progress::Answered);
                    }
                    Some(Ok(())) | None => {
                        let node = *node;
                        is_settled = self.run_turns_after_action(app, &mut own);
                        stage = Stage::Acted {
                            node,
                            is_resized: false,
                            asked: None,
                        };
                    }
                }
            }
            if !is_settled && !matches!(stage, Stage::Over) && !(self.is_late)() {
                self.stage = stage;
                return own.with(Progress::Settling);
            }
            let question = match stage {
                // What is left of it is not what the request is about.
                Stage::Pending(_) if app.is_finished() => {
                    self.answer(Err(ending()));
                    return own.with(Progress::Answered);
                }
                Stage::Pending(call) => match call {
                    Call::Tree => Question::Tree,
                    Call::Issues => Question::Issues,
                    Call::Node(params) => match params.rows.as_deref().map(parse_rows) {
                        Some(None) => {
                            let error = Error::new(codes::INVALID_PARAMS, ROWS_FORMAT);
                            self.answer(Err(error));
                            return own.with(Progress::Answered);
                        }
                        rows => Question::Node(params.target, rows.flatten()),
                    },
                    Call::Screenshot(params) => Question::Screenshot(params),
                    Call::Action(params) if params.action.is_input() => {
                        match host_input::begin(app, &params) {
                            Ok((node, inputting)) => {
                                stage = Stage::Inputting {
                                    node,
                                    target: params.target,
                                    inputting,
                                };
                                continue;
                            }
                            Err(mut error) => {
                                if let Some(pending) = self.pending_failure() {
                                    error.message = format!("{}; {pending}", error.message);
                                }
                                self.answer(Err(error));
                                return own.with(Progress::Answered);
                            }
                        }
                    }
                    Call::Action(params) => match act(app, params) {
                        Ok((node, action)) => {
                            let is_resized = matches!(action, Action::Resize { .. });
                            let asked = Asked::of(app, node, action);
                            is_settled = self.run_turns_after_action(app, &mut own);
                            stage = Stage::Acted {
                                node,
                                is_resized,
                                asked,
                            };
                            continue;
                        }
                        Err(mut error) => {
                            if let Some(pending) = self.pending_failure() {
                                error.message = format!("{}; {pending}", error.message);
                            }
                            self.answer(Err(error));
                            return own.with(Progress::Answered);
                        }
                    },
                },
                Stage::Acted {
                    node,
                    is_resized: true,
                    asked,
                } => {
                    // Fails only for a node that is gone.
                    let _ = app.request_drawing(node);
                    is_settled = self.run_turns_after_action(app, &mut own);
                    stage = Stage::Acted {
                        node,
                        is_resized: false,
                        asked,
                    };
                    continue;
                }
                Stage::Acted { node, asked, .. } => {
                    let turn_error = self.turn_error(is_settled);
                    Question::Action {
                        node,
                        turn_error,
                        asked,
                    }
                }
                // `New` and `Inputting` are over by now.
                Stage::New(_) | Stage::Inputting { .. } | Stage::Over => {
                    return own.with(Progress::Answered);
                }
            };
            let Some(reply) = self.reply.take() else {
                return own.with(Progress::Answered);
            };
            let waiting = Pending::start(app, question, reply);
            return own.with(waiting.map_or(Progress::Answered, Progress::Drawing));
        }
    }

    fn run_turns_after_action(&mut self, app: &Application, own: &mut OwnErrors) -> bool {
        let ran = run_turns(app);
        note(&mut self.after, ran.error.as_ref());
        note(&mut own.after, ran.error.as_ref());
        ran.is_settled
    }

    fn answer(&mut self, result: Result<MethodResult, Error>) {
        if let Some(reply) = self.reply.take() {
            reply(result);
        }
    }

    /// What to tell the client of an action about the turns.
    fn turn_error(&self, is_settled: bool) -> Option<String> {
        let not_settled = "the application has not settled, as it always has more to do";
        let after = match &self.after {
            Some(error) => Some(with_causes(error)),
            None => (!is_settled).then(|| not_settled.into()),
        };
        let failures: Vec<_> = self.pending_failure().into_iter().chain(after).collect();
        (!failures.is_empty()).then(|| failures.join("; "))
    }

    /// What to tell the client about the turns that were pending.
    fn pending_failure(&self) -> Option<String> {
        let error = self.before.as_ref()?;
        Some(format!(
            "a turn that was pending failed: {}",
            with_causes(error)
        ))
    }
}

/// The error for a request that the application will not carry out any more.
pub(crate) fn ending() -> Error {
    Error::new(codes::APPLICATION_ENDED, "the application is ending")
}

/// Keeps the first error.
fn note(first: &mut Option<TurnError>, error: Option<&TurnError>) {
    if first.is_none() {
        *first = error.cloned();
    }
}

/// Whether the application has nothing left to do. A callback of
/// [`Poster::follow_turns`](nativane_core::Poster::follow_turns) sees only what the
/// application itself has asked for, not other clients.
fn is_settled(app: &Application) -> bool {
    // Other threads may still ask for turns when it is over.
    !app.is_turn_requested() || app.is_finished()
}

/// What came of turns that a request has run itself.
struct Ran {
    /// The first one.
    error: Option<TurnError>,
    is_settled: bool,
}

/// Runs turns until the application has settled, but only a few. At least one, which
/// handles all input.
fn run_turns(app: &Application) -> Ran {
    let start = HAS_CLOCK.then(Instant::now);
    let mut error = None;
    for _ in 0..TURNS_AT_ONCE {
        let result = app.run_turn();
        note(&mut error, result.as_ref().err());
        let is_settled = is_settled(app);
        if is_settled || result == Err(TurnError::Reentrant) {
            return Ran { error, is_settled };
        }
        if start.is_some_and(|start| start.elapsed() >= POST_BUDGET) {
            break;
        }
    }
    Ran {
        error,
        is_settled: false,
    }
}

fn with_causes(error: &TurnError) -> String {
    let causes = std::iter::successors(error.source(), |&error| error.source());
    let causes = causes.map(|cause| format!(": {cause}"));
    error.to_string() + &causes.collect::<String>()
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
    /// To be called on the UI thread, not inside a turn.
    /// Does nothing if the answer has been given.
    pub fn give_up(&self, app: &Application) {
        if let Some(mut pending) = self.take() {
            pending.snapshot = Snapshot::take(app);
            pending.read_rows(app);
            pending.answer(app);
        }
    }

    /// The same from any thread: the answer comes with the next turn, which this
    /// requests, whatever other requests wait for.
    pub fn expire(&self) {
        let Some(slot) = self.0.upgrade() else {
            return;
        };
        let poster = lock(&slot).as_mut().map(|pending| {
            pending.is_expired = true;
            pending.poster.clone()
        });
        if let Some(poster) = poster {
            // Only for the turn. Fails without an application, which has dropped
            // the request.
            let _ = poster.post(|_| {});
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
    /// The node, and the rows of it to tell of instead of those in view.
    Node(String, Option<Range<usize>>),
    Screenshot(ScreenshotParams),
    /// An action that has been carried out.
    Action {
        node: NodeId,
        turn_error: Option<String>,
        /// What the action was to give the widget in a NativeHost.
        asked: Option<Asked>,
    },
}

/// A question that is not answered yet.
struct Pending {
    question: Question,
    /// The application after the last turn.
    snapshot: Snapshot,
    /// The rows that are asked for, from the same moment.
    rows: Option<Rows>,
    postponements: u8,
    /// Whether it must not wait any longer.
    is_expired: bool,
    poster: Poster,
    reply: Reply,
}

impl Pending {
    /// Answers at once if the platform has drawn everything.
    fn start(app: &Application, question: Question, reply: Reply) -> Option<Waiting> {
        let mut pending = Pending {
            question,
            snapshot: Snapshot::take(app),
            rows: None,
            postponements: 0,
            is_expired: false,
            poster: app.poster(),
            reply,
        };
        pending.read_rows(app);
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

    /// Asks the application for the rows that the question is about. To be called with
    /// each snapshot, when the platform is not busy.
    fn read_rows(&mut self, app: &Application) {
        if let Question::Node(target, Some(rows)) = &self.question {
            let node = self.snapshot.find(target).ok();
            let node = node.map(|index| self.snapshot.entries[index].node);
            self.rows = node.and_then(|node| self.snapshot.read_rows(app, node, rows.clone()));
        }
    }

    /// Returns whether it is time to answer.
    fn follow(&mut self, app: &Application, moment: Moment) -> bool {
        if moment == Moment::Turn {
            self.snapshot = Snapshot::take(app);
            self.read_rows(app);
        }
        if self.is_expired {
            return true;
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
            Question::Node(target, _) => snapshot.find(target).ok(),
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

    /// The nodes that the answer tells of.
    fn reported(&self) -> Vec<usize> {
        let snapshot = &self.snapshot;
        let index = match &self.question {
            Question::Tree | Question::Issues => return (0..snapshot.entries.len()).collect(),
            Question::Node(target, _) => snapshot.find(target).ok(),
            Question::Screenshot(_) => None,
            Question::Action { node, .. } => snapshot.position(*node),
        };
        index.map_or_else(Vec::new, |index| snapshot.subtree(index))
    }

    fn answer(mut self, app: &Application) {
        let reported = self.reported();
        self.snapshot.look(app, &reported);
        let snapshot = &self.snapshot;
        let result = match self.question {
            // The last action may well be what has ended the application.
            Question::Tree | Question::Issues | Question::Node(..) | Question::Screenshot(_)
                if app.is_finished() =>
            {
                Err(ending())
            }
            Question::Tree => Ok(MethodResult::Tree(tree(app, snapshot))),
            Question::Issues => Ok(MethodResult::Issues(snapshot.report_issues())),
            Question::Node(target, wanted) => snapshot.find(&target).and_then(|index| {
                let mut node = snapshot.report(index);
                if wanted.is_some() {
                    let kind = snapshot.entries[index].kind;
                    let has_rows = matches!(kind, WidgetKind::Table | WidgetKind::List);
                    let rows = self.rows.ok_or_else(|| match has_rows {
                        true => refused(
                            Refusal::Failed,
                            format!("{target}: no rows can be read now"),
                        ),
                        false => {
                            let kind = kind.with_article();
                            let message = format!("{target}: {kind} has no rows");
                            refused(Refusal::Unsupported, message)
                        }
                    });
                    node.rows = Some(rows?);
                }
                Ok(MethodResult::Node(Box::new(node)))
            }),
            Question::Screenshot(params) => {
                screenshot(app, snapshot, &params).map(MethodResult::Screenshot)
            }
            Question::Action {
                node,
                turn_error,
                asked,
            } => {
                let index = snapshot.position(node);
                let node_as_it_is = index.map(|index| snapshot.report(index));
                let (value_unchanged, size_instead) = match asked {
                    Some(Asked::Value(asked)) => (asked.unchanged(app, node), None),
                    Some(Asked::Size { width, height }) => {
                        let frame = node_as_it_is.as_ref().and_then(|node| node.frame);
                        (
                            None,
                            frame.and_then(|frame| other_size(width, height, frame)),
                        )
                    }
                    None => (None, None),
                };
                Ok(MethodResult::Action(Box::new(ActionResult {
                    node: node_as_it_is,
                    turn_error,
                    value_unchanged,
                    size_instead,
                })))
            }
        };
        (self.reply)(result);
    }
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

/// The size of a frame, as `resize` writes one, if it is not the one asked for. Platforms
/// round to whole pixels.
fn other_size(width: Option<f64>, height: Option<f64>, frame: Frame) -> Option<String> {
    let (got_width, got_height) = (frame.width, frame.height);
    let is_other = |asked: Option<f64>, got: f64| asked.is_some_and(|it| (it - got).abs() >= 1.0);
    let differs = is_other(width, got_width) || is_other(height, got_height);
    // As the frame of the node is written.
    let written = |length: f64| (length * 100.0).round() / 100.0;
    differs.then(|| format!("{}x{}", written(got_width), written(got_height)))
}

/// What was asked for that only the node as it is afterwards tells whether it has.
enum Asked {
    Value(AskedValue),
    /// The size of a Window or Dialog, which the platform decides.
    Size {
        width: Option<f64>,
        height: Option<f64>,
    },
}

/// A value that the application was asked to give the widget in a NativeHost. Only what
/// the host says of its value afterwards tells whether it has.
struct AskedValue {
    value: String,
    before: String,
}

impl Asked {
    /// Before the turn that hands it to the application.
    fn of(app: &Application, node: NodeId, action: Action) -> Option<Asked> {
        match (app.kind(node), action) {
            (_, Action::Resize { width, height }) => Some(Asked::Size { width, height }),
            (Ok(WidgetKind::NativeHost), Action::SetValue(Value::String(value)))
                if app.tells_value(node) == Ok(true) =>
            {
                Some(Asked::Value(AskedValue {
                    value,
                    before: AskedValue::now(app, node)?,
                }))
            }
            _ => None,
        }
    }
}

impl AskedValue {
    fn now(app: &Application, node: NodeId) -> Option<String> {
        match app.property(node, PropertyId::HostedValue) {
            Ok(Value::String(value)) => Some(value),
            _ => None,
        }
    }

    /// The value that the host still has, if it has neither changed nor is the one
    /// asked for. That is no error: the application may take it later.
    fn unchanged(self, app: &Application, node: NodeId) -> Option<String> {
        let AskedValue { value, before } = self;
        let is_same = AskedValue::now(app, node).is_some_and(|now| now == before);
        (is_same && value != before).then_some(before)
    }
}

/// Performs an action. Its effects follow with the next turn.
fn act(app: &Application, params: ActionParams) -> Result<(NodeId, Action), Error> {
    let is_for_input = params.with.is_some() || params.button.is_some() || params.double.is_some();
    if is_for_input {
        let message = "\"with\" and \"button\" are for \"press\" and \"drag\" only, and \"double\" \
                       for \"press\"";
        return Err(Error::new(codes::INVALID_PARAMS, message));
    }
    let action = match (params.action, params.value) {
        (ActionKind::Click, value @ Some(_)) => return answer(app, &params.target, value),
        (ActionKind::Click, None) => Action::Click,
        (ActionKind::SetValue, Some(value)) => Action::SetValue(match value {
            Argument::Bool(value) => Value::Bool(value),
            Argument::Number(value) => Value::F64(value),
            Argument::String(value) => Value::String(value),
            Argument::Strings(values) => Value::Strings(values.into()),
        }),
        (ActionKind::Toggle, None) => Action::Toggle,
        (ActionKind::Submit, None) => Action::Submit,
        (ActionKind::Focus, None) => Action::Focus,
        (ActionKind::ScrollTo, None) => Action::ScrollTo,
        (ActionKind::ScrollTo, Some(Argument::String(key))) => Action::ScrollToKey(key),
        (ActionKind::ScrollTo, Some(_)) => {
            let message = "the \"value\" of \"scroll_to\" is the key of a record, a string";
            return Err(Error::new(codes::INVALID_PARAMS, message));
        }
        (ActionKind::Close, None) => Action::Close,
        (ActionKind::Resize, Some(value)) => {
            let size = match &value {
                Argument::String(value) => parse_size(value),
                _ => None,
            };
            let Some((width, height)) = size else {
                return Err(Error::new(codes::INVALID_PARAMS, SIZE_FORMAT));
            };
            Action::Resize { width, height }
        }
        // Input for a NativeHost has gone its own way: see `host_input`.
        _ => {
            return Err(Error::new(codes::INVALID_PARAMS, VALUE_FOR_SET_VALUE));
        }
    };
    let (node, kind) = {
        let snapshot = Snapshot::take(app);
        let entry = &snapshot.entries[snapshot.find(&params.target)?];
        (entry.node, entry.kind)
    };
    if matches!(kind, WidgetKind::Message | WidgetKind::NativeHost) && action == Action::Click {
        return answer(app, &params.target, None);
    }
    // The backend would only say that it has failed.
    if let Action::SetValue(value) = &action {
        let wanted = match kind {
            WidgetKind::TextInput | WidgetKind::TextArea | WidgetKind::NativeHost => {
                Some("a string")
            }
            WidgetKind::Slider => Some("a number"),
            WidgetKind::Table if matches!(value, Value::String(_)) => None,
            // One key is sent as a string, too.
            WidgetKind::Table => Some("a list of strings"),
            WidgetKind::OpenDialog if matches!(value, Value::String(_)) => None,
            WidgetKind::OpenDialog => Some("a list of strings"),
            WidgetKind::SaveDialog => Some("a string"),
            _ => None,
        };
        let sent = match value {
            Value::Bool(_) => "a boolean",
            Value::String(_) => "a string",
            Value::Strings(_) => "a list of strings",
            _ => "a number",
        };
        if let Some(wanted) = wanted.filter(|wanted| *wanted != sent) {
            let message = format!(
                "{}: \"value\" for {} must be {wanted}, not {sent}",
                params.target,
                kind.with_article()
            );
            return Err(Error::new(codes::INVALID_PARAMS, message));
        }
    }
    perform(app, &params.target, kind, node, action)
}

/// Presses the button of a Message, or clicks the part of a NativeHost, that `value` names.
fn answer(
    app: &Application,
    target: &str,
    value: Option<Argument>,
) -> Result<(NodeId, Action), Error> {
    let (node, kind) = {
        let snapshot = Snapshot::take(app);
        let entry = &snapshot.entries[snapshot.find(target)?];
        (entry.node, entry.kind)
    };
    if kind == WidgetKind::NativeHost {
        let Some(Argument::String(part)) = value else {
            let message = format!(
                "{target}: \"click\" on a NativeHost needs the name of a part as its \"value\", \
                 a string"
            );
            return Err(Error::new(codes::INVALID_PARAMS, message));
        };
        return perform(app, target, kind, node, Action::ClickPart(part));
    }
    if kind != WidgetKind::Message {
        let kind = kind.with_article();
        let message = format!(
            "{target}: \"click\" takes a \"value\" only for a Message or a NativeHost, not for \
             {kind}"
        );
        return Err(Error::new(codes::INVALID_PARAMS, message));
    }
    let there = app.answers(node).unwrap_or_default();
    let asked = there
        .iter()
        .find(|answer| value == Some(Argument::String(answer.name().into())));
    let Some(&answer) = asked else {
        let names: Vec<_> = there.iter().map(|a| format!("{:?}", a.name())).collect();
        let message = format!(
            "{target}: \"click\" on a Message needs the button as its \"value\"; this one has {}",
            names.join(", ")
        );
        return Err(Error::new(codes::INVALID_PARAMS, message));
    };
    perform(app, target, kind, node, Action::Answer(answer))
}

/// Why a NativeHost does not support an action.
fn no_answer(action: &Action) -> &'static str {
    match action {
        Action::SetValue(_) => "the application takes no value for the widget (`on_set_value`)",
        Action::ClickPart(_) => "the application takes no click on a part (`on_click_part`)",
        Action::ScrollTo => "the node is in no ScrollView",
        _ => "a NativeHost does not support this action",
    }
}

pub(crate) fn reason_of(error: &ActionError) -> Refusal {
    match error {
        ActionError::Hidden => Refusal::Hidden,
        ActionError::Covered(_) | ActionError::Behind(_) => Refusal::Covered,
        ActionError::Disabled => Refusal::Disabled,
        ActionError::Unsupported | ActionError::NotPossible(_) => Refusal::Unsupported,
        ActionError::NotReady => Refusal::NotReady,
        ActionError::StaleNode(_) | ActionError::Failed(_) => Refusal::Failed,
        ActionError::Partly { error, .. } => reason_of(error),
    }
}

/// What to do about the window that is in front of that of a node.
pub(crate) fn in_front(app: &Application, front: NodeId) -> String {
    let snapshot = Snapshot::take(app);
    let front = snapshot.position(front).map(|front| {
        let kind = snapshot.entries[front].kind;
        let end = match kind {
            kind if kind.is_answered() => "answered",
            _ => "closed",
        };
        let (kind, path) = (kind.name(), snapshot.path(front));
        format!("the {kind} {path:?} is in front of its window and has to be {end} first")
    });
    front.unwrap_or_default()
}

fn perform(
    app: &Application,
    target: &str,
    kind: WidgetKind,
    node: NodeId,
    action: Action,
) -> Result<(NodeId, Action), Error> {
    app.perform(node, &action).map_err(|error| {
        let reason = reason_of(&error);
        let instead = match (kind, &action) {
            (WidgetKind::Checkbox | WidgetKind::Toggle, Action::SetValue(_)) => Some("toggle"),
            (WidgetKind::Button, Action::SetValue(_)) => Some("click"),
            _ => None,
        };
        let message = match instead {
            Some(instead) if reason == Refusal::Unsupported => format!(
                "{}: a {} has no \"set_value\", use \"{instead}\"",
                target,
                kind.name()
            ),
            _ if reason == Refusal::Unsupported && matches!(action, Action::Resize { .. }) => {
                format!("{}: {}", target, no_resize(app, kind))
            }
            _ if reason == Refusal::Unsupported && kind == WidgetKind::NativeHost => {
                format!("{target}: {}", no_answer(&action))
            }
            _ if reason == Refusal::Unsupported && action == Action::ScrollTo => {
                format!("{}: the node is in no ScrollView", target)
            }
            _ if reason == Refusal::Unsupported && matches!(action, Action::ScrollToKey(_)) => {
                format!(
                    "{}: {} has no records to scroll to",
                    target,
                    kind.with_article()
                )
            }
            _ => match error {
                ActionError::Covered(front) => format!("{target}: {}", in_front(app, front)),
                _ => format!("{}: {error}", target),
            },
        };
        refused(reason, message)
    })?;
    Ok((node, action))
}

/// Why `resize` is not for a node of this kind here, and what to do.
fn no_resize(app: &Application, kind: WidgetKind) -> String {
    let capabilities = &app.backend_info().capabilities;
    // A platform that shows one window inside something else decides its size.
    let is_in_page = !capabilities.contains(&Capability::MultipleWindows);
    if kind == WidgetKind::Dialog && is_in_page {
        return "a Dialog in a page has no border to drag; its width and height decide its size, \
                or its content"
            .into();
    }
    if kind == WidgetKind::Window && is_in_page {
        let message = "the page decides the size of a Window; whoever controls the page should \
                       change the size of its viewport or of the element with the application \
                       instead, for example with Playwright's setViewportSize";
        return message.into();
    }
    if kind == WidgetKind::Window {
        return "the Window is embedded: the application around it decides its size".into();
    }
    format!(
        "only a Window or Dialog can be resized, not {}",
        kind.with_article()
    )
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

pub(crate) fn refused(reason: Refusal, message: String) -> Error {
    Error {
        code: codes::REFUSED,
        message,
        data: Some(ErrorData {
            reason: Some(reason),
            ..ErrorData::default()
        }),
    }
}
