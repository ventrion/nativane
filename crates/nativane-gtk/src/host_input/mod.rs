//! The pointer and keys of a user for the widget in a NativeHost: section 7 of the
//! architecture document. How the events get to GDK is in [`calls`].
//!
//! Each step is handed to GDK alone, and the next one waits until GTK has passed it on and the
//! application has had its turn, as between two events of a user. Before a step GTK is asked
//! what is at the place, and when it comes back out of GDK's queue, once more, in front of
//! every widget of the window: an event that would reach another one goes no further.

mod calls;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::Poll;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gdk, glib, graphene};
use nativane_core::{
    ActionError, HostKey, InputRequest, InputStep, Key, KeyPress, Modifiers, NodeId, PointerButton,
    Rect, clipboard_refused,
};

use crate::backend::{self, Shared};
use crate::dialog::is_behind_modal;
use calls::{Button, Holding, KeyMove, Way, keys_for, modifier};

/// How long GTK may take to pass an event on, to draw the window, or the application for its
/// turns. A handler that takes longer is waited for, as it runs in between.
const PATIENCE: Duration = Duration::from_secs(1);

/// How much of that a single round of the loop counts for at most: nothing can come while a
/// handler runs or the machine has no time for the program. So there are at least 20 rounds,
/// and an event needs a few. In a loop that is never idle, a round takes as long as this.
const ROUND: Duration = Duration::from_millis(50);

/// What the backend keeps for this.
pub(crate) struct HostInput {
    way: Option<Rc<Way>>,
    waiting: RefCell<VecDeque<(NodeId, InputRequest)>>,
    running: RefCell<Option<glib::JoinHandle<()>>>,
    /// Whether that is still at work.
    is_busy: Cell<bool>,
    /// The surface that the pointer was brought to here, until somebody takes it elsewhere.
    inside: glib::WeakRef<gdk::Surface>,
    /// When GTK had a button last that went down.
    pressed: Cell<Option<Instant>>,
}

impl HostInput {
    pub fn new(display: &gdk::Display) -> HostInput {
        HostInput {
            way: Way::find(display).map(Rc::new),
            waiting: RefCell::default(),
            running: RefCell::default(),
            is_busy: Cell::new(false),
            inside: glib::WeakRef::new(),
            pressed: Cell::default(),
        }
    }

    pub fn is_possible(&self) -> bool {
        self.way.is_some()
    }

    /// The application ends. What is pressed is released by the `Drop` of [`Held`].
    pub fn end(&self) {
        if let Some(running) = self.running.take() {
            running.abort();
        }
        self.waiting.take();
    }
}

fn failed(reason: impl Into<String>) -> ActionError {
    ActionError::Failed(reason.into())
}

/// Waits until this is so, but not for ever. Returns whether it is.
async fn until(mut is_so: impl FnMut() -> bool) -> bool {
    let mut left = PATIENCE;
    loop {
        if is_so() {
            return true;
        }
        if left.is_zero() {
            return false;
        }
        let since = Instant::now();
        // The loop handles events, turns and pictures meanwhile. With the priority of a turn, as
        // one above it would keep the turns waiting in a program whose loop is slow, and not
        // longer than a turn waits for a loop that is never idle.
        let after = Duration::from_millis(1);
        let idle = (after, glib::Priority::DEFAULT_IDLE);
        let mut waits: Vec<_> = std::iter::once(idle)
            .chain(backend::instead_of_idle())
            .map(|(after, priority)| glib::timeout_future_with_priority(priority, after))
            .collect();
        std::future::poll_fn(|context| {
            let mut waits = waits.iter_mut();
            match waits.any(|wait| wait.as_mut().poll(context).is_ready()) {
                true => Poll::Ready(()),
                false => Poll::Pending,
            }
        })
        .await;
        left = left_after(left, since.elapsed());
    }
}

/// What is left of the patience after a round that has taken so long.
fn left_after(left: Duration, round: Duration) -> Duration {
    left.saturating_sub(round.min(ROUND))
}

impl Shared {
    /// Carries the request out when those before it are.
    pub fn begin_input(&self, node: NodeId, request: InputRequest) {
        if !self.host_input.is_possible() {
            let reason = "this GTK does not have the functions of libwayland or Xlib that the \
                          input goes through";
            return request.answer(Err(ActionError::NotPossible(reason.into())));
        }
        self.host_input
            .waiting
            .borrow_mut()
            .push_back((node, request));
        if self.host_input.is_busy.replace(true) {
            return;
        }
        let id = self.id;
        let running = glib::spawn_future_local(async move {
            while let Some(shared) = backend::find(id) {
                let next = shared.host_input.waiting.borrow_mut().pop_front();
                let Some((node, request)) = next else {
                    shared.host_input.is_busy.set(false);
                    return;
                };
                let result = give(&shared, node, &request).await;
                // What the widget has made of it is not drawn yet.
                shared.outdate(node);
                request.answer(result);
            }
        });
        self.host_input.running.replace(Some(running));
    }
}

