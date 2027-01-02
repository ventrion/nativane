//! The AppKit backend of Nativane: every control is one of macOS, placed at the
//! frames that the core computes. On other systems this crate is empty.
#![cfg_attr(
    target_os = "macos",
    doc = r#"
An application calls [`run`] on the main thread. AppKit owns the loop:

```no_run
use nativane_core::{PropertyId, WidgetKind};

nativane_appkit::run(|app| {
    let window = app.create(WidgetKind::Window)?;
    let label = app.create(WidgetKind::Label)?;
    app.set(label, PropertyId::Text, "Hello")?;
    app.append(window, label)?;
    Ok(())
})?;
# Ok::<(), nativane_appkit::RunError>(())
```

[`application`] is for a program that runs `NSApplication` itself.

# Behaviour

| Kind | Control |
|---|---|
| Window | `NSWindow` with a title bar |
| Dialog | a sheet of the one that is in front of its window, or of that, with its `title` in bold above its child |
| Message | a sheet like a Dialog, built like an `NSAlert`: the icon of the application, its `title` in bold, its `text`, and its buttons as `NSButton` |
| OpenDialog, SaveDialog | `NSOpenPanel`, `NSSavePanel`: a sheet like a Dialog, with its `title` as the message in it |
| Column, Row, Grid | none: the controls in it are in the content view of the window |
| Label | `NSTextField`, not editable |
| Button | `NSButton` |
| TextInput | `NSTextField` with one line |
| TextArea | `NSTextView` in an `NSScrollView` |
| Checkbox | `NSButton`, as `checkboxWithTitle` makes it |
| Toggle | a label and an `NSSwitch` in one view |
| Select | `NSPopUpButton` |
| RadioGroup | `NSView` with a radio `NSButton` for each option |
| Slider | `NSSlider` |
| ProgressBar | `NSProgressIndicator` |
| Image | a view in which the backend draws what Image I/O has decoded |
| Separator | `NSBox` of the type separator |
| ScrollView | `NSScrollView` |
| Tabs | `NSSegmentedControl` over the edge of an `NSTabView` without tabs, which draws the box around the page |
| Tab | `NSView` with what is on the page, beside the view of its Tabs |
| List | `NSScrollView`, with a view around each row that there is |
| Table | `NSTableView` in an `NSScrollView`, with views for the rows in view alone |
| TableColumn | `NSTableColumn`: its frame is that of its header |
| Menu, MenuItem | an `NSMenuItem` in the menu bar of macOS while the window is in front; a Separator in a Menu is one too |
| NativeHost | `NSView` around the view that [`attach`] puts there |

A TextInput does what every text field of macOS does: Tab and `focus` select its text,
pasted line breaks become spaces, and text replacements and spelling corrections are
those of the user's settings. What an input method is still composing is no part of the
`value`, and becomes one when the user does something else in the window, such as a
click on a Button.

A TextArea takes the text as it is typed and pasted, whatever the settings of the user
say of substitutions and corrections. Control or Option with Return begins a line like
Return alone, Tab leaves the text, and Page Up and Down, Home and End scroll it without
moving the caret.

The frame of a control is its alignment rectangle, so what one sees of it without
its shadow. Dark mode and the accent colour are AppKit's own business. ADR 0018 has
the reasons.

A logical pixel is a point. The edges of a frame are rounded to the pixels of the
screen, not its size, so neighbours neither overlap nor drift apart. No window and
no control is wider or higher than 10,000 points. What a ScrollView scrolls may be
16,777,216 long, and the rows of a List 33,554,432.

Tab reaches every TextInput, TextArea, Table and List, but a Button, Checkbox, Toggle, Slider, Select,
RadioGroup or the row of tabs only with the setting "Keyboard navigation" of macOS, and Space presses
the one that has the focus, or chooses the option of a RadioGroup that has it. Return
does so too, but not in a RadioGroup, which is the backend's doing: elsewhere on macOS
it presses the default button. [`focus`](nativane_core::Application::focus)
works with and without the setting. With it, Tab also stops at a ScrollView in which
nothing takes the focus. Page Up and Down, Home, End and the arrows scroll the ScrollView
around a control that has no use for them.

