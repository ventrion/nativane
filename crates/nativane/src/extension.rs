//! What the binding of an extension is made with: a library of its own that makes a
//! widget, whose handle is one of its own type and is used like those of Nativane.
//!
//! `nativane-bindgen` writes such a binding from the description of the extension, so an
//! application needs nothing of this module. It looks like this, with a trait for the
//! functions of the library, of which `Control` is an implementation:
//!
//! ```
//! # use nativane::extension::Extension;
//! # use nativane::{IntoProperty, Ui};
//! # struct Control;
//! # impl Control {
//! #     fn new() -> Result<Control, String> { Ok(Control) }
//! #     fn widget(&self) {}
//! #     fn set_level(&self, _: f64) -> Result<(), String> { Ok(()) }
//! #     fn on_empty(&self, _: impl Fn(()) + 'static) -> Result<(), String> { Ok(()) }
//! #     fn refill(&self) -> Result<(), String> { Ok(()) }
//! # }
//! nativane::extension! {
//!     /// Shows how much there is.
//!     pub struct Gauge(Control);
//! }
//!
//! #[track_caller]
//! pub fn gauge(ui: Ui) -> Gauge {
//!     Gauge(Extension::new(ui, "Gauge", Control::new, Control::widget))
//! }
//!
//! impl Gauge {
//!     #[track_caller]
//!     pub fn level(&self, level: impl IntoProperty<f64>) -> Gauge {
//!         self.0.set("level", level, Control::set_level);
//!         *self
//!     }
//!
//!     #[track_caller]
//!     pub fn on_empty(&self, mut handler: impl FnMut() + 'static) -> Gauge {
//!         self.0.on("on_empty", move |()| handler(), |control, send| control.on_empty(send));
//!         *self
//!     }
//!
//!     #[track_caller]
//!     pub fn refill(&self) -> Gauge {
//!         self.0.call("refill", Control::refill);
//!         *self
//!     }
//! }
//! # fn build(ui: Ui) {
//! ui.window().child(gauge(ui).level(0.5).width(200));
//! # }
//! ```

use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind};
use std::rc::{Rc, Weak};

use nativane_core::{
    Application, Capability, EffectId, EventKind, InvalidValue, NodeId, Part, PropertyId,
    UsageError, Value, WidgetKind,
};

use crate::error::Call;
pub use crate::node::Node;
pub use crate::property::{FromValue, Property};
use crate::property::{IntoProperty, Source};
use crate::sender::Sender;
use crate::signal::Signal;
use crate::ui::{Function, Ui, computing, following, instances};
use crate::{Child, NativeHost};

/// A widget of the platform, as the module for each platform shows it in a
/// [`NativeHost`]. `()` is that of a stand-in in a test, which shows nothing.
pub trait Widget {
    #[doc(hidden)]
    fn attach(&self, app: &Application, host: NodeId) -> Result<(), UsageError>;
}

impl Widget for () {
    fn attach(&self, _: &Application, _: NodeId) -> Result<(), UsageError> {
        Ok(())
    }
}

/// What a library has done with a value of a property that it has understood. A function
/// that returns nothing has taken it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Given {
    /// The widget has the value now.
    Taken,
    /// The widget keeps what it shows, the other value that its last event for this
    /// property has told.
    Kept,
}

impl From<()> for Given {
    fn from((): ()) -> Given {
        Given::Taken
    }
}

/// The node of an extension, and with it the instance `I` of its library, which is
/// dropped when the node ends, whatever ends that. The handle that
/// [`extension!`](crate::extension!) makes has it as its field.
///
/// The methods report an error with the name that they are given and the line of the
/// application, as long as whatever calls them has `#[track_caller]`.
pub struct Extension<I>(NativeHost, PhantomData<fn() -> I>);

impl<I> Clone for Extension<I> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I> Copy for Extension<I> {}

impl<I> PartialEq for Extension<I> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<I> Eq for Extension<I> {}