/// The widget in the host, and the window that it is in.
#[derive(Clone)]
struct Target {
    shared: Rc<Shared>,
    way: Rc<Way>,
    node: NodeId,
    content: gtk4::Widget,
    root: gtk4::Widget,
}

/// Where the pointer is to go, in the host, and on the surface of the window.
#[derive(Clone, Copy, Debug)]
struct Spot {
    x: f64,
    y: f64,
    on_surface: (f64, f64),
}

impl Target {
    fn of(shared: &Rc<Shared>, node: NodeId) -> Result<Target, ActionError> {
        let host = shared.widget(node).ok_or(ActionError::StaleNode(node))?;
        let way = shared
            .host_input
            .way
            .clone()
            .ok_or(ActionError::Unsupported)?;
        let content = host.first_child().filter(gtk4::Widget::is_mapped);
        let content = content.ok_or(ActionError::Hidden)?;
        let root = content.root().ok_or(ActionError::Hidden)?.upcast();
        Ok(Target {
            shared: Rc::clone(shared),
            way,
            node,
            content,
            root,
        })
    }

    fn is_there(&self) -> bool {
        let host = self.shared.widget(self.node);
        host.is_some() && self.content.parent() == host && self.content.is_mapped()
    }

    fn surface(&self) -> Option<gdk::Surface> {
        self.content.native()?.surface()
    }

    fn has(&self, widget: &gtk4::Widget) -> bool {
        *widget == self.content || widget.is_ancestor(&self.content)
    }

    fn spot(&self, x: f64, y: f64) -> Option<Spot> {
        let host = self.content.parent()?;
        let native = self.content.native()?;
        let place = graphene::Point::new(x as f32, y as f32);
        let place = host.compute_point(&native, &place)?;
        let (left, top) = native.surface_transform();
        let on_surface = (f64::from(place.x()) + left, f64::from(place.y()) + top);
        Some(Spot { x, y, on_surface })
    }

    /// What GTK finds at this place of the surface.
    fn at(&self, (x, y): (f64, f64)) -> Option<gtk4::Widget> {
        let native = self.content.native()?;
        let (left, top) = native.surface_transform();
        native.pick(x - left, y - top, gtk4::PickFlags::DEFAULT)
    }

    /// Whether the user can do something to the widget at all now.
    fn check_window(&self) -> Result<(), ActionError> {
        let host = self.shared.widget(self.node);
        if host.is_none() || self.content.parent() != host {
            return Err(failed("the widget is no longer in the NativeHost"));
        }
        if !self.content.is_mapped() {
            return Err(ActionError::Hidden);
        }
        if host.is_some_and(|host| !host.is_sensitive()) {
            return Err(ActionError::Disabled);
        }
        if let Some(top) = self.shared.top(self.node) {
            self.shared.check_place(top, false)?;
            // The core has looked before the first step only.
            if let Some(front) = self.shared.front_of(top) {
                return Err(ActionError::Covered(front));
            }
        }
        let window = self.root.downcast_ref::<gtk4::Window>();
        if window.is_some_and(|window| is_behind_modal(window, None)) {
            let reason = "a modal window of the application is in front of the NativeHost";
            return Err(ActionError::Behind(reason.into()));
        }
        Ok(())
    }

    /// Whether the widget is what is at the place. GTK gives a popover the pointer and the
    /// keys, or closes it, wherever the pointer is.
    fn check_place(&self, spot: Spot) -> Result<(), ActionError> {
        self.check_window()?;
        self.check_popovers()?;
        let found = self.at(spot.on_surface);
        if found.as_ref().is_some_and(|found| self.has(found)) {
            return Ok(());
        }
        let Spot { x, y, .. } = spot;
        let is_around = |found: &gtk4::Widget| self.content.is_ancestor(found);
        match found.filter(|found| !is_around(found)) {
            Some(found) => Err(ActionError::Behind(format!(
                "at the place {x},{y} something else is on top of the NativeHost: a {}",
                found.type_().name()
            ))),
            None => Err(failed(format!(
                "at the place {x},{y} the widget takes no input, or it is out of view there"
            ))),
        }
    }

    fn check_popovers(&self) -> Result<(), ActionError> {
        if popovers(&self.root).is_empty() {
            return Ok(());
        }
        let reason = "a popover is open in the window, and has to be closed first; the key Escape \
                      closes one of the widget in the NativeHost";
        Err(ActionError::Behind(reason.into()))
    }

    /// Whether the widget may get a press here, or the beginning of a drag. What it does with
    /// the real pointer then, the person would notice.
    fn check_press(&self, spot: Spot, is_drag: bool) -> Result<(), ActionError> {
        let found = self.at(spot.on_surface);
        let mut around = std::iter::successors(found, |widget| widget.parent());
        if around.any(|widget| widget.is::<gtk4::WindowHandle>()) {
            let reason = "here the widget moves the window or opens its menu (GtkWindowHandle), \
                          for which the real pointer would be taken";
            return Err(ActionError::NotPossible(reason.into()));
        }
        if is_drag && self.drags_out(spot) {
            let reason = "a drag would begin to drag something out of the widget, for which GTK \
                          takes the real pointer";
            return Err(ActionError::NotPossible(reason.into()));
        }
        Ok(())
    }

