//! What other threads give the application (section 10 of the architecture
//! document).
//!
//! The handler of a sender never leaves the UI thread. The core owns it, in a
//! derived signal of its own without dependencies, so that it is released with
//! that signal or with the application. Only a value travels, together with the
//! key under which the handler is found on the UI thread.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use nativane_core::{Application, ApplicationGone, Poster, SignalId, UsageError};

thread_local! {
    /// The handlers of the senders whose application is on this thread.
    static RECEIVERS: RefCell<BTreeMap<u64, Weak<dyn Any>>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// The end of a sender on the UI thread.
struct Receiver<T> {
    key: u64,
    handler: RefCell<Box<dyn FnMut(T)>>,
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        // Fails only while the thread ends, and the whole list with it.
        let _ = RECEIVERS.try_with(|all| all.borrow_mut().remove(&self.key));
    }
}

/// What the clones of a sender share. Dropped with the last of them, on
/// whatever thread that is.
struct Address {
    poster: Poster,
    key: u64,
    /// The signal that owns the handler.
    owner: SignalId,
}

impl Drop for Address {
    fn drop(&mut self) {
        let owner = self.owner;
        // After the values that were sent, as they arrive in order. Fails only
        // once the application has ended, which has released the handler.
        let _ = self.poster.post(move |app| {
            // Cannot fail, only this releases the signal.
            let _ = app.release_signal(owner);
        });
    }
}

/// Gives values to a handler on the UI thread, from any thread.
/// [`Ui::sender`] makes it, together with the handler.
///
/// It is `Clone` and `Send`, unlike the nodes and states of an application,
/// which stay on its thread. Clones give their values to the same handler. It
/// does not keep the application alive.
pub struct Sender<T> {
    /// `None` if it could not be made, which is reported.
    address: Option<Arc<Address>>,
    /// Not owned, so that the sender is `Send` and `Sync` whatever `T` is.
    values: PhantomData<fn(T)>,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Sender {
            address: self.address.clone(),
            values: PhantomData,
        }
    }
}

impl<T> fmt::Debug for Sender<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sender").finish_non_exhaustive()
    }
}

impl<T: Send + 'static> Sender<T> {
    /// A sender to `handler`, which the core of `app` owns from now on.
    pub(crate) fn open(
        app: &Application,
        handler: impl FnMut(T) + 'static,
    ) -> Result<Sender<T>, UsageError> {
        static NEXT_KEY: AtomicU64 = AtomicU64::new(0);
        let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let receiver = Rc::new(Receiver {
            key,
            handler: RefCell::new(Box::new(handler)),
        });
        let any: Rc<dyn Any> = receiver.clone();
        let weak = Rc::downgrade(&any);
        let owner = app.create_derived(&[], move |_| {
            let _ = &receiver;
            false
        })?;
        RECEIVERS.with_borrow_mut(|all| all.insert(key, weak));
        let poster = app.poster();
        Ok(Sender {
            address: Some(Arc::new(Address { poster, key, owner })),
            values: PhantomData,
        })
    }

    /// One that could not be made. That was reported.
    pub(crate) fn refused() -> Sender<T> {
        Sender {
            address: None,
            values: PhantomData,
        }
    }

    /// Has the UI thread run the handler with `value` in its next turn. It may
    /// be called on any thread, also on that of the application, in a handler
    /// for example, and before the interface is shown.
    ///
    /// Each value runs the handler once, in the order in which the values were
    /// sent, through this sender or any other of the application.
    ///
    /// The window goes on to react, however much is sent: a turn has 8 ms for it
    /// and leaves the rest to the next. Nothing tells a thread that it sends faster
    /// than the application gets the values handled, so one that reports its
    /// progress should do so no more often than the screen changes.
    ///
    /// # Errors
    ///
    /// The application has ended, and the value is dropped. A thread that works
    /// for the interface can stop then.
    ///
    /// `Ok` says that the value is on its way, not that the handler will run: if
    /// the application ends before the turn, the value is dropped.
    pub fn send(&self, value: T) -> Result<(), ApplicationGone> {
        let address = self.address.as_ref().ok_or(ApplicationGone)?;
        let key = address.key;
        address.poster.post(move |_| deliver(key, value))
    }
}

/// Runs the handler of `key`, on the UI thread.
fn deliver<T: 'static>(key: u64, value: T) {
    let found = RECEIVERS.with_borrow(|all| all.get(&key).and_then(Weak::upgrade));
    // Always there: the handler is released only by what is posted after the
    // values, and with the application, which drops them.
    let Some(receiver) = found.and_then(|any| any.downcast::<Receiver<T>>().ok()) else {
        return;
    };
    // Never borrowed already, as the core does not run a turn inside a turn.
    if let Ok(mut handler) = receiver.handler.try_borrow_mut() {
        handler(value);
    }
}
