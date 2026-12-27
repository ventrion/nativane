//! Properties that follow signals: section 4 of the architecture document.

use std::cell::Cell;
use std::rc::Rc;

use crate::{Application, EffectId, NodeId, PropertyId, SignalId, UsageError, Value};

impl Application {
    /// Makes a property follow signals: `value` computes it from `deps`, at
    /// once and again in each settle step after one of them has changed. It
    /// may do whatever a handler may.
    ///
    /// After every turn that settles, the property has the value that `value`
    /// returns. So `value` also runs after the user has edited the property,
    /// and an edit that the application does not take over into its signal is
    /// undone.
    ///
    /// The property follows until it is given something else, by
    /// [`set`](Self::set) or another `bind`, or its node ends.
    ///
    /// `None` leaves the property as it is. A value that the property does not
    /// allow is an error now and does the same later, so the host checks its
    /// values with [`PropertyId::check`] and reports them itself.
    ///
    /// If `value` panics, the run counts and the property stays as it is, with
    /// what the user entered. The next change of a signal or edit repeats it.
    pub fn bind(
        &self,
        node: NodeId,
        property: PropertyId,
        deps: &[SignalId],
        mut value: impl FnMut(&Application) -> Option<Value> + 'static,
    ) -> Result<(), UsageError> {
        let inner = &self.inner;
        inner.tree.borrow().node(node)?.check_property(property)?;
        let seen = self.bring_up_to_date_all(deps)?;
        let first = value(self);
        // `value` may have destroyed the node or released a signal, and a call
        // that fails changes nothing.
        inner.tree.borrow().node(node)?;
        inner.signals.borrow().check_deps(deps)?;
        if let Some(value) = first {
            self.change(|tree| tree.set(node, property, value))?;
        }
        // Known only once the effect exists, which does not run before that.
        let this: Rc<Cell<Option<EffectId>>> = Rc::default();
        let own = Rc::clone(&this);
        let run = move |app: &Application| {
            let value = value(app);
            // `value` may have given the property something else to follow.
            let is_current = app.inner.tree.borrow().effect_of(node, property) == own.get();
            if let Some(value) = value.filter(|_| is_current) {
                // Invalid values are the host's to report, as documented.
                let _ = app.change(|tree| tree.set(node, property, value));
            }
        };
        let effect = self.add_effect(node, deps, Some(seen), run)?;
        this.set(Some(effect));
        let old = inner.tree.borrow_mut().bind(node, property, Some(effect));
        self.unbind(old);
        Ok(())
    }

    /// Releases the effect of a bound property that the tree has let go of.
    pub(crate) fn unbind(&self, effect: Option<EffectId>) {
        if let Some(effect) = effect {
            // Cannot fail, only the tree had the handle.
            let _ = self.release_effect(effect);
        }
    }
}
