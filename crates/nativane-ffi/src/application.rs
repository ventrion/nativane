//! The applications of the program, and how each starts and ends.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use nativane_core::{Application, NodeId, Poster};

use crate::callback::{Callback, ErrorFn};
use crate::error::{self, Failure, Outcome};
use crate::generated::status;
use crate::handle::{self, MAX_APPLICATION};
use crate::platform::Platform;

/// An application between `nva_app_new` and its end.
pub(crate) struct App {
    pub number: u32,
    /// Dropped before the fields below, as it holds the callbacks of the
    /// program, which are released by that.
    pub core: Application,
    pub platform: Platform,
    on_error: RefCell<Option<Rc<Callback<ErrorFn>>>>,
    is_telling: Cell<bool>,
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

/// Makes an application of this thread.
pub(crate) fn create(id: &str) -> Outcome<u32> {
    let (core, platform) = Platform::start(id)?;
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
        on_error: RefCell::default(),
        is_telling: Cell::new(false),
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
    /// Shows the interface and runs until the last window has closed.
    pub fn run(&self) -> Outcome<()> {
        self.check_interface()?;
        #[cfg(all(feature = "inspect", any(unix, windows)))]
        // Until the loop has ended: it then waits for the last answers to be sent.
        let _server = nativane_inspect::start(&self.core)
            .map_err(|error| Failure::new(status::PLATFORM, error::with_causes(&error)))?;
        self.platform.run(&self.core)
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
    /// turn that the loop of another application runs, or a call into it.
    pub fn is_in_use(self: &Rc<App>) -> bool {
        // One is in `APPS`, the other is that of the caller.
        Rc::strong_count(self) > 2 || self.core.is_in_turn()
    }

    /// Ends the application: everything of it is released when this returns.
    /// The caller has the last reference, see [`is_in_use`](Self::is_in_use).
    pub fn end(self: Rc<App>) {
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
