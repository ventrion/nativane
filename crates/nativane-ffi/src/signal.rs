//! Signals and effects. The core orders the updates, and the values are the
//! program's (ADR 0005). As in `by_hand`, the exported functions have the same
//! names.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane_core::{EffectId, SignalId};

use crate::application::{self, App};
use crate::callback::{Callback, RecomputeFn, TaskFn};
use crate::error::{Failure, Outcome};
use crate::generated::status;
use crate::handle;
use crate::node::with_node;

/// A list of signals from the caller, not looked at so far.
#[derive(Clone, Copy)]
pub(crate) struct Signals {
    start: *const u64,
    count: usize,
}

impl Signals {
    /// # Safety
    ///
    /// Until the exported function returns, `start` is NULL or points to `count`
    /// handles that nobody changes.
    pub unsafe fn new(start: *const u64, count: usize) -> Signals {
        Signals { start, count }
    }

    /// The signals, all of which must belong to `app`.
    pub fn read(&self, app: &App) -> Outcome<Vec<SignalId>> {
        let refuse = |message: &str| Err(Failure::new(status::VALUE, message));
        let handles = match self.count {
            0 => return Ok(Vec::new()),
            _ if self.start.is_null() => return refuse("the list of signals is NULL"),
            // No object is larger, so the caller has passed a wrong number.
            count if count > isize::MAX as usize / size_of::<u64>() => {
                return refuse("the list of signals is too long");
            }
            // SAFETY: the caller of `new` has promised `count` handles.
            count => unsafe { std::slice::from_raw_parts(self.start, count) },
        };
        let signals = handles.iter().map(|&signal| {
            let (number, signal) = handle::to_signal(signal)?;
            app.check_owns(number)?;
            Ok(signal)
        });
        signals.collect()
    }
}

fn with_signal<T>(signal: u64, call: impl FnOnce(&App, SignalId) -> Outcome<T>) -> Outcome<T> {
    let (number, signal) = handle::to_signal(signal)?;
    call(&*application::find(number)?, signal)
}

fn with_effect<T>(effect: u64, call: impl FnOnce(&App, EffectId) -> Outcome<T>) -> Outcome<T> {
    let (number, effect) = handle::to_effect(effect)?;
    call(&*application::find(number)?, effect)
}

pub(crate) fn source_new(app: u64) -> Outcome<u64> {
    let app = application::of_handle(app)?;
    handle::from_signal(app.number, app.core.create_source()?)
}

pub(crate) fn source_changed(source: u64) -> Outcome<()> {
    with_signal(source, |app, source| Ok(app.core.source_changed(source)?))
}

pub(crate) fn derived_new(
    app: u64,
    signals: Signals,
    recompute: Callback<RecomputeFn>,
) -> Outcome<u64> {
    let app = application::of_handle(app)?;
    let signals = signals.read(&app)?;
    recompute.check("recompute")?;
    // While the signal is made, a failure is that of the call. Later the signal
    // keeps the value that it has, and the application is told.
    let is_made = Rc::new(Cell::new(false));
    let first_failure = Rc::new(RefCell::new(None));
    let recompute = {
        let (is_made, first_failure) = (Rc::clone(&is_made), Rc::clone(&first_failure));
        move |_: &_| {
            // SAFETY: a function of this type takes only its user data.
            let changed = recompute.ask(|function, data| unsafe { function(data) });
            match changed {
                Some(Ok(changed)) => changed != 0,
                Some(Err(failure)) if is_made.get() => {
                    recompute.tell(failure);
                    false
                }
                Some(Err(failure)) => {
                    first_failure.replace(Some(failure));
                    false
                }
                // Refused above.
                None => false,
            }
        }
    };
    let signal = app.core.create_derived(&signals, recompute)?;
    is_made.set(true);
    if let Some(failure) = first_failure.take() {
        app.core.release_signal(signal)?;
        return Err(failure);
    }
    handle::from_signal(app.number, signal)
}

pub(crate) fn signal_refresh(signal: u64) -> Outcome<()> {
    with_signal(signal, |app, signal| Ok(app.core.refresh(signal)?))
}

pub(crate) fn signal_release(signal: u64) -> Outcome<()> {
    with_signal(signal, |app, signal| Ok(app.core.release_signal(signal)?))
}

pub(crate) fn effect_new(node: u64, signals: Signals, run: Callback<TaskFn>) -> Outcome<u64> {
    with_node(node, |app, node| {
        let signals = signals.read(app)?;
        run.check("run")?;
        let effect = app.core.create_effect(node, &signals, move |_| {
            // SAFETY: a function of this type takes only its user data.
            run.call(|function, data| unsafe { function(data) });
        })?;
        handle::from_effect(app.number, effect)
    })
}

pub(crate) fn effect_release(effect: u64) -> Outcome<()> {
    with_effect(effect, |app, effect| Ok(app.core.release_effect(effect)?))
}
