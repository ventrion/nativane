//! What a [`NativeHost`] has on every platform, besides what is generated.

use nativane_core::{Part, UsageError};

use crate::signal::{Signal, State};
use crate::ui::computing;
use crate::{Child, NativeHost};

impl<T> From<&Signal<T>> for Signal<T> {
    fn from(signal: &Signal<T>) -> Signal<T> {
        signal.clone()
    }
}

impl<T> From<State<T>> for Signal<T> {
    fn from(state: State<T>) -> Signal<T> {
        Signal::clone(&state)
    }
}

impl<T> From<&State<T>> for Signal<T> {
    fn from(state: &State<T>) -> Signal<T> {
        Signal::clone(state)
    }
}

impl NativeHost {
    /// Has a function tell the parts of the widget in it, such as the bars of a chart,
    /// for an agent that looks at the application. Each has a name of its own, a text for
    /// people and a frame in the host, in logical pixels.
    ///
    /// ```
    /// # use nativane::{Part, Rect};
    /// # fn build(ui: nativane::Ui) {
    /// let rating = ui.state(3);
    /// ui.native_host() // With `.content(&stars)`, from the module of the platform.
    ///     .kind_name("Rating")
    ///     .value(rating.map(|stars| stars.to_string()))
    ///     .on_set_value(move |value| {
    ///         if let Ok(stars @ 1..=5) = value.parse() {
    ///             rating.set(stars);
    ///         }
    ///     })
    ///     .parts(|| {
    ///         let star = |n: i32| Part {
    ///             name: n.to_string(),
    ///             text: format!("{n} stars"),
    ///             frame: Rect { x: f64::from(n - 1) * 28.0, y: 0.0, width: 28.0, height: 26.0 },
    ///         };
    ///         (1..=5).map(star).collect()
    ///     })
    ///     .on_click_part(move |star| rating.set(star.parse().unwrap_or(0)));
    /// # }
    /// ```
    ///
    /// It is asked whenever somebody looks, and only then, so it tells what is there now
    /// and nothing has to be said when that changes. It may read states but not set any. A
    /// second call replaces it.
    #[track_caller]
    pub fn parts(&self, mut parts: impl FnMut() -> Vec<Part> + 'static) -> NativeHost {
        let ui = self.node().ui();
        // It only computes, so the error handler waits for it.
        let parts = move || computing(ui, &mut parts);
        self.node().change("parts", |app, node, _| {
            app.set_parts(node, Some(Box::new(parts)))
        });
        *self
    }

    /// Has the widget in it follow a state or a signal: `show` gets the value and shows
    /// it in the widget, whose properties Nativane does not know.
    ///
    /// ```
    /// # #[derive(Clone)]
    /// # struct Gauge;
    /// # impl Gauge { fn show(&self, _: f64) {} }
    /// # fn build(ui: nativane::Ui, gauge: Gauge) {
    /// let level = ui.state(0.5);
    /// // With `.content(&gauge)`, from the module of the platform.
    /// ui.native_host().follow(level, move |level| gauge.show(*level));
    /// # }
    /// ```
    ///
    /// It never runs inside this call: first after the function or handler that makes it,
    /// in the turn that shows the interface or the change. Then it runs after each handler
    /// that has changed the signal, once, with the value of that moment.
    ///
    /// `show` may do whatever a handler may. Nothing but the signal is followed, so
    /// [`combine`](Signal::combine) several, or call this for each: a second call adds a
    /// function and replaces none.
    ///
    /// It ends with the node. Until then it also runs while the host is hidden, is in no
    /// window or has no widget.
    #[track_caller]
    pub fn follow<T: 'static>(
        &self,
        signal: impl Into<Signal<T>>,
        mut show: impl FnMut(&T) + 'static,
    ) -> NativeHost {
        let node = self.node();
        let signal = signal.into();
        let id = signal.signal_id();
        if id.is_none() && node.ui().application().is_none() {
            // The signal was refused for the same reason, and reported.
            return *self;
        }
        node.change("follow", |app, node_id, _| {
            if id.is_some() && signal.ui() != node.ui() {
                return Err(UsageError::OtherApplication);
            }
            // The effect holds the signal, and what it depends on with it.
            let run = move |_: &_| {
                if let Some(value) = signal.last() {
                    show(&value);
                }
            };
            app.create_effect(node_id, id.as_slice(), run).map(drop)
        });
        *self
    }
}