    /// What has the focus of the window, if it is in the host.
    fn focus(&self) -> Option<gtk4::Widget> {
        let root = self.root.downcast_ref::<gtk4::Window>()?;
        gtk4::prelude::GtkWindowExt::focus(root).filter(|focus| self.has(focus))
    }

    /// Whether GTK would begin to drag something out of the window from here. On X11 it then
    /// takes the real pointer, and on Wayland it waits for a compositor that knows of nothing.
    fn drags_out(&self, spot: Spot) -> bool {
        let found = self.at(spot.on_surface);
        std::iter::successors(found, |widget| widget.parent()).any(|widget| {
            let controllers = widget.observe_controllers();
            let mut all = (0..controllers.n_items()).filter_map(|n| controllers.item(n));
            let text = widget.downcast_ref::<gtk4::Text>();
            let label = widget.downcast_ref::<gtk4::Label>();
            let view = widget.downcast_ref::<gtk4::TextView>();
            // A page drags links, pictures and selected text by itself, and only the engine
            // knows where there is one.
            let page = glib::Type::from_name("WebKitWebViewBase");
            all.any(|controller| controller.is::<gtk4::DragSource>())
                || page.is_some_and(|page| widget.type_().is_a(page))
                || text.is_some_and(|text| text.selection_bounds().is_some())
                || label.is_some_and(|label| label.selection_bounds().is_some())
                || view.is_some_and(|view| view.buffer().has_selection())
        })
    }
}

/// The open popovers in a widget to which GTK gives the pointer and the keys of the window.
fn popovers(widget: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let children = std::iter::successors(widget.first_child(), |child| child.next_sibling());
    let mut found = Vec::new();
    for child in children.filter(gtk4::Widget::is_mapped) {
        found.append(&mut popovers(&child));
        let popover = child.downcast_ref::<gtk4::Popover>();
        if popover.is_some_and(|popover| popover.is_autohide()) {
            found.push(child);
        }
    }
    found
}

/// An event that is on its way through the queue of GDK.
struct Awaited {
    kind: gdk::EventType,
    time: u32,
    /// Whether it only tells GTK once more where the pointer is. No widget hears of it.
    is_again: bool,
    /// Whether the widget is still what it reaches.
    is_allowed: Box<dyn Fn(&gdk::Event) -> bool>,
}

/// Sees every event of the window before the widgets in it.
struct Watch {
    root: gtk4::Widget,
    controllers: RefCell<Vec<(gtk4::Widget, gtk4::EventControllerLegacy)>>,
    awaited: Rc<RefCell<VecDeque<Awaited>>>,
    /// Whether each of those that have come could go on.
    come: Rc<RefCell<Vec<bool>>>,
}

impl Watch {
    fn new(root: &gtk4::Widget) -> Watch {
        let watch = Watch {
            root: root.clone(),
            controllers: RefCell::default(),
            awaited: Rc::default(),
            come: Rc::default(),
        };
        watch.look_at(root);
        watch
    }

    /// Sees what comes to this widget too. The window sees nothing of what GTK gives to a
    /// popover.
    fn look_at(&self, widget: &gtk4::Widget) {
        let controller = gtk4::EventControllerLegacy::new();
        controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let (waits, seen) = (Rc::clone(&self.awaited), Rc::clone(&self.come));
        controller.connect_event(move |_, event| {
            let (kind, time) = (event.event_type(), event.time());
            let is_it = |next: &Awaited| (next.kind, next.time) == (kind, time);
            let next = {
                let mut waits = waits.borrow_mut();
                let is_next = waits.front().is_some_and(is_it);
                is_next.then(|| waits.pop_front()).flatten()
            };
            let Some(next) = next else {
                // After a layout, GTK tells where the real pointer is on X11.
                let is_made_up = kind == gdk::EventType::MotionNotify && time == 0;
                return match is_made_up {
                    true => glib::Propagation::Stop,
                    false => glib::Propagation::Proceed,
                };
            };
            if next.is_again {
                return glib::Propagation::Stop;
            }
            let is_allowed = (next.is_allowed)(event);
            seen.borrow_mut().push(is_allowed);
            match is_allowed {
                true => glib::Propagation::Proceed,
                false => glib::Propagation::Stop,
            }
        });
        widget.add_controller(controller.clone());
        let mut controllers = self.controllers.borrow_mut();
        controllers.push((widget.clone(), controller));
    }

    fn expect(
        &self,
        kind: gdk::EventType,
        time: u32,
        is_allowed: impl Fn(&gdk::Event) -> bool + 'static,
    ) {
        self.awaited.borrow_mut().push_back(Awaited {
            kind,
            time,
            is_again: false,
            is_allowed: Box::new(is_allowed),
        });
    }

    /// The pointer comes to where it is already, before what is expected next.
    fn expect_again(&self, time: u32) {
        self.awaited.borrow_mut().push_back(Awaited {
            kind: gdk::EventType::MotionNotify,
            time,
            is_again: true,
            is_allowed: Box::new(|_| true),
        });
    }

