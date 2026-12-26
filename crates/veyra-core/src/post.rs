//! The part of an application that other threads may touch.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{Application, ApplicationGone};

pub(crate) type Callback = Box<dyn FnOnce(&Application) + Send>;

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
        {
            let mut waiting = self.0.lock();
            match waiting.as_mut() {
                Some(callbacks) => callbacks.push(callback),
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

/// What the UI thread and other threads share.
pub(crate) struct Shared {
    /// Posted and not yet taken by a turn; `None` without an application.
    waiting: Mutex<Option<Vec<Callback>>>,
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
            waiting: Mutex::new(Some(Vec::new())),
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
        if self.requested.load(Ordering::SeqCst) {
            (self.requester)();
        }
    }

    /// Starts a turn: returns the callbacks it has to run.
    pub fn take(&self) -> Vec<Callback> {
        self.requested.store(false, Ordering::SeqCst);
        self.lock().as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// The application no longer exists.
    pub fn close(&self) {
        // Dropped after the lock is released: a callback's `Drop` may post.
        let callbacks = self.lock().take();
        drop(callbacks);
    }

    /// No application code runs under the lock, and the list is valid at any
    /// moment, so a poisoned lock is safe to use.
    fn lock(&self) -> MutexGuard<'_, Option<Vec<Callback>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
