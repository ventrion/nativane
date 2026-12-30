//! What a test in C needs besides the ABI: to do what a user does, and to see
//! what has arrived. Declared in `tests/c/support.h`.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};

use nativane_core::{
    Action, Answer, Application, NodeId, PropertyId, Rect, Strings, Value, WidgetKind,
};

use crate::error::{Failure, Outcome, export};
use crate::generated::status;
use crate::node::with_node;
use crate::text::Text;
use crate::{application, handle};

/// Does what a user does, through the control of the platform. The effect is
/// there after the next turn.
///
/// # Safety
///
/// `action` is a string that ends with a NUL.
#[unsafe(no_mangle)]
unsafe extern "C" fn nva_test_perform(node: u64, action: *const c_char) -> i32 {
    // SAFETY: the caller has promised a string.
    let action = unsafe { Text::new(action, usize::MAX) };
    export(c"nva_test_perform", node, move || {
        let action = match action.read()? {
            "click" => Action::Click,
            "toggle" => Action::Toggle,
            "submit" => Action::Submit,
            "focus" => Action::Focus,
            "scroll_to" => Action::ScrollTo,
            "close" => Action::Close,
            text => {
                let number = text.strip_prefix("number ");
                let number = number.and_then(|number| number.parse::<f64>().ok());
                if let Some(keys) = text.strip_prefix("select ") {
                    let keys: Vec<_> = keys.split(' ').map(str::to_owned).collect();
                    let keys = Action::SetValue(Value::Strings(Strings::from(keys)));
                    return perform(node, &keys);
                }
                if let Some(name) = text.strip_prefix("part ") {
                    return perform(node, &Action::ClickPart(name.to_owned()));
                }
                if let Some(name) = text.strip_prefix("answer ")
                    && let Some(answer) = Answer::ALL.into_iter().find(|a| a.name() == name)
                {
                    return perform(node, &Action::Answer(answer));
                }
                match (text.strip_prefix("type "), number) {
                    (Some(text), _) => Action::SetValue(text.into()),
                    (None, Some(number)) => Action::SetValue(number.into()),
                    (None, None) => {
                        return Err(Failure::new(status::VALUE, format!("no action {text:?}")));
                    }
                }
            }
        };
        perform(node, &action)
    })
}

fn perform(node: u64, action: &Action) -> Outcome<()> {
    with_node(node, |app, node| {
        let result = app.core.perform(node, action);
        result.map_err(|error| Failure::new(status::STATE, error.to_string()))
    })
}

/// The parts that a NativeHost tells, asked for now, in the same way: the name, the text
/// and the frame of each, and what is wrong with the others.
#[unsafe(no_mangle)]
extern "C" fn nva_test_parts(host: u64) -> *const c_char {
    shown(with_node(host, |app, host| {
        let Some(told) = app.core.parts(host)? else {
            return Ok("nobody tells them".to_owned());
        };
        let parts = told.parts.iter().map(|part| {
            let Rect {
                x,
                y,
                width,
                height,
            } = part.frame;
            format!("{}={} {x},{y},{width},{height}", part.name, part.text)
        });
        let wrong = told
            .wrong
            .into_iter()
            .map(|wrong| format!("wrong: {wrong}"));
        Ok(parts.chain(wrong).collect::<Vec<_>>().join("; "))
    }))
}

/// The rows of a Table that have been sent to the platform, in the same way. Of a List,
/// the place and the text of each that is in view.
#[unsafe(no_mangle)]
extern "C" fn nva_test_rows(table: u64) -> *const c_char {
    shown(with_node(table, |app, table| {
        if app.core.kind(table)? == WidgetKind::List {
            return list_rows(&app.core, table);
        }
        let (rows, view) = app.core.table_rows(table)?;
        let mut out = format!("{} rows, {}-{} in view", rows.count, view.start, view.end);
        for place in view {
            let row = rows.get(place).filter(|row| !row.cells.is_empty());
            let row = row.map_or("?".to_owned(), |row| {
                format!("{}={}", row.key, row.cells.join("|"))
            });
            let mark = if rows.is_selected(place) { "*" } else { "" };
            out.push_str(&format!(", {mark}{row}"));
        }
        Ok(out)
    }))
}

fn list_rows(app: &Application, list: NodeId) -> Outcome<String> {
    let (rows, view) = app.list_rows(list)?;
    let mut out = format!("{} rows, {}-{} in view", rows.count, view.start, view.end);
    let nodes = app.children(list)?;
    for place in view {
        let node = rows.places.iter().position(|other| *other == place);
        let text = match node.and_then(|node| nodes.get(node)) {
            Some(node) => app.property(*node, PropertyId::Text)?,
            None => Value::String("?".to_owned()),
        };
        if let Value::String(text) = text {
            out.push_str(&format!(", {place}={text}"));
        }
    }
    Ok(out)
}

/// The value of a property as Rust shows it, until the next call on this thread.
///
/// # Safety
///
/// `name` is a string that ends with a NUL.
#[unsafe(no_mangle)]
unsafe extern "C" fn nva_test_property(node: u64, name: *const c_char) -> *const c_char {
    // SAFETY: the caller has promised a string.
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    shown(with_node(node, |app, node| {
        let properties = app.core.kind(node)?.properties();
        let property = properties.iter().find(|property| property.name() == name);
        Ok(match property {
            Some(property) => format!("{:?}", app.core.property(node, *property)?),
            None => "no such property".to_owned(),
        })
    }))
}

