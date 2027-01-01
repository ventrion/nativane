//! The applications of the program, and how each starts and ends.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nativane_core::{Application, NodeId, Poster};

use crate::callback::{Callback, ErrorFn};
use crate::error::{self, Failure, Outcome};
use crate::generated::status;
use crate::handle::{self, MAX_APPLICATION};
use crate::platform::{Platform, Running};

/// The ways to run an application.
#[derive(Clone, Copy)]
pub(crate) enum Way {
    /// `nva_app_run`
    Run,
    /// `nva_app_step`
    Step,
    /// `nva_app_start`
    Start,
}

/// An application between `nva_app_new` and its end.
pub(crate) struct App {
    pub number: u32,
    /// Dropped before the fields below, as it holds the callbacks of the
    /// program, which are released by that.
    pub core: Application,
    pub platform: Platform,
    /// Whether it is a part of a program that has the loop.
    is_within: bool,
    /// Whether that has started it.
    is_started: Cell<bool>,
    /// Whether it runs in steps, from the first one on.
    is_in_steps: Cell<bool>,
    /// From the end of its first turn on.
    running: OnceCell<Running>,
    #[cfg(all(feature = "inspect", any(unix, windows)))]
    server: RefCell<Option<nativane_inspect::Server>>,
    on_error: RefCell<Option<Rc<Callback<ErrorFn>>>>,
    is_telling: Cell<bool>,
    /// How many callbacks are running that came with a call of this application.
    callbacks: Cell<usize>,
    /// The failed calls and callbacks while the interface is built.
    refused: RefCell<Refused>,
}

#[derive(Default)]
struct Refused {
    /// The status of the first one, and what was wrong.
    first: Option<(i32, String)>,
    others: usize,
    is_built: bool,
}

