//! What the functions do that do not follow from the API spec. Each has the name
//! of the exported one without its prefix.

use std::ffi::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::time::Duration;

use nativane_core::{Application, NodeId, UsageError, is_application_id};

use crate::application::{self, App, Way};
use crate::callback::{self, Callback, ErrorFn, TaskFn, TextFn};
use crate::error::{self, Failure, Outcome};
use crate::generated::{self, ABI_VERSION, status};
use crate::handle;
use crate::node::{same_application, with_node};
pub(crate) use crate::records::{
    list_set_records, node_reset_records, node_scroll_to, node_update_record, table_set_records,
};
pub(crate) use crate::signal::{
    derived_new, effect_new, effect_release, signal_refresh, signal_release, source_changed,
    source_new,
};
use crate::text::Text;
pub(crate) use crate::value::{
    native_host_set_parts, value_add_part, value_set_bool, value_set_bytes, value_set_enum,
    value_set_f64, value_set_insets, value_set_length, value_set_string, value_set_strings,
};

pub(crate) fn last_error() -> i32 {
    error::last_status()
}

pub(crate) fn last_error_message() -> *const c_char {
    error::last_message()
}

pub(crate) fn last_error_function() -> *const c_char {
    error::last_function()
}

pub(crate) fn abi_version() -> u32 {
    let (major, minor) = ABI_VERSION;
    u32::from(major) << 16 | u32::from(minor)
}

pub(crate) fn callback_fail(message: Text) -> Outcome<()> {
    if !callback::is_running() {
        return Err(Failure::new(status::STATE, "no callback is running"));
    }
    let message = message.read_anyway();
    callback::fail(match message.is_empty() {
        true => "a callback has failed".to_owned(),
        false => message,
    });
    Ok(())
}

/// Whether this library serves a program that was built for `version`. Before
/// version 1.0 every version may break what was there.
fn is_compatible((major, minor): (u16, u16), library: (u16, u16)) -> bool {
    match major {
        0 => (major, minor) == library,
        _ => major == library.0 && minor <= library.1,
    }
}

pub(crate) fn app_new(version: u32, id: Text) -> Outcome<u64> {
    create(version, id, false)
}

pub(crate) fn app_new_within(version: u32, id: Text) -> Outcome<u64> {
    create(version, id, true)
}

fn create(version: u32, id: Text, is_within: bool) -> Outcome<u64> {
    // Neither is cut off by accident, these are the two halves.
    let version = ((version >> 16) as u16, version as u16);
    if !is_compatible(version, ABI_VERSION) {
        let message = format!(
            "the program was built for version {}.{} of the C ABI, but the library has {}.{}",
            version.0, version.1, ABI_VERSION.0, ABI_VERSION.1
        );
        return Err(Failure::new(status::VERSION, message));
    }
    let id = id.read()?;
    if !is_application_id(id) {
        let message = format!("{id:?} is not an application id such as \"org.example.Notes\"");
        return Err(Failure::new(status::VALUE, message));
    }
    application::create(id, is_within).map(handle::from_application)
}

/// The application of a handle, unless a caller further up still uses it, or
/// may do so: what the end of the application frees would be missing there.
fn to_end(app: u64) -> Outcome<Rc<App>> {
    let app = application::of_handle(app)?;
    if app.is_in_use() {
        // Also where the platform has called the program, which no callback shows.
        let message = "the application is running or in a callback, so it cannot be run or ended";
        return Err(Failure::new(status::STATE, message));
    }
    Ok(app)
}

/// The application of a handle, if it can be run in this way now.
fn to_run(app: u64, way: Way) -> Outcome<Rc<App>> {
    let app = to_end(app).map_err(Failure::for_the_caller)?;
    if callback::is_running() {
        let message = "an application cannot be run in a callback";
        return Err(Failure::new(status::STATE, message).for_the_caller());
    }
    app.check_loop(way).map_err(Failure::for_the_caller)?;
    Ok(app)
}

pub(crate) fn app_step(app: u64, timeout_ms: f64) -> Outcome<bool> {
    if timeout_ms.is_nan() {
        return Err(Failure::new(status::VALUE, "the time is not a number").for_the_caller());
    }
    let app = to_run(app, Way::Step)?;
    // One that is too long for a `Duration` has no end either.
    let timeout = Duration::try_from_secs_f64(timeout_ms / 1000.0).ok();
    let result = catch_unwind(AssertUnwindSafe(|| app.step(timeout)));
    if !matches!(result, Ok(Ok(true))) {
        app.end();
    }
    // `export` makes an error of a panic.
    result.unwrap_or_else(|panic| resume_unwind(panic))
}

pub(crate) fn app_run(app: u64) -> Outcome<()> {
    let app = to_run(app, Way::Run)?;
    let result = catch_unwind(AssertUnwindSafe(|| app.run()));
    app.end();
    // `export` makes an error of a panic.
    result.unwrap_or_else(|panic| resume_unwind(panic))
}

pub(crate) fn app_destroy(app: u64) -> Outcome<()> {
    to_end(app)?.abandon();
    Ok(())
}