/// A node and all that is in it, in the same way: the kind, the properties that
/// do not have their default, the events that have a handler, the context menu, the children.
#[unsafe(no_mangle)]
extern "C" fn nva_test_describe(node: u64) -> *const c_char {
    shown(with_node(node, |app, node| {
        let mut out = String::new();
        describe(&app.core, node, &mut out)?;
        Ok(out)
    }))
}

fn describe(app: &Application, node: NodeId, out: &mut String) -> Outcome<()> {
    let kind = app.kind(node)?;
    out.push_str(kind.name());
    for property in kind.properties() {
        let value = app.property(node, *property)?;
        if value != property.default_value() {
            out.push_str(&format!(" {}={value:?}", property.name()));
        }
    }
    for event in kind.events() {
        if app.has_handler(node, event.kind)? {
            out.push_str(&format!(" +{}", event.kind.name()));
        }
    }
    if let Some(menu) = app.context_menu(node)? {
        out.push_str(" context_menu=");
        describe(app, menu, out)?;
    }
    let children = app.children(node)?;
    if !children.is_empty() {
        out.push('(');
        for (index, child) in children.into_iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            describe(app, child, out)?;
        }
        out.push(')');
    }
    Ok(())
}

/// The capabilities of the platform, in the same way.
#[unsafe(no_mangle)]
extern "C" fn nva_test_capabilities(app: u64) -> *const c_char {
    let app = application::of_handle(app);
    shown(app.map(|app| format!("{:?}", app.core.backend_info().capabilities)))
}

/// Whether the platform has given a node the keyboard focus.
#[unsafe(no_mangle)]
extern "C" fn nva_test_is_focused(node: u64) -> i32 {
    export(c"nva_test_is_focused", node, move || {
        with_node(node, |app, node| {
            Ok(app.core.observe(node)?.is_some_and(|seen| seen.focused))
        })
    })
}

/// The child of a node at a place, such as a column of a Table, for a test that has no
/// handle to it. 0 if there is none.
#[unsafe(no_mangle)]
extern "C" fn nva_test_child(node: u64, index: usize) -> u64 {
    export(c"nva_test_child", node, move || {
        let (app, node) = application::of_node(node)?;
        let child = app.core.children(node)?.into_iter().nth(index);
        Ok(child.map_or(0, |child| handle::from_node(app.number, child)))
    })
}

/// Whether the user has to scroll to see anything of a node.
#[unsafe(no_mangle)]
extern "C" fn nva_test_is_out_of_view(node: u64) -> i32 {
    export(c"nva_test_is_out_of_view", node, move || {
        with_node(node, |app, node| Ok(app.core.is_out_of_view(node)?))
    })
}

/// Whether the platform does not have the kind of a node yet, or does not open the context
/// menu that it has.
#[unsafe(no_mangle)]
extern "C" fn nva_test_is_unfinished(node: u64) -> i32 {
    export(c"nva_test_is_unfinished", node, move || {
        with_node(node, |app, node| {
            let backend = app.core.backend_info().name;
            let has_menu = app.core.context_menu(node)?.is_some();
            Ok(app.core.kind(node)?.unfinished().contains(&backend)
                || has_menu && nativane_core::WITHOUT_CONTEXT_MENUS.contains(&backend))
        })
    })
}

/// A bug in the library.
#[unsafe(no_mangle)]
extern "C" fn nva_test_panic(node: u64) -> i32 {
    export(c"nva_test_panic", node, move || {
        with_node(node, |_, _| -> Outcome<()> {
            panic!("as the test wants it")
        })
    })
}

/// The same in the next turn.
#[unsafe(no_mangle)]
extern "C" fn nva_test_panic_in_turn(app: u64) -> i32 {
    export(c"nva_test_panic_in_turn", app, move || {
        let poster = application::poster(app)?;
        let posted = poster.post(|_| panic!("as the test wants it"));
        posted.map_err(|_| application::ended())
    })
}

fn shown(text: Outcome<String>) -> *const c_char {
    thread_local! {
        static LAST: RefCell<CString> = RefCell::default();
    }
    let text = text.unwrap_or_else(|failure| failure.message);
    LAST.with_borrow_mut(|last| {
        *last = CString::new(text).unwrap_or_default();
        last.as_ptr()
    })
}

/// What only a platform without a screen has.
#[cfg(all(
    feature = "headless",
    not(any(
        all(target_os = "linux", feature = "gtk"),
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    ))
))]
mod headless {
    use super::*;

    /// Puts a text on the clipboard, as another program does. With a reason the platform
    /// refuses the clipboard from then on, until a call without one.
    ///
    /// # Safety
    ///
    /// `text` is a string that ends with a NUL, and `refusal` is one or NULL.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn nva_test_set_clipboard(
        app: u64,
        text: *const c_char,
        refusal: *const c_char,
    ) -> i32 {
        // SAFETY: the caller has promised a string.
        let text = unsafe { Text::new(text, usize::MAX) };
        // SAFETY: the same, unless it is NULL.
        let refusal = (!refusal.is_null()).then(|| unsafe { Text::new(refusal, usize::MAX) });
        export(c"nva_test_set_clipboard", app, move || {
            let app = application::of_handle(app)?;
            let headless = app.platform.headless();
            headless.set_clipboard(text.read()?);
            headless.refuse_clipboard(refusal.as_ref().map(Text::read).transpose()?);
            Ok(())
        })
    }

    /// The text on that clipboard, until the next call on this thread.
    #[unsafe(no_mangle)]
    extern "C" fn nva_test_clipboard(app: u64) -> *const c_char {
        let app = application::of_handle(app);
        shown(app.map(|app| app.platform.headless().clipboard()))
    }
}