    /// Waits for all that is expected, and then for the turns that it has asked for. Returns
    /// whether each could go on, and nothing of those that have not come.
    async fn arrived(&self, request: &InputRequest) -> Vec<bool> {
        until(|| {
            self.awaited.borrow().is_empty()
                || !self.root.is_mapped()
                // A popover that has opened meanwhile gets the rest, and the window does not.
                || !glib::MainContext::default().pending() && !popovers(&self.root).is_empty()
        })
        .await;
        self.awaited.borrow_mut().clear();
        // An application that always has more to do is not waited for.
        until(|| !request.is_turn_wanted()).await;
        self.come.take()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for (widget, controller) in self.controllers.take() {
            widget.remove_controller(&controller);
        }
    }
}

/// What is done where the pointer is.
#[derive(Clone, Copy)]
enum Act {
    Press(Button),
    /// One notch, down or up.
    Wheel(bool),
}

/// What is held here, in the eyes of this program. Dropping it lets go of everything.
struct Held {
    target: Target,
    display: gdk::Display,
    surface: gdk::Surface,
    place: (f64, f64),
    button: Option<Button>,
    modifiers: u32,
    /// On Wayland, what had the keyboard before, if the window had not.
    keyboard: Option<Option<gdk::Surface>>,
}

impl Held {
    fn holding(&self) -> Holding {
        Holding {
            button: self.button,
            modifiers: self.modifiers,
        }
    }

    /// Moves the pointer. Returns the time of the event.
    fn move_to(&mut self, place: (f64, f64)) -> Option<u32> {
        self.place = place;
        self.point(None).map(|(moved, _)| moved)
    }

    /// Does this where the pointer was moved to. Returns the times of the event that brings
    /// the pointer there once more, and of this one.
    fn act(&mut self, act: Act) -> Option<(u32, u32)> {
        let (moved, acted) = self.point(Some(act))?;
        if let Act::Press(button) = act {
            self.button = Some(button);
        }
        Some((moved, acted?))
    }

    /// Brings the pointer to its place, and does something there.
    ///
    /// GTK gives a press and the wheel to what it has seen under the pointer last, and to
    /// nobody if that has left the window. Since the movement here, the person may have moved
    /// the real pointer, another window may have come under it, or GTK may have asked where it
    /// is, as it does after a layout. So both go in together, and nothing comes between.
    fn point(&mut self, act: Option<Act>) -> Option<(u32, Option<u32>)> {
        let inside = &self.target.shared.host_input.inside;
        let last = inside.upgrade().filter(|last| !last.is_destroyed());
        let other = last.as_ref().filter(|last| **last != self.surface);
        let place = self.place;
        let times = match &*self.target.way {
            Way::Wayland(way) => {
                let device = self.display.default_seat()?.pointer()?;
                if device.surface_at_position().0.as_ref() != Some(&self.surface) {
                    if let Some(other) = other {
                        way.leave(other);
                    }
                    way.enter(&self.surface, place.0, place.1);
                }
                let moved = way.motion(&self.display, place.0, place.1)?;
                let acted = act.map(|act| match act {
                    Act::Press(button) => way.button(&self.display, button, true),
                    Act::Wheel(is_down) => way.wheel(&self.display, is_down),
                });
                (moved, acted.flatten())
            }
            Way::X11(way) => {
                // In front of the queue, so the first one comes last.
                let acted = match act {
                    Some(Act::Press(button)) => {
                        way.button(&self.surface, place, button, true, self.holding())
                    }
                    Some(Act::Wheel(is_down)) => way.wheel(&self.surface, place, is_down),
                    None => {
                        // GDK drops a movement if the next event is one as well, such as of the
                        // real pointer. This one changes nothing.
                        way.cross(&self.surface, place, true);
                        None
                    }
                };
                let moved = way.motion(&self.surface, place, self.holding())?;
                if self.button.is_none() {
                    way.cross(&self.surface, place, true);
                    if let Some(other) = other {
                        way.cross(other, (0.0, 0.0), false);
                    }
                }
                (moved, acted)
            }
        };
        inside.set(Some(&self.surface));
        Some(times)
    }

    fn release(&mut self) -> Option<u32> {
        let button = self.button?;
        let time = match &*self.target.way {
            Way::Wayland(way) => way.button(&self.display, button, false),
            Way::X11(way) => way.button(&self.surface, self.place, button, false, self.holding()),
        };
        self.button = None;
        time
    }

    /// Modifiers for the pointer, without an event of a key: that would go to what has the
    /// focus.
    fn hold(&mut self, modifiers: u32) {
        self.modifiers = modifiers;
        if modifiers != 0
            && let Way::Wayland(way) = &*self.target.way
        {
            let (_, locked, layout) = self.real_modifiers();
            way.modifiers(&self.display, modifiers, locked, layout.unwrap_or(0));
        }
    }

