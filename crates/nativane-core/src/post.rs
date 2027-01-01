//! The part of an application that other threads may touch.

use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{Application, ApplicationGone, TurnError};

pub(crate) type Callback = Box<dyn FnOnce(&Application) + Send>;
type TurnResult = Result<(), TurnError>;
/// A callback of [`Poster::follow_turns`].
pub(crate) type Follower =
    Box<dyn FnMut(&Application, &TurnResult) -> ControlFlow<TurnResult, TurnResult> + Send>;

/// How long the callbacks of [`Poster::post`] may keep one turn going, about half
/// the time of a picture. What is left then has the next turn, after the platform
/// has handled its events and drawn. The core looks at the clock between two
/// callbacks and does not interrupt one, and at least one runs in every turn. The
/// batches of their changes and the layouts count, but the last ones begin when the
/// callbacks have used up the time.
///
/// On the web there is no such limit: a page has no other threads that post, and
/// what a callback posts has the next turn anyway.
pub const POST_BUDGET: Duration = Duration::from_millis(8);

/// Whether there is a clock: in a page, the one of the standard library panics.
const HAS_CLOCK: bool = !cfg!(all(target_family = "wasm", target_os = "unknown"));

/// The time that the posted callbacks of one turn have used, with their batches.
#[derive(Default)]
pub(crate) struct Budget {
    /// When the first of them began. Always `None` without a clock.
    start: Option<Instant>,
}

impl Budget {
    /// A callback is about to run.
    pub fn begin(&mut self) {
        if HAS_CLOCK {
            self.start.get_or_insert_with(Instant::now);
        }
    }

    /// Whether there is time for another one.
    pub fn is_left(&self) -> bool {
        self.start.is_none_or(|start| start.elapsed() < POST_BUDGET)
    }
}

/// Hands work to the UI thread from any thread. The only part of the core
/// that is `Send`.
#[derive(Clone)]
pub struct Poster(pub(crate) Arc<Shared>);

impl Poster {
    /// Has the UI thread run `callback` in its next turn. Callbacks run in the
    /// order in which they were posted. One that is posted during a turn waits
    /// for the turn after it, so that a callback may post itself again without
    /// blocking the platform's loop. A turn that has no time for all of them, see
    /// [`POST_BUDGET`], leaves the rest to the next one.
    ///
    /// Those that run one after the other may share a batch. So a callback finds the
    /// changes of the one before it in the tree, but possibly not in the controls,
    /// and [`Application::perform`] may be refused.
    ///
    /// There may be any number of them, and nothing tells that the UI thread is
    /// behind. Who has much to report should do so no more often than the screen
    /// changes.
    ///
    /// If the application ends first, the callback is dropped on the UI thread
    /// without having run.
    ///
    /// Fails, and drops the callback, if the application no longer exists.
    pub fn post(
        &self,
        callback: impl FnOnce(&Application) + Send + 'static,
    ) -> Result<(), ApplicationGone> {
        let callback: Callback = Box::new(callback);
        self.add(callback, |waiting, callback| {
            waiting.callbacks.push_back(callback);
            true
        })
    }

    /// Ends the application, see [`Application::quit`], from any thread. The input
    /// that waits is handled before that. The callbacks that were
    /// [posted](Self::post) before are not waited for: they do not run any more.
    /// Who wants them to run posts a callback that quits.
    ///
    /// Fails if the application no longer exists.
    pub fn quit(&self) -> Result<(), ApplicationGone> {
        if self.0.lock().is_none() {
            return Err(ApplicationGone);
        }
        if self.0.start_quitting() {
            self.0.request_turn();
        }
        Ok(())
    }

    /// Has the UI thread run `callback` right after a turn, when none is under
    /// way, so that it may run turns itself and see what they return. This is
    /// for tools such as the inspection, which act on the application from
    /// outside and wait for the effect. An application uses
    /// [`post`](Self::post).
    ///
    /// One callback runs per turn, in the order in which they were posted,
    /// also if the turn has failed. The error the callback returns becomes that
    /// of the turn it follows, unless that has one of its own, so a callback
    /// that runs turns should return their error for the platform's loop to
    /// handle. While one callback runs, the others that wait do not request a
    /// turn, so [`Application::is_turn_requested`] tells it whether the
    /// application itself has settled.
    ///
    /// Fails, and drops the callback, if the application no longer exists.
    pub fn post_after_turn(
        &self,
        callback: impl FnOnce(&Application) -> Result<(), TurnError> + Send + 'static,
    ) -> Result<(), ApplicationGone> {
        let mut callback = Some(callback);
        self.follow_turns(move |app, _| {
            // It is called only once, as it breaks.
            let callback = callback.take();
            ControlFlow::Break(callback.map_or(Ok(()), |callback| callback(app)))
        })
    }

    /// The same for a tool that has to wait for later turns without holding up the
    /// platform's loop. As long as `callback` returns `Continue`, it runs again
    /// after the next turn, which is requested. The callbacks of this and of
    /// [`post_after_turn`](Self::post_after_turn) that were posted after it wait for
    /// it to return `Break`, and do not request a turn meanwhile. So their order
    /// stays, and [`Application::is_turn_requested`] tells it whether the
    /// application itself has asked for another turn.
    ///
    /// It is given what came of the turn it follows, whose error the platform's loop
    /// gets already. Both kinds of return carry the result of the turns that it has
    /// run itself.
    pub fn follow_turns(
        &self,
        callback: impl FnMut(
            &Application,
            &Result<(), TurnError>,
        ) -> ControlFlow<Result<(), TurnError>, Result<(), TurnError>>
        + Send
        + 'static,
    ) -> Result<(), ApplicationGone> {
        let callback: Follower = Box::new(callback);
        self.add(callback, |waiting, callback| {
            // With others before it, the turn is requested, or will be when the
            // first of them has returned.
            let is_first = waiting.after_turn.is_empty() && !waiting.is_after_turn;
            waiting.after_turn.push_back(callback);
            is_first
        })
    }