impl<I> fmt::Debug for Extension<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<I> Child for Extension<I> {
    fn node(&self) -> &Node {
        self.0.node()
    }
}

/// An instance with what the binding keeps for it. An effect of the node owns it.
struct Held<I> {
    ui: Ui,
    node: NodeId,
    /// The call that has made it, for what is wrong later without the application.
    made: Call,
    /// The property that is the value for an agent.
    value: Cell<Option<&'static str>>,
    properties: RefCell<HashMap<&'static str, Rc<Tracked>>>,
    /// The [`Slot`] of each event that the library tells of.
    slots: RefCell<HashMap<&'static str, Rc<dyn Any>>>,
    instance: I,
}

impl<I> Drop for Held<I> {
    fn drop(&mut self) {
        instances(self.ui).borrow_mut().remove(&self.node);
    }
}

thread_local! {
    /// The instances whose nodes have ended within an internal event.
    static ENDED: RefCell<Vec<Rc<dyn Any>>> = const { RefCell::new(Vec::new()) };
}

/// Keeps an instance while the library has called an internal event, whatever ends its node
/// meanwhile: the library goes on with it after that.
struct Kept {
    ui: Ui,
    held: Option<Rc<dyn Any>>,
}

impl Drop for Kept {
    /// The function returns to the library next, so the instance is freed later, if this is
    /// the last one that has it: by a turn, or by the end of the application.
    fn drop(&mut self) {
        let last = self.held.take().filter(|held| Rc::strong_count(held) == 1);
        let Some(held) = last else {
            return;
        };
        // Fails only while the thread ends.
        let _ = ENDED.try_with(|all| {
            // Borrowed until this is posted, as the callback is dropped at once if the
            // application has ended, which is too early. Then the next extension that is made
            // on this thread frees it, or the end of the thread.
            let mut all = all.borrow_mut();
            all.push(held);
            if let Some(app) = self.ui.application() {
                let free = FreeEnded;
                let _ = app.poster().post(move |_| drop(free));
            }
        });
    }
}

/// Frees these instances when it is dropped, so also with a callback that never ran.
struct FreeEnded;

impl Drop for FreeEnded {
    fn drop(&mut self) {
        let ended = ENDED.try_with(|all| {
            let all = all.try_borrow_mut();
            all.map(|mut all| std::mem::take(&mut *all))
        });
        // Nothing is borrowed while the libraries end them.
        drop(ended);
    }
}

/// What is known of a property.
#[derive(Default)]
struct Tracked {
    /// How many events wait that tell of a change of it.
    queued: Cell<usize>,
    /// What the last event said that the widget has, until it is given something else.
    has: RefCell<Option<Box<dyn Any>>>,
    follower: RefCell<Option<Follower>>,
    /// Gives a value that waits for the last event.
    waits: RefCell<Option<Rc<dyn Fn()>>>,
    /// Whether the handler of such an event runs.
    is_handled: Cell<bool>,
}

/// With what a property follows a signal.
struct Follower {
    effect: EffectId,
    /// Gives the widget the value of the signal, unless it has it.
    show: Rc<dyn Fn()>,
    /// The effect that has shown it once more after the last event.
    again: Option<EffectId>,
}

impl Follower {
    fn release(self, app: &Application) {
        for effect in self.again.into_iter().chain([self.effect]) {
            // Cannot fail, the node has them.
            let _ = app.release_effect(effect);
        }
    }
}

type Handler<T> = Rc<RefCell<dyn FnMut(T)>>;

/// The handler of an event. The library is given a function once, which finds it here.
struct Slot<T> {
    handler: RefCell<Option<Handler<T>>>,
    /// Run before and after the handler, for an event that tells of a property.
    around: OnceCell<(Before<T>, After)>,
    /// Has the library learn that an event was handled, if it is to.
    heard: OnceCell<Sender<()>>,
}

type Before<T> = Box<dyn Fn(&T)>;
type After = Box<dyn Fn()>;