A sheet has no title bar. AppKit shows one sheet of a window at a time, so a Dialog
that is opened while another one is there is a sheet of that, and is put up again on
the window when the first one goes. A primary Button has the key equivalent Return,
which gives it its colour, in the window that has the keyboard only. It never answers
to it, as the core says which Button Return presses.

In a window of a program, see [`widget`], a primary Button has the accent colour instead, as
the default button is that of the program, and a Dialog is a sheet of that window.

A dialog for files offers the files with one of its `extensions` and all folders, and adds
the first one to a name without any before macOS asks whether to replace a file. A process
of macOS draws the panel.

Menus are as macOS has them: `about`, `settings` and `quit` are in the menu of the
application. "Edit" and "Window" of macOS stay, "Edit" behind the first Menu, unless a Menu
has an item with the role `copy`. A program with a bar of its own gets it back while no
Window with Menus is in front.

A context menu opens for the right button, and for the left one with Ctrl, which then does
nothing else. The window looks at such a click before AppKit gives it to a control. What is
in it stays there, also `about`, `settings` and `quit`. The view in a NativeHost gets the
click first, and the menu opens if it hands that on, as every `NSView` does by itself.

With the environment variable `NATIVANE_BACKGROUND=1` the windows open behind those
of other applications and never take the keyboard from them, for tests and tools. What the
application copies and pastes then goes to a clipboard of this process alone, and that of
the user is neither changed nor read.

The clipboard is used on a thread of its own, as macOS may ask the user before a program
reads what another one has put there, and the call waits for the answer. Refused, the
application gets an empty text. macOS keeps a text that was copied after the application has
ended, which waits for that thread for two seconds at most.

A root that is no Window (`add_root`) is not shown. [`widget`] puts the content of a Window
into a window of the program.
"#
)]
#![cfg(target_os = "macos")]

mod backend;
mod context_menu;
mod controls;
mod dialog;
mod embedded;
mod event_loop;
mod files;
mod focus;
mod groups;
mod host;
#[cfg(feature = "host-input")]
mod host_input;
mod image;
mod keys;
mod list;
mod menu;
mod menu_bar;
mod message;
mod presence;
mod radio;
mod scale;
mod scroll;
mod sys;
mod table;
mod tabs;
mod text;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use nativane_core::{Application, BackendError, NodeId, TurnError, UsageError};
use objc2::MainThreadMarker;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSView;

pub use backend::{AppKit, AppKitBackend};
/// The crates with the types of AppKit, such as that of [`AppKit::window`], and with
/// what they are made of. They have the features for this backend and for the usual
/// views that an application may want to host. For a class that is missing, a program
/// depends on `objc2-app-kit` itself, in the same version, with the feature that has the
/// name of the class.
pub use {objc2, objc2_app_kit, objc2_foundation};