    /// `add` returns whether the callback needs a turn to be requested.
    fn add<T>(
        &self,
        callback: T,
        add: impl FnOnce(&mut Waiting, T) -> bool,
    ) -> Result<(), ApplicationGone> {
        let needs_turn = {
            let mut waiting = self.0.lock();
            match waiting.as_mut() {
                Some(waiting) => add(waiting, callback),
                None => {
                    // The callback's own `Drop` may post again.
                    drop(waiting);
                    return Err(ApplicationGone);
                }
            }
        };
        if needs_turn {
            self.0.request_turn();
        }
        Ok(())
    }
}

/// Posted and not yet run.
#[derive(Default)]
pub(crate) struct Waiting {
    callbacks: VecDeque<Callback>,
    after_turn: VecDeque<Follower>,
    /// Whether one of `after_turn` is running, which may run turns.
    is_after_turn: bool,
}

/// What the UI thread and other threads share.
pub(crate) struct Shared {
    /// `None` without an application.
    waiting: Mutex<Option<Waiting>>,
    /// Whether a turn was requested that has not started. Every change is
    /// stored before the flag is set, and a turn clears the flag before it
    /// looks for changes, so none is missed.
    requested: AtomicBool,
    /// Whether the application itself has requested that turn, and not only what follows
    /// each of them.
    wanted: AtomicBool,
    /// Whether `quit` was called.
    is_quitting: AtomicBool,
    /// From [`Backend::turn_requester`](crate::Backend::turn_requester).
    requester: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn new(requester: Box<dyn Fn() + Send + Sync>) -> Self {
        Shared {
            waiting: Mutex::new(Some(Waiting::default())),
            requested: AtomicBool::new(false),
            wanted: AtomicBool::new(false),
            is_quitting: AtomicBool::new(false),
            requester,
        }
    }

    pub fn request_turn(&self) {
        self.wanted.store(true, Ordering::SeqCst);
        self.request_any_turn();
    }

    fn request_any_turn(&self) {
        if !self.requested.swap(true, Ordering::SeqCst) {
            (self.requester)();
        }
    }

    /// Asks again for a requested turn that did not start.
    pub fn repeat_request(&self) {
        if self.is_turn_requested() {
            (self.requester)();
        }
    }

    pub fn is_turn_requested(&self) -> bool {
        self.requested.load(Ordering::SeqCst)
    }

    /// The same, but not for a turn that only a callback of
    /// [`follow_turns`](Poster::follow_turns) needs.
    pub fn is_turn_wanted(&self) -> bool {
        self.wanted.load(Ordering::SeqCst)
    }

    /// `quit` was called. Returns whether that is new. A turn has to follow.
    pub fn start_quitting(&self) -> bool {
        !self.is_quitting.swap(true, Ordering::SeqCst)
    }

    pub fn is_quitting(&self) -> bool {
        self.is_quitting.load(Ordering::SeqCst)
    }

    /// Starts a turn: returns the callbacks that were posted since the last one.
    pub fn take(&self) -> VecDeque<Callback> {
        self.requested.store(false, Ordering::SeqCst);
        self.wanted.store(false, Ordering::SeqCst);
        let mut waiting = self.lock();
        waiting
            .as_mut()
            .map(|waiting| std::mem::take(&mut waiting.callbacks))
            .unwrap_or_default()
    }

    /// The next callback to run after a turn. `None` after a turn that such a
    /// callback runs, which leaves the others to the outer turn.
    pub fn start_after_turn(&self) -> Option<Follower> {
        let mut waiting = self.lock();
        let waiting = waiting.as_mut().filter(|w| !w.is_after_turn)?;
        let callback = waiting.after_turn.pop_front()?;
        waiting.is_after_turn = true;
        Some(callback)
    }

    /// The callback from [`start_after_turn`](Self::start_after_turn) has
    /// ended. Requests a turn for the next one.
    pub fn end_after_turn(&self) {
        if let Some(waiting) = self.lock().as_mut() {
            waiting.is_after_turn = false;
        }
        if self.has_after_turn() {
            self.request_any_turn();
        }
    }

    /// Whether callbacks wait to run after a turn.
    pub fn has_after_turn(&self) -> bool {
        let waiting = self.lock();
        waiting.as_ref().is_some_and(|w| !w.after_turn.is_empty())
    }

    /// Has the callback from [`start_after_turn`](Self::start_after_turn) run again
    /// after the next turn, before all others.
    pub fn repeat_after_turn(&self, callback: Follower) {
        let mut waiting = self.lock();
        if let Some(waiting) = waiting.as_mut() {
            waiting.after_turn.push_front(callback);
            return;
        }
        // Its own `Drop` may post again.
        drop(waiting);
        drop(callback);
    }

    /// How many callbacks of [`Poster::post`] no turn has taken yet.
    pub fn posted(&self) -> usize {
        self.lock().as_ref().map_or(0, |w| w.callbacks.len())
    }

    /// The application no longer exists. Returns what waits, to be dropped: that
    /// happens outside the lock, as a callback's `Drop` may post.
    pub fn close(&self) -> Option<Waiting> {
        self.lock().take()
    }

    /// No application code runs under the lock, and the list is valid at any
    /// moment, so a poisoned lock is safe to use.
    fn lock(&self) -> MutexGuard<'_, Option<Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
