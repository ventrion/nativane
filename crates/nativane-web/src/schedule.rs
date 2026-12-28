//! Running something soon, from the browser's loop.

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

/// Runs `task` before the browser paints again.
pub(crate) fn microtask(task: impl FnOnce() + 'static) {
    if let Some(window) = web_sys::window() {
        window.queue_microtask(Closure::once_into_js(task).unchecked_ref());
    }
}

/// Runs `task` in a task of its own, so that the browser can paint and take
/// input first.
pub(crate) fn later(task: impl FnOnce() + 'static) {
    if let Some(window) = web_sys::window() {
        let task = Closure::once_into_js(task);
        // Fails only for a string as the handler.
        let _ = window.set_timeout_with_callback(task.unchecked_ref());
    }
}

/// Runs `task` in this many milliseconds.
pub(crate) fn after(milliseconds: i32, task: impl FnOnce() + 'static) {
    if let Some(window) = web_sys::window() {
        let task = Closure::once_into_js(task);
        // Fails only for a string as the handler.
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
            task.unchecked_ref(),
            milliseconds,
        );
    }
}