/// Why [`run`] ended with an error.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The backend could not be built, for example on another thread than the main
    /// one.
    #[error(transparent)]
    Backend(#[from] BackendError),
    /// The closure that builds the user interface failed.
    #[error("cannot build the user interface: {0}")]
    Build(Box<dyn std::error::Error + Send + Sync>),
    /// A turn failed. The first such error is returned. All but a failure of
    /// `apply` leave the application running, and are also printed to stderr
    /// when they happen.
    #[error(transparent)]
    Turn(#[from] TurnError),
}

/// Makes an application with an AppKit backend, on the main thread. Turns run
/// while the main run loop runs in one of its common modes: [`run_application`]
/// does that until the application is finished.
///
/// A program that runs the loop itself has its turns run when the loop is about to
/// sleep and when a run of it ends, so also if it polls and never sleeps.
/// A program that runs `NSApplication` itself keeps its own activation policy, delegate,
/// and menu while no Window with Menus is in front. A panic of a handler does not leave its loop: it is only printed,
/// as Rust does with every panic.
///
/// The windows of an application go when it is dropped.
pub fn application() -> Result<(Application, AppKit), BackendError> {
    let mut handle = None;
    let app = Application::new(|sink| {
        let backend = AppKitBackend::new(sink)?;
        handle = Some(backend.handle());
        Ok(backend)
    })?;
    // `Application::new` has called the closure if it succeeded.
    let handle = handle.ok_or_else(|| BackendError::new("no backend was built"))?;
    Ok((app, handle))
}

/// Puts a view of the application into a NativeHost, in place of the one it has, with
/// which [`detach`] is done first. It may be called at any time after the node was
/// created, also before a turn has shown it, and in a handler. The view is in the
/// NativeHost at once, or as soon as the node is in a Window.
///
/// The host has one strong reference to the view until it lets it go, and the
/// application may have others. Its events, looks and focus are the application's:
///
/// - Tab goes through all in it that take the focus from it, in the order of the views,
///   or in the one that the application has set with `nextKeyView`.
/// - What it draws beyond its frame is seen, such as the ring around a text field that
///   has the focus. A view that is not to do that has `clipsToBounds`.
/// - AppKit has no disabled views. In a host that is disabled, mouse and keyboard do
///   not reach the view, but it looks as before.
///
/// **The size.** The view gets the frame of the node. Its natural size is what AppKit
/// knows of it: the one that its constraints give it (`fittingSize`), or its
/// `intrinsicContentSize`. In a direction in which it has neither, it is the size that
/// it has when it is attached. When it wants another one, the layout follows with the
/// next turn, also without `invalidateIntrinsicContentSize`.
///
/// Once it is detached, or the node is destroyed, or the application has ended, the
/// view is in no other one again. A view that the application takes out itself
/// (`removeFromSuperview`) is detached by that.
///
/// ```no_run
/// # fn build(app: &nativane_core::Application) -> Result<(), Box<dyn std::error::Error>> {
/// use nativane_appkit::objc2::MainThreadMarker;
/// use nativane_appkit::objc2_app_kit::NSTextField;
///
/// let main = MainThreadMarker::new().ok_or("not on the main thread")?;
/// let host = app.create(nativane_core::WidgetKind::NativeHost)?;
/// nativane_appkit::attach(app, host, &NSTextField::new(main))?;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Nothing changes if the node is no NativeHost of the application, if the application
/// has another backend, or if the view cannot be hosted: one that is in another view or
/// is the control of a node.
pub fn attach(app: &Application, host: NodeId, view: &NSView) -> Result<(), UsageError> {
    host::attach(app, host, view)
}

/// Takes the view out of a NativeHost and returns it, if there is one.
pub fn detach(app: &Application, host: NodeId) -> Result<Option<Retained<NSView>>, UsageError> {
    host::detach(app, host)
}

/// Makes a Window an embedded one, and returns the view that shows its content: every time the
/// same one. The program puts it into its own window, with a frame or with constraints.
///
/// Ask for it before the turn that would show the Window, so while the user interface is built
/// or in the handler that makes the Window.
///
/// - **Size.** With constraints the content has its natural size where there is room
///   (`intrinsicContentSize`, with the priorities 250), and not less than the least one, as
///   strongly as a control of AppKit (750). The height follows the width that the view has. In
///   no other view it has its natural size as its frame; a program that sets frames asks
///   `intrinsicContentSize`, which goes by the width of the frame.
/// - **Tab** goes in and out at the place of the view in the order that the window around has:
///   by `nextKeyView`, or by the places of the views if the window finds its order itself.
/// - **The end.** The view belongs to the program. When nobody holds it any more, as after the
///   end of the window that it is in, the Window closes, and its handlers of `closed` run in
///   the next turn. When the Window goes first, the view stays, empty. A window that is only
///   closed and still held keeps the page.
///
/// ```no_run
/// # fn around(page: &nativane_appkit::objc2_app_kit::NSView) -> Result<(), Box<dyn std::error::Error>> {
/// use nativane_core::WidgetKind;
///
/// let page = page.retain();
/// let running = nativane_appkit::start(move |app| {
///     let window = app.create(WidgetKind::Window)?;
///     let button = app.create(WidgetKind::Button)?;
///     app.append(window, button)?;
///     let widget = nativane_appkit::widget(app, window)?;
///     widget.setFrame(page.bounds());
///     page.addSubview(&widget);
///     Ok(())
/// })?;
/// // Before a loop that the program ends itself:
/// running.quit();
/// # use nativane_appkit::objc2::Message as _;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// The node is no Window, the Window is shown in a window of its own already, nobody holds its
/// view any more, or the application has another backend. Nothing changes then.
pub fn widget(app: &Application, window: NodeId) -> Result<Retained<NSView>, UsageError> {
    embedded::widget(app, window)
}

/// The same for a caller that does not own a reference from the first moment, as one that gets
/// a bare pointer: the view keeps itself until it is in another view for the first time, or the
/// Window has gone.
pub fn widget_to_place(app: &Application, window: NodeId) -> Result<Retained<NSView>, UsageError> {
    embedded::widget_to_place(app, window)
}

thread_local! {
    /// What [`start`] has started. This is what keeps it.
    static STARTED: RefCell<HashMap<u64, Started>> = RefCell::default();
}

/// An application that runs in the loop of a program.
struct Started {
    /// Before the application, which they may still use.
    at_end: Vec<Box<dyn FnOnce()>>,
    /// Drops the application. Until the end.
    end: Option<Box<dyn FnOnce()>>,
}

impl Started {
    fn end(mut self) {
        let at_end = std::mem::take(&mut self.at_end);
        at_end.into_iter().for_each(|work| work());
        if let Some(end) = self.end.take() {
            end();
        }
    }
}

/// The thread ends, or the process, and the application still runs. AppKit bears no more calls
/// then.
impl Drop for Started {
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            std::mem::forget((end, std::mem::take(&mut self.at_end)));
        }
    }
}