impl<T> Slot<T> {
    fn run(&self, value: T) {
        let around = self.around.get();
        if let Some((before, _)) = around {
            before(&value);
        }
        // Not borrowed while it runs, as it may set another one.
        let handler = self.handler.borrow().clone();
        // What a panic of the handler leaves behind is put right before it goes on.
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            // Never borrowed already, as the core does not run a turn inside a turn.
            if let Some(handler) = handler
                && let Ok(mut handler) = handler.try_borrow_mut()
            {
                handler(value);
            }
        }));
        let compared = catch_unwind(AssertUnwindSafe(|| {
            if let Some((_, after)) = around {
                after();
            }
        }));
        // The turn settles all that the handler and the comparison have caused, however
        // many rounds that takes, and what is posted in it has the next one.
        if let Some(heard) = self.heard.get() {
            // Fails only once the application has ended.
            let _ = heard.send(());
        }
        if let Err(panic) = outcome.and(compared) {
            resume_unwind(panic);
        }
    }
}

/// Whether the node is still there.
fn has_node(ui: Ui, node: NodeId) -> bool {
    let app = ui.application();
    app.is_some_and(|app| app.kind(node).is_ok())
}

/// The value for an agent. A number is written as in the other languages.
fn text_of<T: Display + 'static>(value: &T) -> String {
    match (value as &dyn Any).downcast_ref::<f64>() {
        Some(&number) => digits(number),
        None => value.to_string(),
    }
}

/// As `%.15g` of C, and with more digits, up to 17, if those do not give the number back.
fn digits(number: f64) -> String {
    if number.is_nan() {
        return "nan".to_owned();
    }
    let mut text = general(number, 15);
    for precision in 16..=17 {
        if text.parse() == Ok(number) {
            break;
        }
        text = general(number, precision);
    }
    text
}

/// `%.*g` of C.
fn general(number: f64, precision: i32) -> String {
    let trimmed = |text: &str| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text.to_owned(),
    };
    let decimals = usize::try_from(precision - 1).unwrap_or_default();
    let scientific = format!("{number:.decimals$e}");
    // Infinity has no exponent.
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if exponent < -4 || exponent >= precision {
        let sign = if exponent < 0 { '-' } else { '+' };
        let exponent = exponent.unsigned_abs();
        format!("{}e{sign}{exponent:02}", trimmed(mantissa))
    } else {
        let decimals = usize::try_from(precision - 1 - exponent).unwrap_or_default();
        trimmed(&format!("{number:.decimals$}"))
    }
}

/// Reports what the application does wrong with something of the extension that is no
/// property, event or call of a node, as with the pen of a drawing.
pub fn report(
    ui: Ui,
    receiver: &'static str,
    method: &'static str,
    location: &'static Location<'static>,
    error: impl Display,
) {
    let call = Call {
        receiver,
        method,
        location,
    };
    ui.report(call.error(wrong(error)));
}

/// A function of the application that computes something from the value of a signal, such as
/// a drawing, at times that the extension chooses.
///
/// What holds for [`Signal::map`] holds for it: it is an error if it reads another state or
/// signal, at the line that has made this, or sets a state.
pub struct Computed<T> {
    signal: Signal<T>,
    function: Rc<Function>,
    /// The value that it was run with last.
    seen: RefCell<Option<Rc<T>>>,
}