    /// What is held and locked on the real keyboard, and its layout, as far as GDK tells it.
    fn real_modifiers(&self) -> (u32, u32, Option<u32>) {
        let keyboard = self.display.default_seat().and_then(|seat| seat.keyboard());
        let Some(keyboard) = keyboard else {
            return (0, 0, None);
        };
        // GDK has the bits of X11 for the first four.
        let real = modifier::SHIFT | modifier::CONTROL | modifier::ALT;
        let held = keyboard.modifier_state().bits() & real;
        let mut locked = 0;
        if keyboard.is_caps_locked() {
            locked |= modifier::LOCK;
        }
        if keyboard.is_num_locked() {
            locked |= modifier::NUM_LOCK;
        }
        // Since GTK 4.18.
        let has_layout = keyboard.find_property("active-layout-index").is_some();
        let layout = has_layout.then(|| keyboard.property::<i32>("active-layout-index"));
        (
            held,
            locked,
            layout.and_then(|layout| u32::try_from(layout).ok()),
        )
    }

    fn take_keyboard(&mut self) {
        let Way::Wayland(way) = &*self.target.way else {
            return;
        };
        let window = self.target.root.downcast_ref::<gtk4::Window>();
        if self.keyboard.is_some() || window.is_none_or(|window| window.is_active()) {
            return;
        }
        let windows = gtk4::Window::list_toplevels();
        let mut windows = windows.iter().filter_map(|window| window.downcast_ref());
        let active = windows.find(|window: &&gtk4::Window| window.is_active());
        let before = active.and_then(|window| window.surface());
        if let Some(before) = &before {
            way.focus_out(before);
        }
        way.focus_in(&self.surface);
        self.keyboard = Some(before);
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.release();
        if let Way::Wayland(way) = &*self.target.way {
            if self.modifiers != 0 {
                let (_, locked, layout) = self.real_modifiers();
                way.modifiers(&self.display, 0, locked, layout.unwrap_or(0));
            }
            if let Some(before) = self.keyboard.take() {
                way.focus_out(&self.surface);
                if let Some(before) = before {
                    way.focus_in(&before);
                }
            }
        }
    }
}

/// The bits of X11 and XKB.
fn bits(with: Modifiers) -> u32 {
    let held = [
        (with.shift, modifier::SHIFT),
        (with.ctrl, modifier::CONTROL),
        (with.alt, modifier::ALT),
    ];
    held.iter()
        .filter(|(is_held, _)| *is_held)
        .fold(0, |all, (_, bit)| all | bit)
}

/// More than GTK takes until its clock for a double click has run down, which begins when it
/// has the click.
const AFTER_A_CLICK: Duration = Duration::from_millis(50);

/// Gives the widget all steps, one after the other.
async fn give(
    shared: &Rc<Shared>,
    node: NodeId,
    request: &InputRequest,
) -> Result<(), ActionError> {
    let target = Target::of(shared, node)?;
    target.check_window()?;
    if let Some(top) = shared.top(node) {
        // It has been scrolled to, or has changed in this turn.
        until(|| shared.is_drawn(top)).await;
    }
    let surface = target.surface().ok_or(ActionError::Hidden)?;
    let display = surface.display();
    let steps = request.steps();
    let has_keys = matches!(steps.first(), Some(InputStep::Key(_)));
    check_person(&target, &surface, has_keys)?;
    let watch = Watch::new(&target.root);
    let mut held = Held {
        target: target.clone(),
        display: display.clone(),
        surface,
        place: (0.0, 0.0),
        button: None,
        modifiers: 0,
        keyboard: None,
    };
    let result = match has_keys {
        true => give_keys(&target, &watch, &mut held, request).await,
        false => give_pointer(&target, &watch, &mut held, request).await,
    };
    // Whatever has failed, and while the watch keeps it from everybody else.
    if let Some(time) = held.release() {
        let content = target.clone();
        watch.expect(gdk::EventType::ButtonRelease, time, move |_| {
            content.is_there()
        });
        watch.arrived(request).await;
    }
    drop(held);
    result
}

/// Whether there is a pointer or a keyboard, and the person does not need it.
fn check_person(
    target: &Target,
    surface: &gdk::Surface,
    has_keys: bool,
) -> Result<(), ActionError> {
    let display = surface.display();
    let is_held = match &*target.way {
        Way::Wayland(way) => {
            let what = match has_keys {
                true if !way.has_keyboard(&display) => "keyboard",
                false if !way.has_pointer(&display) => "pointer",
                _ => "",
            };
            if !what.is_empty() {
                // A desktop without a mouse has no pointer until something moves one.
                return Err(ActionError::NotPossible(format!(
                    "the compositor has no {what} now. On a desktop, connecting a {what} or any \
                     input of a virtual one is enough. Under a compositor that never has one, \
                     start the program under X11, such as with `xvfb-run` and `GDK_BACKEND=x11`"
                )));
            }
            let pointer = display.default_seat().and_then(|seat| seat.pointer());
            let Some(pointer) = pointer else {
                return Ok(());
            };
            let (at, ..) = pointer.surface_at_position();
            let ours = target.shared.host_input.inside.upgrade();
            let is_elsewhere = at
                .as_ref()
                .is_some_and(|at| at != surface && ours.as_ref() != Some(at));
            if is_elsewhere && !has_keys {
                // Its movements would come to the window of the host from then on.
                let reason = "the pointer of the person at the computer is in another window of \
                              the application";
                return Err(failed(reason));
            }
            let state = at.and_then(|at| at.device_position(&pointer));
            let buttons = gdk::ModifierType::BUTTON1_MASK
                | gdk::ModifierType::BUTTON2_MASK
                | gdk::ModifierType::BUTTON3_MASK;
            state.is_some_and(|(_, _, state)| state.intersects(buttons))
        }
        Way::X11(way) => way.is_button_held(),
    };
    match is_held {
        true => Err(failed(
            "the person at the computer holds a button of the pointer",
        )),
        false => Ok(()),
    }
}