thread_local! {
    /// The applications of this thread. A thread that ends without having ended
    /// them leaves them as they are: the language that the callbacks are written
    /// in may be gone by then.
    static APPS: ManuallyDrop<RefCell<Vec<Rc<App>>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

/// The applications of all threads.
static POSTERS: Mutex<BTreeMap<u32, Poster>> = Mutex::new(BTreeMap::new());

/// The number of the newest application, counted from 1.
static LAST_NUMBER: AtomicU32 = AtomicU32::new(0);

/// Valid at any moment, so a poisoned lock is safe to use.
fn posters() -> MutexGuard<'static, BTreeMap<u32, Poster>> {
    POSTERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes an application of this thread, which runs the loop itself or is a part of a program
/// that does.
pub(crate) fn create(id: &str, is_within: bool) -> Outcome<u32> {
    let (core, platform) = match is_within {
        true => Platform::within()?,
        false => Platform::start(id)?,
    };
    let next = |last: u32| (last < MAX_APPLICATION).then_some(last + 1);
    let last = LAST_NUMBER.fetch_update(Ordering::Relaxed, Ordering::Relaxed, next);
    let number = match last {
        Ok(last) => last + 1,
        Err(_) => {
            let message = "the process has had too many applications";
            return Err(Failure::new(status::LIMIT, message));
        }
    };
    let poster = core.poster();
    let app = Rc::new(App {
        number,
        core,
        platform,
        is_within,
        is_started: Cell::new(false),
        is_in_steps: Cell::new(false),
        running: OnceCell::new(),
        #[cfg(all(feature = "inspect", any(unix, windows)))]
        server: RefCell::default(),
        on_error: RefCell::default(),
        is_telling: Cell::new(false),
        callbacks: Cell::new(0),
        refused: RefCell::default(),
    });
    let weak = Rc::downgrade(&app);
    app.platform.on_error(move |error| {
        if let Some(app) = weak.upgrade() {
            error::tell(c"", Some(&app), Failure::from(error), false);
        }
    });
    posters().insert(number, poster);
    APPS.with(|apps| apps.borrow_mut().push(app));
    Ok(number)
}

/// The application of a number, on the thread that has made it.
pub(crate) fn find(number: u32) -> Outcome<Rc<App>> {
    let found = APPS.with(|apps| {
        let apps = apps.borrow();
        apps.iter().find(|app| app.number == number).map(Rc::clone)
    });
    found.ok_or_else(|| match posters().contains_key(&number) {
        true => Failure::new(
            status::THREAD,
            "the application belongs to another thread, where only nva_app_post and \
             nva_app_quit reach it",
        ),
        false => gone(number),
    })
}

/// The application of a handle, on the thread that has made it.
pub(crate) fn of_handle(handle: u64) -> Outcome<Rc<App>> {
    find(handle::to_application(handle)?)
}

/// The same for the handle of a node.
pub(crate) fn of_node(handle: u64) -> Outcome<(Rc<App>, NodeId)> {
    let (number, node) = handle::to_node(handle)?;
    Ok((find(number)?, node))
}

/// The way into an application from any thread.
pub(crate) fn poster(handle: u64) -> Outcome<Poster> {
    let number = handle::to_application(handle)?;
    let poster = posters().get(&number).cloned();
    poster.ok_or_else(|| gone(number))
}

fn gone(number: u32) -> Failure {
    match (1..=LAST_NUMBER.load(Ordering::Relaxed)).contains(&number) {
        true => ended(),
        false => handle::never_given(),
    }
}

pub(crate) fn ended() -> Failure {
    Failure::new(status::ENDED, "the application has ended")
}

impl App {
    /// What comes before every loop: looks at the interface, and lets others inspect the
    /// application from now on.
    fn prepare(&self) -> Outcome<()> {
        self.check_interface()?;
        #[cfg(all(feature = "inspect", any(unix, windows)))]
        {
            // Until the end, which waits for the last answers to be sent.
            let server = nativane_inspect::start(&self.core)
                .map_err(|error| Failure::new(status::PLATFORM, error::with_causes(&error)))?;
            self.server.replace(server);
        }
        Ok(())
    }

    /// Shows the interface and runs until the last window has closed.
    pub fn run(&self) -> Outcome<()> {
        self.prepare()?;
        self.platform.run(&self.core)
    }

    /// One step of [`run`](Self::run): what comes before the loop, if it is the first, and then
    /// what waits, or a wait for that of at most `timeout`. Returns whether the application
    /// goes on.
    pub fn step(&self, timeout: Option<Duration>) -> Outcome<bool> {
        if !self.is_in_steps.replace(true) {
            self.prepare()?;
        }
        self.platform.step(&self.core, timeout)
    }

    /// Shows the interface and leaves the loop to the program.
    pub fn start(&self) -> Outcome<()> {
        self.prepare()?;
        self.is_started.set(true);
        let number = self.number;
        let running = self.platform.begin(move || {
            // Not there if the program has ended it.
            if let Ok(app) = find(number) {
                app.end();
            }
        })?;
        // Nothing has set it before, as an application starts once.
        let _ = self.running.set(running);
        Ok(())
    }

    /// Why the application cannot be run in this way, if it cannot.
    pub fn check_loop(&self, way: Way) -> Outcome<()> {
        let message = match (self.is_within, way) {
            _ if self.is_started.get() => "the application has been started already",
            (_, Way::Run | Way::Start) if self.is_in_steps.get() => {
                "the application runs in steps already: go on with nva_app_step"
            }
            (true, Way::Run | Way::Step) => {
                "the application is a part of a program that has the loop: start it with \
                 nva_app_start"
            }
            (false, Way::Start) => {
                "the application has a loop of its own: run it with nva_app_run, or make it with \
                 nva_app_new_within"
            }
            _ => return Ok(()),
        };
        Err(Failure::new(status::STATE, message))
    }

    /// Ends an application that was started, with the handlers of `closed`.
    pub fn quit_now(self: &Rc<App>) -> Outcome<()> {
        if !self.is_started.get() {
            let message = "the application was not started with nva_app_start";
            return Err(Failure::new(status::STATE, message));
        }
        match self.running.get().filter(|_| !self.is_in_use()) {
            Some(running) => running.quit(),
            // What uses it is still to return.
            None => self.core.quit(),
        }
        Ok(())
    }

    fn check_interface(&self) -> Outcome<()> {
        let mut refused = self.refused.borrow_mut();
        refused.is_built = true;
        if let Some((_, first)) = refused.first.take() {
            let others = match refused.others {
                0 => String::new(),
                others => format!(" (and {others} more)"),
            };
            let message = format!("the interface cannot be built: {first}{others}");
            return Err(Failure::new(status::INTERFACE, message));
        }
        if self.core.roots().is_empty() && !self.core.is_finished() {
            let message = "the interface has no window: make one with nva_window_new";
            return Err(Failure::new(status::INTERFACE, message));
        }
        Ok(())
    }

    /// Refuses a further argument that belongs to the application `number`, if it
    /// is not this one.
    pub fn check_owns(&self, number: u32) -> Outcome<()> {
        if number == self.number {
            return Ok(());
        }
        // Its own application may have ended.
        find(number)?;
        Err(nativane_core::UsageError::OtherApplication.into())
    }

    /// Whether a function further up the stack uses the application: its loop, a
    /// turn that the loop of another application runs, a call into it, or a
    /// function of the program that it has called.
    pub fn is_in_use(self: &Rc<App>) -> bool {
        // One is in `APPS`, the other is that of the caller. The inspection asks some
        // functions of the program outside of any turn, which only the count shows.
        Rc::strong_count(self) > 2 || self.core.is_in_turn() || self.callbacks.get() > 0
    }

    /// Counts a callback of the application of this number, unless that has ended,
    /// from its beginning, with `by` 1, to its end, with -1.
    pub fn count_callback(number: u32, by: isize) {
        if let Ok(app) = find(number) {
            let count = app.callbacks.get().saturating_add_signed(by);
            app.callbacks.set(count);
        }
    }

    /// Ends the application: everything of it is released when this returns.
    /// The caller has the last reference, see [`is_in_use`](Self::is_in_use). If one that was
    /// started ends in a loop within a call of the program, that is released with it.
    pub fn end(self: Rc<App>) {
        // It waits for the last answers to be sent.
        #[cfg(all(feature = "inspect", any(unix, windows)))]
        drop(self.server.take());
        // First, so that a release function finds it ended.
        posters().remove(&self.number);
        APPS.with(|apps| {
            let mut apps = apps.borrow_mut();
            apps.retain(|app| app.number != self.number);
            if apps.is_empty() {
                // Nothing drops the list when the thread ends.
                *apps = Vec::new();
            }
        });
        drop(self);
    }

    /// The same at the wish of the program, whether it was started or not.
    pub fn abandon(self: Rc<App>) {
        match self.running.get() {
            Some(running) => running.abandon(),
            None => self.end(),
        }
    }

    /// Replaces the handler for errors.
    pub fn on_error(&self, handler: Callback<ErrorFn>) {
        let handler = Some(handler).filter(|handler| !handler.is_null());
        let old = self.on_error.replace(handler.map(Rc::new));
        // Not borrowed any more, as this may call the program.
        drop(old);
    }

    /// Tells the program of an error, which is the last one already.
    pub fn tell(&self, function: &CStr, status: i32, message: &str, is_returned: bool) {
        let function = function.to_str().unwrap_or_default();
        {
            let mut refused = self.refused.borrow_mut();
            // A callback has failed where a call would have.
            let counts = is_returned || status == status::CALLBACK;
            if !refused.is_built && counts {
                match refused.first {
                    None => refused.first = Some((status, format!("{function}: {message}"))),
                    Some(_) => refused.others += 1,
                }
            }
        }
        let handler = self.on_error.borrow().clone();
        match handler.filter(|_| !self.is_telling.get()) {
            Some(handler) => {
                self.is_telling.set(true);
                // SAFETY: a function for errors takes these arguments.
                handler.call(|tell, data| unsafe { tell(data, status, is_returned.into()) });
                self.is_telling.set(false);
            }
            None => error::print(function, message),
        }
    }
}