impl<T: 'static> Computed<T> {
    /// One that errors know as the method of `kind`, called by the application.
    #[track_caller]
    pub fn new(kind: &'static str, method: &'static str, signal: Signal<T>) -> Computed<T> {
        let inputs = signal.signal_id().into_iter().collect();
        Computed {
            function: Function::new(signal.ui().call(kind, method), inputs),
            signal,
            seen: RefCell::default(),
        }
    }

    /// Whether the signal has another value than when this was run last, or it never was.
    pub fn is_outdated(&self) -> bool {
        let now = self.signal.shared();
        let seen = self.seen.borrow();
        seen.as_ref().is_none_or(|seen| !Rc::ptr_eq(seen, &now))
    }

    /// Runs `compute` with the present value.
    pub fn run<R>(&self, compute: impl FnOnce(&T) -> R) -> R {
        let (ui, value) = (self.signal.ui(), self.signal.shared());
        let before = self.seen.replace(Some(Rc::clone(&value)));
        drop(before);
        let run = || following(ui, &self.function, || compute(&value));
        match ui.application() {
            Some(app) => app.compute(run),
            None => run(),
        }
    }
}

fn wrong(error: impl Display) -> UsageError {
    UsageError::Extension(error.to_string())
}

impl<I: 'static> Extension<I> {
    /// Makes the node, which errors and agents know as `kind`, and the instance.
    ///
    /// If there is an error, it is that of `kind` and the method `new`, and the handle can
    /// be used without another one. Without a screen the widget is not asked for.
    #[track_caller]
    pub fn new<W: Widget, E: Display>(
        ui: Ui,
        kind: &'static str,
        new: impl FnOnce() -> Result<I, E>,
        widget: impl FnOnce(&I) -> W,
    ) -> Extension<I> {
        let made = ui.call(kind, "new");
        // Those that no application is left for.
        drop(FreeEnded);
        let make = |app: &Application| {
            let node = app.create(WidgetKind::NativeHost)?;
            let fill = || {
                let held = Rc::new(Held {
                    ui,
                    node,
                    made,
                    value: Cell::default(),
                    properties: RefCell::default(),
                    slots: RefCell::default(),
                    instance: new().map_err(wrong)?,
                });
                let known: Weak<dyn Any> = Rc::downgrade(&(Rc::clone(&held) as Rc<dyn Any>));
                instances(ui).borrow_mut().insert(node, known);
                if app
                    .backend_info()
                    .capabilities
                    .contains(&Capability::NativeHost)
                {
                    widget(&held.instance).attach(app, node)?;
                }
                app.set(node, PropertyId::KindName, kind)?;
                // Runs once and does nothing. It ends with the node, and the instance with it.
                app.create_effect(node, &[], move |_| {
                    let _ = &held;
                })
            };
            fill().map(|_| node).inspect_err(|_| {
                // Cannot fail, the node is new.
                let _ = app.destroy(node);
            })
        };
        let node = ui.upgrade().and_then(|app| make(&app));
        let node = node.map_err(|error| ui.report(made.error(error))).ok();
        Extension(NativeHost(Node::named(ui, kind, node)), PhantomData)
    }

    /// Makes `property` the value for an agent, and has `enter` do what the user does to
    /// choose another one.
    pub fn value<E: Display>(
        &self,
        property: &'static str,
        enter: impl Fn(&I, &str) -> Result<(), E> + 'static,
    ) -> Extension<I> {
        self.prepare(|app, held| {
            held.value.set(Some(property));
            let weak = Rc::downgrade(held);
            app.set_handler(held.node, EventKind::SetValue, move |event| {
                act(&weak, "enter", event.value.clone(), &enter);
            })
        })
    }

    /// Has the event with the method `method` tell of the changes of `property` that the
    /// widget shows already. While one of them waits for its turn, the widget is not given
    /// the value of a signal, which would be older than what the user sees.
    pub fn edits<T, E>(
        &self,
        property: &'static str,
        method: &'static str,
        tell: impl FnOnce(&I, Box<dyn Fn(T)>) -> Result<(), E>,
    ) -> Extension<I>
    where
        T: Clone + Display + PartialEq + Send + 'static,
        E: Display,
    {
        self.prepare(|app, held| {
            let tracked = held.property(property);
            let counted = Rc::clone(&tracked);
            let slot = held.slot(app, method, |instance, send| {
                tell(
                    instance,
                    Box::new(move |value| {
                        counted.queued.set(counted.queued.get() + 1);
                        send(value);
                    }),
                )
            })?;
            let (weak, after) = (Rc::downgrade(held), Rc::downgrade(held));
            let done = Rc::clone(&tracked);
            let before = move |value: &T| {
                tracked.queued.set(tracked.queued.get().saturating_sub(1));
                tracked.is_handled.set(true);
                let before = tracked.has.replace(Some(Box::new(value.clone())));
                drop(before);
                if let Some(held) = weak.upgrade().filter(|held| held.is_value(property)) {
                    held.show(&text_of(value));
                }
            };
            let after = move || {
                done.is_handled.set(false);
                if let Some(held) = after.upgrade()
                    && done.queued.get() == 0
                    && let Err(error) = held.compare(&done)
                {
                    held.ui.report(held.made.error(error));
                }
            };
            // Given once, by the function that makes the handle.
            let _ = slot.around.set((Box::new(before), Box::new(after)));
            Ok(())
        })
    }

    /// Has the library learn, by `heard` with the name `name`, when the application has
    /// handled an event of the method `method`: once for each, in their order, in the turn
    /// after that of the handler. So all that the handler has caused is done, and the widget
    /// has the value of a signal that says something else than the event. It does not learn
    /// of it once the node has ended.
    pub fn heard<T: Send + 'static, E: Display, F: Display>(
        &self,
        method: &'static str,
        tell: impl FnOnce(&I, Box<dyn Fn(T)>) -> Result<(), E>,
        name: &'static str,
        heard: impl Fn(&I) -> Result<(), F> + 'static,
    ) -> Extension<I> {
        self.prepare(|app, held| {
            let slot = held.slot(app, method, tell)?;
            let weak = Rc::downgrade(held);
            let sender = Sender::open(app, move |()| {
                let held = weak.upgrade();
                // An internal event keeps an instance for longer than its node.
                let Some(held) = held.filter(|held| held.has_node()) else {
                    return;
                };
                if let Err(error) = heard(&held.instance) {
                    let call = Call {
                        method: name,
                        ..held.made
                    };
                    held.ui.report(call.error(wrong(error)));
                }
            })?;
            // Given once, by the function that makes the handle.
            let _ = slot.heard.set(sender);
            Ok(())
        })
    }

    /// Has an agent know the parts of the widget, and click them.
    pub fn parts<E: Display>(
        &self,
        parts: impl Fn(&I) -> Vec<Part> + 'static,
        click: impl Fn(&I, &str) -> Result<(), E> + 'static,
    ) -> Extension<I> {
        self.prepare(|app, held| {
            let weak = Rc::downgrade(held);
            let all = move || weak.upgrade().map(|held| parts(&held.instance));
            app.set_parts(held.node, Some(Box::new(move || all().unwrap_or_default())))?;
            let weak = Rc::downgrade(held);
            app.set_handler(held.node, EventKind::ClickPart, move |event| {
                act(&weak, "click_part", event.value.clone(), &click);
            })
        })
    }

    /// Sets a property to a value at once, or has it follow a signal, in place of what it
    /// was given before. While an event waits that tells of a change of it, a value waits too,
    /// and is dropped if the handler of an older one has given it.
    ///
    /// After a value for which the widget keeps what it shows, an agent reads what it did
    /// before.
    #[track_caller]
    pub fn set<T, G, E>(
        &self,
        property: &'static str,
        value: impl IntoProperty<T>,
        set: impl Fn(&I, T) -> Result<G, E> + 'static,
    ) where
        T: FromValue + Display + PartialEq + 'static,
        G: Into<Given>,
        E: Display,
    {
        let value = value.into_property();
        let ui = self.0.node().ui();
        if let Source::Signal(signal) = &value.0
            && signal.id.is_none()
            && ui.application().is_none()
        {
            // The signal was refused for the same reason, and reported.
            return;
        }
        self.0.node().change(property, |app, id, call| {
            let held = Held::<I>::of(app, ui, id)?;
            let tracked = held.property(property);
            // Gives the widget what `read` returns now.
            let show = |read: Box<dyn FnMut() -> Option<Result<Value, InvalidValue>>>| {
                let (weak, tracked) = (Rc::downgrade(&held), Rc::downgrade(&tracked));
                let read = RefCell::new(read);
                move |set: &dyn Fn(&I, T) -> Result<Given, UsageError>| {
                    let (Some(held), Some(tracked)) = (weak.upgrade(), tracked.upgrade()) else {
                        return;
                    };
                    let value = (read.borrow_mut())();
                    let set = |value| held.set(property, &tracked, value, set);
                    let result = value.map(|v| v.map_err(UsageError::from).and_then(set));
                    if let Some(Err(error)) = result {
                        ui.report(call.error(error));
                    }
                }
            };
            let set = move |instance: &I, value| {
                let given = set(instance, value).map_err(wrong)?;
                Ok(given.into())
            };
            let follower = match value.0 {
                Source::Value(value) if tracked.queued.get() > 0 && !tracked.is_handled.get() => {
                    let value = value?;
                    let (weak, kept) = (Rc::downgrade(&held), Rc::downgrade(&tracked));
                    let waits = move || {
                        let (Some(held), Some(tracked)) = (weak.upgrade(), kept.upgrade()) else {
                            return;
                        };
                        // One that the library refuses changes nothing, so the signal is
                        // still followed.
                        match held.set(property, &tracked, value.clone(), &set) {
                            Ok(()) => held.end(&tracked),
                            Err(error) => ui.report(call.error(error)),
                        }
                    };
                    let before = tracked.waits.replace(Some(Rc::new(waits)));
                    drop(before);
                    return Ok(());
                }
                // Also while a handler runs with events waiting: what it says of an edit, the
                // next edit makes out of date, so it is dropped.
                Source::Value(value) => {
                    held.set(property, &tracked, value?, &set)?;
                    None
                }
                Source::Signal(signal) => {
                    if signal.id.is_some() && signal.ui != ui {
                        return Err(UsageError::OtherApplication);
                    }
                    let show = show(signal.read);
                    let show = Rc::new(move || show(&set));
                    let run = Rc::clone(&show);
                    let effect = app.create_effect(id, signal.id.as_slice(), move |_| run())?;
                    Some(Follower {
                        effect,
                        show,
                        again: None,
                    })
                }
            };
            held.end(&tracked);
            tracked.follower.replace(follower);
            Ok(())
        });
    }

    /// Sets the handler of an event, in place of the one before. It runs in the turn after
    /// the event. `tell` gives the library a function for the event, and is called once.
    #[track_caller]
    pub fn on<T: Send + 'static, E: Display>(
        &self,
        method: &'static str,
        handler: impl FnMut(T) + 'static,
        tell: impl FnOnce(&I, Box<dyn Fn(T)>) -> Result<(), E>,
    ) {
        self.0.node().change(method, |app, id, _| {
            let held = Held::<I>::of(app, self.0.node().ui(), id)?;
            let slot = held.slot(app, method, tell)?;
            let before = slot.handler.replace(Some(Rc::new(RefCell::new(handler))));
            drop(before);
            Ok(())
        });
    }

    /// Sets the function for an event that only the package of the extension hears, such as
    /// that for the next picture. It runs at once, within the library, which waits for it, so
    /// the function may call the library again. It only computes: what it sets is an error,
    /// and its errors are told of in the next turn. If the node ends within it, the instance
    /// is dropped after it has returned to the library.
    #[track_caller]
    pub fn hear<T: 'static, E: Display>(
        &self,
        method: &'static str,
        handler: impl FnMut(T) + 'static,
        tell: impl FnOnce(&I, Box<dyn Fn(T)>) -> Result<(), E>,
    ) {
        self.0.node().change(method, |app, id, _| {
            let ui = self.0.node().ui();
            let held = Held::<I>::of(app, ui, id)?;
            let handler = RefCell::new(handler);
            let weak = Rc::downgrade(&held);
            let run = move |value| {
                // Until everything else here is done, also after a panic.
                let _kept = Kept {
                    ui,
                    held: weak.upgrade().map(|held| held as Rc<dyn Any>),
                };
                // Never within itself, whatever the library does, nor once the node has ended.
                if let Some(app) = ui.application()
                    && app.kind(id).is_ok()
                    && let Ok(mut handler) = handler.try_borrow_mut()
                {
                    let compute = || app.compute(|| computing(ui, || handler(value)));
                    // The platform has called the library, whose state a panic that goes
                    // through it would leave half done, and which may end the process. It
                    // goes on as one in a posted callback does.
                    if let Err(panic) = catch_unwind(AssertUnwindSafe(compute)) {
                        // Fails only once the application has ended.
                        let _ = app.poster().post(move |_| resume_unwind(panic));
                    }
                }
            };
            tell(&held.instance, Box::new(run)).map_err(wrong)
        });
    }

    /// Calls the library at once.
    #[track_caller]
    pub fn call<E: Display>(&self, method: &'static str, call: impl FnOnce(&I) -> Result<(), E>) {
        self.0.node().change(method, |app, id, _| {
            let held = Held::<I>::of(app, self.0.node().ui(), id)?;
            call(&held.instance).map_err(wrong)
        });
    }

    /// Calls the library at once, for what it returns, which is the default after an error.
    #[track_caller]
    pub fn ask<R: Default, E: Display>(
        &self,
        method: &'static str,
        call: impl FnOnce(&I) -> Result<R, E>,
    ) -> R {
        let mut result = R::default();
        self.0.node().change(method, |app, id, _| {
            let held = Held::<I>::of(app, self.0.node().ui(), id)?;
            result = call(&held.instance).map_err(wrong)?;
            Ok(())
        });
        result
    }

    /// The host that the widget is in, for the methods of [`extension!`](crate::extension!).
    #[doc(hidden)]
    pub fn host(&self) -> NativeHost {
        self.0
    }

    /// Does something with the instance while the handle is made. An error is one of that.
    fn prepare(
        &self,
        prepare: impl FnOnce(&Application, &Rc<Held<I>>) -> Result<(), UsageError>,
    ) -> Extension<I> {
        let ui = self.0.node().ui();
        // Without both, making it has failed and was reported.
        if let (Some(app), Some(id)) = (ui.application(), self.0.node_id())
            && let Ok(held) = Held::<I>::of(&app, ui, id)
            && let Err(error) = prepare(&app, &held)
        {
            ui.report(held.made.error(error));
        }
        *self
    }
}