const NOT_TAKEN: &str = "GTK has not passed the event on: the window is not drawn, or something \
                         in the application has taken the pointer or the keys";

/// Whether the event of this step has reached the widget, which the request then notes.
fn check_arrived(
    target: &Target,
    arrived: &[bool],
    request: &InputRequest,
    step: InputStep,
) -> Result<(), ActionError> {
    match arrived.first() {
        Some(true) => {
            request.given(step);
            Ok(())
        }
        Some(false) => {
            let reason =
                "something else has come to this place, and the widget has not got the event";
            Err(ActionError::Behind(reason.into()))
        }
        None => {
            // A Dialog or a popover that has come first has it.
            target.check_window()?;
            target.check_popovers()?;
            Err(failed(NOT_TAKEN))
        }
    }
}

async fn give_pointer(
    target: &Target,
    watch: &Watch,
    held: &mut Held,
    request: &InputRequest,
) -> Result<(), ActionError> {
    let shared = &target.shared;
    let steps = request.steps();
    let moves = steps
        .iter()
        .filter(|step| matches!(step, InputStep::Move { .. }));
    let is_drag = moves.count() > 1;
    let mut spot = None;
    for (index, step) in steps.iter().enumerate() {
        match *step {
            InputStep::Move { x, y } => {
                if index == 0 {
                    // A host may be larger than what it is in.
                    let place = Rect {
                        x,
                        y,
                        width: 1.0,
                        height: 1.0,
                    };
                    shared.scroll_to(target.node, Some(place));
                    if let Some(top) = shared.top(target.node) {
                        until(|| shared.is_drawn(top)).await;
                    }
                }
                target.check_window()?;
                let to = target.spot(x, y).ok_or(ActionError::Hidden)?;
                let is_dragging = held.button.is_some();
                if is_dragging {
                    // The place may be outside of it. An insensitive widget hears nothing.
                    if !target.content.is_sensitive() {
                        return Err(ActionError::Disabled);
                    }
                } else {
                    target.check_place(to)?;
                    if let Some(InputStep::Down(_)) = steps.get(index + 1) {
                        target.check_press(to, is_drag)?;
                    }
                    held.hold(bits(request.with()));
                }
                spot = Some(to);
                let time = held
                    .move_to(to.on_surface)
                    .ok_or_else(|| failed(NOT_TAKEN))?;
                let there = target.clone();
                watch.expect(
                    gdk::EventType::MotionNotify,
                    time,
                    move |_| match is_dragging {
                        true => there.is_there(),
                        false => there.check_place(to).is_ok(),
                    },
                );
                check_arrived(target, &watch.arrived(request).await, request, *step)?;
            }
            InputStep::Down(button) => {
                let spot = spot.ok_or(ActionError::NotReady)?;
                // Two actions are two clicks, and no double click.
                let last = shared.host_input.pressed.get();
                if let Some(last) = last.filter(|_| index == 1) {
                    let settings = gtk4::Settings::for_display(&held.display);
                    let time = settings.gtk_double_click_time();
                    let time = Duration::from_millis(u64::try_from(time).unwrap_or(0));
                    let time = time + AFTER_A_CLICK;
                    let left = time.saturating_sub(last.elapsed());
                    if !left.is_zero() {
                        glib::timeout_future(left).await;
                    }
                }
                // The person may have pressed something, or gone to another window.
                check_person(target, &held.surface, false)?;
                target.check_place(spot)?;
                // The widget may have changed when the pointer came.
                target.check_press(spot, is_drag)?;
                let button = match button {
                    PointerButton::Primary => Button::Left,
                    PointerButton::Secondary => Button::Right,
                };
                let (moved, time) = held
                    .act(Act::Press(button))
                    .ok_or_else(|| failed(NOT_TAKEN))?;
                watch.expect_again(moved);
                let there = target.clone();
                watch.expect(gdk::EventType::ButtonPress, time, move |_| {
                    there.check_place(spot).is_ok()
                });
                let arrived = watch.arrived(request).await;
                if !arrived.is_empty() {
                    shared.host_input.pressed.set(Some(Instant::now()));
                }
                check_arrived(target, &arrived, request, *step)?;
            }
            InputStep::Up(_) => {
                if let Some(time) = held.release() {
                    let there = target.clone();
                    // The widget may have gone with the press, as a user has it too.
                    watch.expect(gdk::EventType::ButtonRelease, time, move |_| {
                        there.is_there()
                    });
                    watch.arrived(request).await;
                }
            }
            InputStep::Wheel(notches) => {
                let spot = spot.ok_or(ActionError::NotReady)?;
                for _ in 0..notches.unsigned_abs() {
                    check_person(target, &held.surface, false)?;
                    target.check_place(spot)?;
                    let (moved, time) = held
                        .act(Act::Wheel(notches > 0))
                        .ok_or_else(|| failed(NOT_TAKEN))?;
                    watch.expect_again(moved);
                    let there = target.clone();
                    watch.expect(gdk::EventType::Scroll, time, move |_| {
                        there.check_place(spot).is_ok()
                    });
                    check_arrived(target, &watch.arrived(request).await, request, *step)?;
                }
            }
            InputStep::Key(_) => return Err(ActionError::Unsupported),
        }
    }
    Ok(())
}

