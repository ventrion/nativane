//! The part of an application that other threads may touch.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{Application, ApplicationGone, TurnError};

pub(crate) type Callback = Box<dyn FnOnce(&Application) + Send>;
pub(crate) type AfterTurn = Box<dyn FnOnce(&Application) -> Result<(), TurnError> + Send>;

/// Hands work to the UI thread from any thread. The only part of the core
/// that is `Send`.
#[derive(Clone)]
pub struct Poster(pub(crate) Arc<Shared>);

impl Poster {
    /// Has the UI thread run `callback` in its next turn. Callbacks run in the
    /// order in which they were posted. One that is posted during a turn waits
    /// for the turn after it, so that a callback may post itself again without
    /// blocking the platform's loop.
    ///
    /// Fails, and drops the callback, if the application no longer exists.
    pub fn post(
        &self,
        callback: impl FnOnce(&Application) + Send + 'static,
    ) -> Result<(), ApplicationGone> {
        let callback: Callback = Box::new(callback);
        self.add(callback, |waiting| &mut waiting.callbacks)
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
    /// handle.
    ///
    /// Fails, and drops the callback, if the application no longer exists.
    pub fn post_after_turn(
        &self,
        callback: impl FnOnce(&Application) -> Result<(), TurnError> + Send + 'static,
    ) -> Result<(), ApplicationGone> {
        let callback: AfterTurn = Box::new(callback);
        self.add(callback, |waiting| &mut waiting.after_turn)
    }

    fn add<T, L: Extend<T>>(
        &self,
        callback: T,
        list: impl FnOnce(&mut Waiting) -> &mut L,
    ) -> Result<(), ApplicationGone> {
        {
            let mut waiting = self.0.lock();
            match waiting.as_mut() {
                Some(waiting) => list(waiting).extend([callback]),
                None => {
                    // The callback's own `Drop` may post again.
                    drop(waiting);
                    return Err(ApplicationGone);
                }
            }
        }
        self.0.request_turn();
        Ok(())
    }
}

/// Posted and not yet run.
#[derive(Default)]
pub(crate) struct Waiting {
    callbacks: Vec<Callback>,
    after_turn: VecDeque<AfterTurn>,
}

/// What the UI thread and other threads share.
pub(crate) struct Shared {
    /// `None` without an application.
    waiting: Mutex<Option<Waiting>>,
    /// Whether a turn was requested that has not started. Every change is
    /// stored before the flag is set, and a turn clears the flag before it
    /// looks for changes, so none is missed.
    requested: AtomicBool,
    /// From [`Backend::turn_requester`](crate::Backend::turn_requester).
    requester: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn new(requester: Box<dyn Fn() + Send + Sync>) -> Self {
        Shared {
            waiting: Mutex::new(Some(Waiting::default())),
            requested: AtomicBool::new(false),
            requester,
        }
    }

    pub fn request_turn(&self) {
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

    /// Starts a turn: returns the callbacks it has to run.
    pub fn take(&self) -> Vec<Callback> {
        self.requested.store(false, Ordering::SeqCst);
        let mut waiting = self.lock();
        waiting
            .as_mut()
            .map(|waiting| std::mem::take(&mut waiting.callbacks))
            .unwrap_or_default()
    }

    /// The next callback to run after a turn.
    pub fn take_after_turn(&self) -> Option<AfterTurn> {
        self.lock().as_mut()?.after_turn.pop_front()
    }

    pub fn has_after_turn(&self) -> bool {
        let waiting = self.lock();
        waiting.as_ref().is_some_and(|w| !w.after_turn.is_empty())
    }

    /// The application no longer exists.
    pub fn close(&self) {
        // Dropped after the lock is released: a callback's `Drop` may post.
        let waiting = self.lock().take();
        drop(waiting);
    }

    /// No application code runs under the lock, and the list is valid at any
    /// moment, so a poisoned lock is safe to use.
    fn lock(&self) -> MutexGuard<'_, Option<Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
