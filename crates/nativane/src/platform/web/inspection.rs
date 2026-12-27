//! `window.__nativane__`: the inspection for whoever controls the page, such as
//! Playwright. A function that takes a message, a string, and returns a promise
//! of the answer, also a string. The messages are those of the socket.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::ControlFlow;

use js_sys::{Function, JsString, Promise, Reflect};
use nativane_core::{Application, Poster};
use nativane_inspect::protocol::{Error, Id, Request, Response, codes};
use nativane_inspect::{Handling, Progress, VARIABLE, limits};
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

use crate::RunError;

const NAME: &str = "__nativane__";

/// The inspection of a mounted application. Dropping it takes the function off
/// the page.
pub(super) struct Inspection(JsValue);

/// Puts the function on the page, if the page has switched the inspection on:
/// its global variable `NATIVANE_INSPECT` stands for the one of the environment,
/// which a browser does not have.
pub(super) fn start(app: &Application) -> Result<Option<Inspection>, RunError> {
    let window: JsValue = js_sys::global().into();
    // Reading a variable fails only in a getter of the page.
    let get = |name: &str| Reflect::get(&window, &name.into()).unwrap_or_default();
    let switch = get(VARIABLE);
    if switch != "1" && switch != 1.0 {
        return Ok(None);
    }
    if !get(NAME).is_undefined() {
        let message = format!("window.{NAME} is in use already, by another application?");
        return Err(RunError::Start(message.into()));
    }
    let poster = app.poster();
    let answer = Closure::<dyn Fn(JsValue) -> Promise>::new(move |message: JsValue| {
        Promise::new(&mut |resolve, _| answer(&poster, &message, resolve))
    });
    // Freed by the garbage collector, as a caller may keep it for longer than
    // the application exists.
    let function = answer.into_js_value();
    let is_set = Reflect::set(&window, &NAME.into(), &function);
    if !is_set.unwrap_or_default() {
        let message = format!("the page does not let window.{NAME} be set");
        return Err(RunError::Start(message.into()));
    }
    Ok(Some(Inspection(function)))
}

impl Drop for Inspection {
    fn drop(&mut self) {
        let window = js_sys::global();
        if Reflect::get(&window, &NAME.into()).as_ref() == Ok(&self.0) {
            // Fails only if the page has frozen its window.
            let _ = Reflect::delete_property(&window, &NAME.into());
        }
    }
}

fn answer(poster: &Poster, message: &JsValue, resolve: Function) {
    // What is no string is no JSON either.
    let message = message.as_string().unwrap_or_default();
    let request = match Request::parse(message.as_bytes()) {
        Ok(request) => request,
        Err(response) => return send(&resolve, &response),
    };
    let reply = Reply::new(request.id.clone(), resolve);
    let again = poster.clone();
    // Without an application the callback is dropped, which answers.
    let mut handling = Handling::new(request, late(), move |response| reply.send(&response));
    let _ = poster.follow_turns(move |app, turn| {
        let handled = handling.go_on(app, turn);
        if let Some(error) = handled.turn_after_action {
            // A turn has one error, so this one comes with a turn of its own.
            // Fails only without an application, which has no loop.
            let _ = again.post_after_turn(move |_| Err(error));
        }
        match handled.progress {
            Progress::Settling => return ControlFlow::Continue(handled.turn),
            // The browser lays out when it is asked for a frame, so there is nothing
            // to wait for.
            Progress::Drawing(waiting) => waiting.give_up(app),
            Progress::Answered => {}
        }
        ControlFlow::Break(handled.turn)
    });
}

/// Tells whether a request has waited long enough for the application to settle,
/// from when it is asked for the first time.
fn late() -> impl FnMut() -> bool + Send {
    let limit = limits::SETTLING_TIMEOUT.as_secs_f64() * 1000.0;
    let mut start = None;
    move || {
        let clock = web_sys::window().and_then(|window| window.performance());
        // A page without a clock is not waited for.
        clock.is_none_or(|clock| {
            let now = clock.now();
            now - *start.get_or_insert(now) >= limit
        })
    }
}

fn send(resolve: &Function, response: &Response) {
    let response = JsString::from(response.to_json());
    // What resolves a promise does not throw.
    let _ = resolve.call1(&JsValue::UNDEFINED, &response);
}

thread_local! {
    /// What resolves the promises of the requests under way. A callback for the
    /// core has to be `Send`, so it has only the number.
    static WAITING: RefCell<HashMap<u64, Function>> = RefCell::default();
    static LAST: Cell<u64> = const { Cell::new(0) };
}

/// Where the answer to a request goes. Dropped without one, it answers that the
/// application is ending.
struct Reply {
    id: Id,
    number: u64,
}

impl Reply {
    fn new(id: Id, resolve: Function) -> Reply {
        let number = LAST.get() + 1;
        LAST.set(number);
        WAITING.with_borrow_mut(|waiting| waiting.insert(number, resolve));
        Reply { id, number }
    }

    fn send(&self, response: &Response) {
        let resolve = WAITING.with_borrow_mut(|waiting| waiting.remove(&self.number));
        if let Some(resolve) = resolve {
            send(&resolve, response);
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        let error = Error::new(codes::APPLICATION_ENDED, "the application is ending");
        self.send(&Response::new(Some(self.id.clone()), Err(error)));
    }
}