/// Whether what has the focus is in the host and may get the next key. Nothing of a popover of
/// the widget gets one, such as the command "Paste" of its context menu, but `is_closing` says
/// that the key is the one that closes it.
fn check_focus(
    target: &Target,
    request: &InputRequest,
    is_closing: bool,
) -> Result<(), ActionError> {
    target.check_window()?;
    let focus = target.focus().ok_or_else(|| request.focus_is_elsewhere())?;
    if !is_closing {
        target.check_popovers()?;
    }
    if is_password(&focus) {
        let reason = "the focus is in a field for a password, which gets no keys from here";
        return Err(ActionError::NotPossible(reason.into()));
    }
    Ok(())
}

/// A key of this keyboard, and what has to be held for it.
struct Found {
    code: u32,
    held: u32,
    /// What it types, if that is what was asked for.
    types: Option<gdk::Key>,
}

fn value_of(key: HostKey) -> gdk::Key {
    match key {
        HostKey::Tab => gdk::Key::Tab,
        HostKey::Escape => gdk::Key::Escape,
        HostKey::Backspace => gdk::Key::BackSpace,
        HostKey::Character(character) => calls::key(gdk::unicode_to_keyval(character.into())),
        HostKey::Named(key) => match key {
            Key::Enter => gdk::Key::Return,
            Key::Delete => gdk::Key::Delete,
            Key::Up => gdk::Key::Up,
            Key::Down => gdk::Key::Down,
            Key::Left => gdk::Key::Left,
            Key::Right => gdk::Key::Right,
            Key::Home => gdk::Key::Home,
            Key::End => gdk::Key::End,
            Key::PageUp => gdk::Key::Page_Up,
            Key::PageDown => gdk::Key::Page_Down,
            Key::Plus => gdk::Key::plus,
            Key::Minus => gdk::Key::minus,
            Key::Character(character) => {
                value_of(HostKey::Character(character.to_ascii_lowercase()))
            }
            Key::Function(number) => {
                let name = format!("F{number}");
                gdk::Key::from_name(name).unwrap_or(gdk::Key::VoidSymbol)
            }
        },
    }
}

fn find_key(display: &gdk::Display, layout: u32, press: KeyPress) -> Result<Found, ActionError> {
    let value = value_of(press.key);
    let keys = keys_for(display, value);
    // A key with the same meaning in all layouts has it in the first one only.
    let mut groups = [layout, 0].into_iter();
    let key = groups.find_map(|group| {
        let of_group = keys
            .iter()
            .filter(|key| key.group == group && key.level < 4);
        of_group.min_by_key(|key| key.level)
    });
    let Some(key) = key else {
        let what = match press.key {
            HostKey::Character(character) => format!("{character:?}"),
            other => format!("{other:?}"),
        };
        return Err(failed(format!("no key of the keyboard types {what}")));
    };
    let mut held = bits(press.with);
    if key.level & 1 != 0 {
        held |= modifier::SHIFT;
    }
    if key.level & 2 != 0 {
        held |= modifier::LEVEL3;
    }
    // GTK looks for a shortcut in all layouts, and finds the one for copying on the key that has
    // it in another than this.
    let all = display.map_keycode(key.code).unwrap_or_default();
    let is_for_clipboard =
        |value: &gdk::Key| matches!(value.to_lower(), gdk::Key::c | gdk::Key::v | gdk::Key::x);
    if press.with.ctrl && all.iter().any(|(_, value)| is_for_clipboard(value)) {
        return Err(clipboard_refused());
    }
    let is_plain = press.with == Modifiers::default();
    Ok(Found {
        code: key.code,
        held,
        types: is_plain.then_some(value),
    })
}