pub(crate) fn app_start(app: u64) -> Outcome<()> {
    let app = application::of_handle(app).map_err(Failure::for_the_caller)?;
    app.check_loop(Way::Start)
        .map_err(Failure::for_the_caller)?;
    if app.is_in_use() {
        let message = "an application cannot be started in one of its callbacks";
        return Err(Failure::new(status::STATE, message).for_the_caller());
    }
    let result = catch_unwind(AssertUnwindSafe(|| app.start()));
    if !matches!(result, Ok(Ok(()))) {
        app.abandon();
    }
    result.unwrap_or_else(|panic| resume_unwind(panic))
}

pub(crate) fn app_quit_now(app: u64) -> Outcome<()> {
    application::of_handle(app)?.quit_now()
}

pub(crate) fn app_post(app: u64, task: Callback<TaskFn>) -> Outcome<()> {
    let poster = application::poster(app)?;
    task.check("task")?;
    let task = move |_: &Application| {
        // SAFETY: a task takes only its user data.
        task.call(|run, data| unsafe { run(data) });
    };
    poster.post(task).map_err(|_| application::ended())
}

/// The same on every thread.
pub(crate) fn app_quit(app: u64) -> Outcome<()> {
    let asked = application::poster(app)?.quit();
    asked.map_err(|_| application::ended())
}

pub(crate) fn app_copy_text(app: u64, text: Text) -> Outcome<()> {
    let app = application::of_handle(app)?;
    Ok(app.core.copy_text(text.read()?)?)
}

pub(crate) fn app_paste_text(app: u64, handler: Callback<TextFn>) -> Outcome<()> {
    let app = application::of_handle(app)?;
    handler.check("handler")?;
    let paste = move |mut text: String| {
        let length = text.len();
        text.push('\0');
        // SAFETY: a function for a text takes these arguments, and the text lives until it
        // has returned.
        handler.call(|run, data| unsafe { run(data, text.as_ptr().cast(), length) });
    };
    Ok(app.core.paste_text(paste)?)
}

pub(crate) fn app_on_error(app: u64, handler: Callback<ErrorFn>) -> Outcome<()> {
    application::of_handle(app)?.on_error(handler);
    Ok(())
}

pub(crate) fn app_has(app: u64, capability: i32) -> Outcome<bool> {
    let app = application::of_handle(app)?;
    match generated::capability(capability) {
        Some(capability) => Ok(app.core.backend_info().capabilities.contains(&capability)),
        None => {
            let message = format!("there is no capability {capability}");
            Err(Failure::new(status::VALUE, message))
        }
    }
}

pub(crate) fn node_append(parent: u64, child: u64) -> Outcome<()> {
    with_child(parent, child, Application::append)
}

pub(crate) fn node_insert(parent: u64, child: u64, index: usize) -> Outcome<()> {
    with_child(parent, child, |app, parent, child| {
        app.insert(parent, child, index)
    })
}

pub(crate) fn node_open(node: u64, owner: u64) -> Outcome<()> {
    with_child(node, owner, Application::open)
}

pub(crate) fn node_set_context_menu(node: u64, menu: u64) -> Outcome<()> {
    with_child(node, menu, |app, node, menu| {
        app.set_context_menu(node, Some(menu))
    })
}

pub(crate) fn node_remove_context_menu(node: u64) -> Outcome<()> {
    with_node(node, |app, node| {
        Ok(app.core.set_context_menu(node, None)?)
    })
}

fn with_child(
    parent: u64,
    child: u64,
    insert: impl FnOnce(&Application, NodeId, NodeId) -> Result<(), UsageError>,
) -> Outcome<()> {
    with_node(parent, |app, parent| {
        let child = same_application(app, child)?;
        Ok(insert(&app.core, parent, child)?)
    })
}

pub(crate) fn node_detach(node: u64) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.detach(node)?))
}

pub(crate) fn node_destroy(node: u64) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.destroy(node)?))
}

pub(crate) fn node_clear(node: u64) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.clear(node)?))
}

pub(crate) fn node_focus(node: u64) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.focus(node)?))
}

pub(crate) fn node_computed_size(
    node: u64,
    width: Option<&mut f64>,
    height: Option<&mut f64>,
) -> Outcome<()> {
    with_node(node, |app, node| {
        let frame = app.core.computed_frame(node)?.unwrap_or_default();
        for (place, length) in [(width, frame.width), (height, frame.height)] {
            if let Some(place) = place {
                *place = length;
            }
        }
        Ok(())
    })
}

pub(crate) fn node_scroll_into_view(node: u64) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.scroll_into_view(node)?))
}

pub(crate) fn node_close(node: u64) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.close(node)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_serves_programs_of_its_major_version_up_to_its_minor_one() {
        for (program, library, expected) in [
            ((1, 0), (1, 0), true),
            ((1, 0), (1, 3), true),
            ((1, 4), (1, 3), false),
            ((1, 3), (2, 3), false),
            ((2, 0), (1, 3), false),
            // Nothing is promised before 1.0.
            ((0, 1), (0, 1), true),
            ((0, 1), (0, 2), false),
        ] {
            assert_eq!(
                is_compatible(program, library),
                expected,
                "{program:?} {library:?}"
            );
        }
    }
}
