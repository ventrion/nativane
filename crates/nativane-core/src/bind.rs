//! Properties that follow signals: section 4 of the architecture document.

use std::cell::Cell;
use std::rc::Rc;

use crate::{Application, EffectId, NodeId, PropertyId, SignalId, UsageError, Value};

impl Application {
    /// Makes a property follow signals: `value` computes it from `deps`, at
    /// once and again in each settle step after one of them has changed. It
    /// may do whatever a handler may.
    ///
    /// After every turn that settles, the property has the value of its
    /// binding. So `value` also runs after the user has edited the property,
    /// and an edit that the application does not take over into its signal is
    /// undone.
    ///
    /// A property has one binding at most. [`set`](Self::set) and another
    /// `bind` for it end the present one, and so does the end of the node.
    ///
    /// `None` leaves the property as it is. A value that the property does not
    /// allow is an error now and does the same later, so the host checks its
    /// values with [`PropertyId::check`] and reports them itself.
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
        if let Some(value) = value(self) {
            self.change(|tree| tree.set(node, property, value))?;
        }
        // Known only once the effect exists, which does not run before that.
        let this: Rc<Cell<Option<EffectId>>> = Rc::default();
        let own = Rc::clone(&this);
        let run = move |app: &Application| {
            let value = value(app);
            // `value` may have ended this binding.
            let is_current = app.inner.tree.borrow().binding(node, property) == own.get();
            if let Some(value) = value.filter(|_| is_current) {
                // Invalid values are the host's to report, as documented.
                let _ = app.change(|tree| tree.set(node, property, value));
            }
        };
        let effect = self.add_effect(node, deps, Some(seen), run)?;
        this.set(Some(effect));
        let old = inner.tree.borrow_mut().bind(node, property, Some(effect));
        self.end_binding(old);
        Ok(())
    }

    /// Releases the effect of a binding that the tree has let go of.
    pub(crate) fn end_binding(&self, effect: Option<EffectId>) {
        if let Some(effect) = effect {
            // Cannot fail, only the tree had the handle.
            let _ = self.release_effect(effect);
        }
    }
}