/// What an agent does, which the library does as if it were the user.
fn act<I: 'static, E: Display>(
    held: &Weak<Held<I>>,
    method: &'static str,
    value: Option<Value>,
    act: &impl Fn(&I, &str) -> Result<(), E>,
) {
    if let (Some(held), Some(text)) = (held.upgrade(), value.and_then(String::from_value))
        && let Err(error) = act(&held.instance, &text)
    {
        let call = Call {
            method,
            ..held.made
        };
        held.ui.report(call.error(wrong(error)));
    }
}

impl<I: 'static> Held<I> {
    /// The instance of a node.
    fn of(app: &Application, ui: Ui, id: NodeId) -> Result<Rc<Held<I>>, UsageError> {
        // Tells of a node that was destroyed.
        app.kind(id)?;
        let known = instances(ui).borrow().get(&id).and_then(Weak::upgrade);
        let held = known.and_then(|any| any.downcast().ok());
        // Always there: it ends with the node.
        held.ok_or(UsageError::StaleNode(id))
    }

    fn has_node(&self) -> bool {
        let app = self.ui.application();
        app.is_some_and(|app| app.kind(self.node).is_ok())
    }

    fn property(&self, name: &'static str) -> Rc<Tracked> {
        Rc::clone(self.properties.borrow_mut().entry(name).or_default())
    }

    fn is_value(&self, property: &str) -> bool {
        self.value.get() == Some(property)
    }

    fn set<T: FromValue + Display + PartialEq + 'static>(
        &self,
        property: &'static str,
        tracked: &Tracked,
        value: Value,
        set: &dyn Fn(&I, T) -> Result<Given, UsageError>,
    ) -> Result<(), UsageError> {
        if tracked.queued.get() > 0 {
            // The widget has something newer, and the last event of it compares.
            return Ok(());
        }
        // Always of the type, which `IntoProperty` has.
        let Some(value) = T::from_value(value) else {
            return Ok(());
        };
        let has = tracked.has.borrow();
        if has.as_ref().and_then(|has| has.downcast_ref()) == Some(&value) {
            return Ok(());
        }
        drop(has);
        let text = self.is_value(property).then(|| text_of(&value));
        if set(&self.instance, value)? == Given::Kept {
            // It has what the last event said, and an agent reads that already.
            return Ok(());
        }
        let has = tracked.has.take();
        drop(has);
        text.into_iter().for_each(|text| self.show(&text));
        Ok(())
    }

    /// Takes away what a property follows or waits for.
    fn end(&self, tracked: &Tracked) {
        let waits = tracked.waits.take();
        drop(waits);
        let follower = tracked.follower.take();
        if let Some(app) = self.ui.application() {
            follower.into_iter().for_each(|one| one.release(&app));
        }
    }

    /// Has a property that follows a signal look at it again, after all that the handler of
    /// the last event has caused: the signal may say something else than the widget.
    fn compare(&self, tracked: &Tracked) -> Result<(), UsageError> {
        let app = self.ui.upgrade()?;
        let waits = tracked.waits.take();
        if let Some(give) = waits {
            give();
        }
        let mut follower = tracked.follower.borrow_mut();
        let Some(follower) = &mut *follower else {
            return Ok(());
        };
        let show = Rc::clone(&follower.show);
        // Runs in the next settle step, after the effects that are there already.
        let again = app.create_effect(self.node, &[], move |_| show())?;
        // Cannot fail, the node has it.
        let before = follower.again.replace(again);
        before.map_or(Ok(()), |before| app.release_effect(before))
    }

    /// Tells an agent the value that the widget has.
    fn show(&self, text: &str) {
        if let Some(app) = self.ui.application() {
            // Cannot fail, the node has it.
            let _ = app.set(self.node, PropertyId::HostedValue, text);
        }
    }

    /// The slot of an event. If it is new, `tell` gives the library a function for it.
    fn slot<T: Send + 'static, E: Display>(
        &self,
        app: &Application,
        method: &'static str,
        tell: impl FnOnce(&I, Box<dyn Fn(T)>) -> Result<(), E>,
    ) -> Result<Rc<Slot<T>>, UsageError> {
        let known = self.slots.borrow().get(method).cloned();
        if let Some(slot) = known.and_then(|slot| slot.downcast().ok()) {
            return Ok(slot);
        }
        let slot = Rc::new(Slot::<T> {
            handler: RefCell::default(),
            around: OnceCell::new(),
            heard: OnceCell::new(),
        });
        let weak = Rc::downgrade(&slot);
        let (ui, node) = (self.ui, self.node);
        let sender = Sender::open(app, move |value| {
            // An internal event keeps an instance, and with it its slots, for longer than its
            // node.
            if has_node(ui, node)
                && let Some(slot) = weak.upgrade()
            {
                slot.run(value);
            }
        })?;
        let send = move |value| {
            // Fails only once the application has ended.
            let _ = sender.send(value);
        };
        tell(&self.instance, Box::new(send)).map_err(wrong)?;
        self.slots.borrow_mut().insert(method, slot.clone());
        Ok(slot)
    }
}