/// What a user presses for it: the modifiers first, and last they are released.
fn moves(display: &gdk::Display, found: &Found) -> Result<Vec<KeyMove>, ActionError> {
    let held = [
        (modifier::CONTROL, gdk::Key::Control_L),
        (modifier::ALT, gdk::Key::Alt_L),
        (modifier::SHIFT, gdk::Key::Shift_L),
        (modifier::LEVEL3, gdk::Key::ISO_Level3_Shift),
    ];
    let mut codes = Vec::new();
    for (bit, value) in held.into_iter().filter(|(bit, _)| found.held & bit != 0) {
        let key = keys_for(display, value).into_iter().next();
        let key = key.ok_or_else(|| failed("the keyboard has no key for a modifier"))?;
        codes.push((bit, key.code));
    }
    let mut moves = Vec::new();
    let mut before = 0;
    let mut add = |code, is_down, bit: u32| {
        let after = if is_down { before | bit } else { before & !bit };
        moves.push(KeyMove {
            code,
            is_down,
            before,
            after,
        });
        before = after;
    };
    codes.iter().for_each(|(bit, code)| add(*code, true, *bit));
    add(found.code, true, 0);
    add(found.code, false, 0);
    codes
        .iter()
        .rev()
        .for_each(|(bit, code)| add(*code, false, *bit));
    Ok(moves)
}

fn is_password(focus: &gtk4::Widget) -> bool {
    let text = focus.downcast_ref::<gtk4::Text>();
    text.is_some_and(|text| !text.is_visible())
        || focus.is::<gtk4::PasswordEntry>()
        || focus.ancestor(gtk4::PasswordEntry::static_type()).is_some()
}

async fn give_keys(
    target: &Target,
    watch: &Watch,
    held: &mut Held,
    request: &InputRequest,
) -> Result<(), ActionError> {
    let display = held.display.clone();
    let layout = match &*target.way {
        Way::X11(way) => way.layout(),
        Way::Wayland(_) => match held.real_modifiers().2 {
            Some(layout) => layout,
            // A key that every keyboard has, in as many layouts as there are.
            None if keys_for(&display, gdk::Key::space)
                .iter()
                .all(|key| key.group == 0) =>
            {
                0
            }
            None => {
                let reason = "this GTK does not tell which layout of the keyboard is on; it needs \
                              4.18 on Wayland, or one layout alone";
                return Err(ActionError::NotPossible(reason.into()));
            }
        },
    };
    let is_closing = |step: &InputStep| {
        let escape = KeyPress {
            with: Modifiers::default(),
            key: HostKey::Escape,
        };
        *step == InputStep::Key(escape)
    };
    check_focus(
        target,
        request,
        request.steps().first().is_some_and(is_closing),
    )?;
    // All of them first: nothing is typed of a text that cannot be typed.
    let mut keys = Vec::new();
    for step in request.steps() {
        let InputStep::Key(press) = step else {
            return Err(ActionError::Unsupported);
        };
        let found = find_key(&display, layout, *press)?;
        keys.push((step, moves(&display, &found)?, found));
    }
    for (step, moves, found) in &keys {
        let is_closing = is_closing(step);
        check_focus(target, request, is_closing)?;
        if is_closing {
            let open = popovers(&target.root);
            open.iter().for_each(|popover| watch.look_at(popover));
        }
        held.take_keyboard();
        let (real, locked, _) = held.real_modifiers();
        let time = match &*target.way {
            Way::Wayland(way) => way.keys(&display, moves, (real, locked, layout)),
            Way::X11(way) => way.keys(&held.surface, moves),
        };
        let time = time.ok_or_else(|| failed(NOT_TAKEN))?;
        let is_other = Rc::new(Cell::new(false));
        for key in moves {
            let kind = match key.is_down {
                true => gdk::EventType::KeyPress,
                false => gdk::EventType::KeyRelease,
            };
            let there = target.clone();
            let types = found
                .types
                .filter(|_| key.is_down && key.code == found.code);
            let is_other = Rc::clone(&is_other);
            watch.expect(kind, time, move |event| {
                let event = event.downcast_ref::<gdk::KeyEvent>();
                if let Some((types, event)) = types.zip(event)
                    && event.keyval() != types
                {
                    is_other.set(true);
                }
                // The release after a Tab is nobody's business, nor what comes after a key
                // that is another one.
                let focus = there.focus();
                !is_other.get()
                    && focus.is_some_and(|focus| !is_password(&focus))
                    && (is_closing || popovers(&there.root).is_empty())
            });
        }
        let arrived = watch.arrived(request).await;
        if is_other.get() {
            if arrived.contains(&true) {
                request.begun();
            }
            return Err(failed(
                "the keyboard layout of GTK has something else on this key",
            ));
        }
        // Those before it are the modifiers.
        let main = moves.iter().position(|key| key.code == found.code);
        match arrived.get(main.unwrap_or(0)) {
            Some(true) => request.given(**step),
            arrived_as => {
                if arrived.contains(&true) {
                    request.begun();
                }
                check_focus(target, request, is_closing)?;
                return Err(match arrived_as {
                    Some(_) => failed("the focus was elsewhere when the key came"),
                    None => failed(NOT_TAKEN),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handler_that_takes_long_does_not_use_the_patience_up() {
        let quick = left_after(PATIENCE, Duration::from_millis(1));
        assert_eq!(quick, Duration::from_millis(999));
        let slow = left_after(PATIENCE, Duration::from_secs(5));
        assert_eq!(slow, Duration::from_millis(950));
        assert_eq!(
            left_after(Duration::from_millis(1), PATIENCE),
            Duration::ZERO
        );
    }
}