/// Builds an application within a program that has windows and a loop of its own, on the main
/// thread, and returns after the first turn. The application goes on until its last Window has
/// closed or [`quit`](Running::quit) ends it, whether the handle is kept or not. The program
/// around it goes on after that.
///
/// The run loop of the main thread runs the turns, in all its common modes: also while a menu is
/// open, the border of a window is dragged, or a modal window is shown. `NSApplication` keeps
/// its delegate, its activation policy and its menu. A program with a class of its own for
/// `NSApplication` makes that before the call.
///
/// The keys and clicks for an embedded Window are found with a local monitor of `NSEvent`, so
/// they have to go through `NSApplication`, as they do in every usual loop.
///
/// When `NSApplication` is about to end the process (`terminate`), the application ends as with
/// `quit`, but not out of a handler of the application itself, after which nothing runs any
/// more. A program that ends its loop in another way calls `quit` itself.
///
/// A panic of a handler does not leave the loop: it is only printed.
pub fn start(
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<Running, RunError> {
    // The pool of the program may not be emptied before it ends, and views that were let go
    // would be held by it.
    autoreleasepool(|_| {
        let (app, appkit) = application_within()?;
        build(&app).map_err(RunError::Build)?;
        Ok(start_application(&appkit, move || drop(app)))
    })
}

/// Makes an application like [`application`] for [`start_application`]: the loop is that of
/// the program, and the end of `NSApplication` ends it.
pub fn application_within() -> Result<(Application, AppKit), BackendError> {
    let (app, appkit) = application()?;
    appkit.be_guest();
    Ok((app, appkit))
}

/// What [`start`] does for an application that [`application_within`] has made and that has
/// its user interface already. `end` drops the application, and is called when that is
/// finished, which may be before this returns. The caller keeps it until then.
pub fn start_application(appkit: &AppKit, end: impl FnOnce() + 'static) -> Running {
    let started = Started {
        at_end: Vec::new(),
        end: Some(Box::new(end)),
    };
    let id = appkit.after_turns(|id, is_over| {
        if is_over {
            end_started(id);
        }
    });
    if let Some(id) = id {
        STARTED.with_borrow_mut(|all| all.insert(id, started));
    }
    // So the views know what size they need.
    autoreleasepool(|_| appkit.run_turns_now());
    let appkit = appkit.clone();
    Running { appkit, id }
}

/// Ends what was started, if that has not happened yet.
fn end_started(id: u64) {
    // No borrow is held while anything of the application runs.
    let started = STARTED.try_with(|all| all.borrow_mut().remove(&id));
    if let Some(started) = started.ok().flatten() {
        started.end();
    }
}

/// An application that [`start`] has started. Clones refer to the same one.
#[derive(Clone)]
pub struct Running {
    appkit: AppKit,
    id: Option<u64>,
}

impl Running {
    /// The side of AppKit of it, for the errors of its turns.
    pub fn appkit(&self) -> &AppKit {
        &self.appkit
    }

    /// Whether it has not ended yet.
    pub fn is_running(&self) -> bool {
        let has = |id| STARTED.try_with(|all| all.borrow().contains_key(&id));
        self.id.is_some_and(|id| has(id).unwrap_or(false))
    }

    /// Calls `work` when the application ends, after the handlers of `closed`. Of one that
    /// has ended already it is dropped.
    pub fn at_end(&self, work: impl FnOnce() + 'static) {
        // Fails only while the thread ends, and `work` is dropped, as after the end.
        let _ = STARTED.try_with(|all| {
            let mut all = all.borrow_mut();
            if let Some(started) = self.id.and_then(|id| all.get_mut(&id)) {
                started.at_end.push(Box::new(work));
            }
        });
    }

    /// Ends the application as [`Application::quit`] does, and at once: the handlers of
    /// `closed` have run when this returns. Within a turn, as in a handler, they run after
    /// that. Does nothing the second time.
    pub fn quit(&self) {
        self.appkit.quit_now();
    }

    /// Ends the application without another turn, so no handler of `closed` runs. Not within
    /// a turn.
    pub fn abandon(&self) {
        self.id.into_iter().for_each(end_started);
    }
}

/// Runs an application: `build` creates the user interface, and the call returns
/// when the application is finished, which it is when its last window has closed.
/// The process goes on, and may run another one.
pub fn run(
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<(), RunError> {
    let (app, appkit) = application()?;
    build(&app).map_err(RunError::Build)?;
    run_application(&app, &appkit)
}

/// The loop of [`run`] for an application that [`application`] has made and that
/// has its user interface already: `NSApplication::run`. Returns when it is
/// finished, and at once if it is. It is not for a program whose `NSApplication`
/// runs already.
///
/// It gives the process what a program without a bundle lacks: a place in the
/// Dock, a menu bar and a delegate. What there is of these stays as it is.
///
/// "Quit" in the menu, in the Dock and at the end of the session asks every window
/// to close, as the user does with its button. Without a window, as before the
/// first one, it ends the application like [`Application::quit`]. The process is
/// never ended, so macOS takes a logout or shutdown for refused: it **stops at a
/// running application**, also at one that closes all its windows for it, and the
/// user has to ask again.
///
/// Whoever calls `stop` on
/// `NSApplication` ends the application like [`Application::quit`].
///
/// A panic of a handler leaves this function, also if it has happened while AppKit
/// runs a loop of its own, as when the user resizes a window: then once that ends.
pub fn run_application(app: &Application, appkit: &AppKit) -> Result<(), RunError> {
    run_until(app, appkit, || false)
}

/// [`run_application`] in steps, for a program that has a loop of its own: `NSApplication::run`
/// until a turn has run, or for at most `timeout` if there is none. Returns whether the
/// application goes on. The error is the first one of a turn, as that of `run_application`,
/// and comes with the end.
pub fn step_application(
    app: &Application,
    appkit: &AppKit,
    timeout: Option<Duration>,
) -> Result<bool, RunError> {
    let main = main_thread()?;
    presence::prepare(main);
    if event_loop::step(main, app, || appkit.is_over(app), timeout) {
        return Ok(true);
    }
    first_error(appkit).map(|()| false)
}

/// What is returned at the end.
fn first_error(appkit: &AppKit) -> Result<(), RunError> {
    let first = appkit.take_errors().into_iter().next();
    first.map_or(Ok(()), |error| Err(error.into()))
}

/// The same, but returns as soon as `is_done` returns `true` as well. It is asked
/// whenever the loop is about to sleep. For tests.
pub fn run_until(
    app: &Application,
    appkit: &AppKit,
    mut is_done: impl FnMut() -> bool,
) -> Result<(), RunError> {
    let main = main_thread()?;
    presence::prepare(main);
    event_loop::run(main, app, || appkit.is_over(app) || is_done());
    first_error(appkit)
}

fn main_thread() -> Result<MainThreadMarker, BackendError> {
    let message = "AppKit works on the main thread of the process only";
    MainThreadMarker::new().ok_or_else(|| BackendError::new(message))
}
