//! The Win32 backend of Nativane: every control is one of Windows, placed at the
//! frames that the core computes. On other systems this crate is empty.
#![cfg_attr(
    windows,
    doc = r#"
An application calls [`run`], which owns the message loop:

```no_run
use nativane_core::{PropertyId, WidgetKind};

nativane_win32::run(|app| {
    let window = app.create(WidgetKind::Window)?;
    let label = app.create(WidgetKind::Label)?;
    app.set(label, PropertyId::Text, "Hello")?;
    app.append(window, label)?;
    Ok(())
})?;
# Ok::<(), nativane_win32::RunError>(())
```

[`start`] is for a program with windows and a message loop of its own, and [`widget`]
gives it the window that it puts into one of them.

# Behaviour

| Kind | Control |
|---|---|
| Window | a window with a frame and a title bar |
| Dialog | the same without the buttons to minimize and maximize it, with the window of its owner as its owner |
| Message | a window with an owner, built like a task dialog: two `STATIC`, and a `BUTTON` for each answer. A text that is higher than the screen is in an `EDIT` that scrolls it |
| OpenDialog, SaveDialog | the common item dialogs, `IFileOpenDialog` and `IFileSaveDialog`, each on a thread of its own |
| Column, Row, Grid | none: the controls in it are in the window itself, or in the ScrollView |
| Label | `STATIC` |
| Button | `BUTTON` |
| TextInput | `EDIT` with one line |
| TextArea | `EDIT` with several lines; another `wrap` makes a new one |
| Checkbox | `BUTTON` with `BS_AUTOCHECKBOX` |
| Toggle | the same, drawn here like the switch in the settings of Windows |
| Select | `COMBOBOX` with `CBS_DROPDOWNLIST` |
| RadioGroup | a window that UI Automation is told is a group, with a `BUTTON` with `BS_RADIOBUTTON` for each option |
| Slider | a trackbar, `msctls_trackbar32` |
| ProgressBar | `msctls_progress32`, a marquee when indeterminate |
| Image | `STATIC`, in which the backend draws what the Windows Imaging Component has decoded and scaled |
| Table | a list view in report mode, `SysListView32`, that knows only the number of its rows (`LVS_OWNERDATA`) |
| TableColumn | none: its heading is an item in the header of the list view |
| Tabs | a tab control, `SysTabControl32`, drawn here where it is dark |
| Tab | a window around the page, which cuts it off. Only that of the page that is chosen is shown |
| ScrollView | a window with the scroll bar of Windows, and what it scrolls in it |
| List | the same, with a window around each row that there is, which cuts it off and says its place to screen readers |
| Separator | `STATIC`, drawn here with the edge that Windows etches, or one dim line where it is dark |
| Menu | a menu of Windows, `HMENU`: the first ones are in the bar of the window |
| MenuItem | an entry in it; a Separator in a Menu is one too |
| NativeHost | a window around the one given to [`attach`]; empty it has the size zero |

The controls have the current look, version 6 of the Common Controls, without a
manifest of the application. So have those that an application or the library of an
extension makes itself: on the thread of an [`application`] from then on, and within a
program with a loop of its own while the interface is built by [`start`] and in turns. The user's font, dark mode and contrast themes are
followed, also while the application runs. ADR 0017 has the reasons.

Each window has the scale of its monitor. The edges of a frame are rounded to
physical pixels, not its size, so neighbours neither overlap nor drift apart. No
control is wider or higher than 16,384 physical pixels, and none is further than
32,768 from the corner of its window. A control is cut off at its frame. What is
scrolled may be 16,777,216 logical pixels long; what is out of view has its control
just outside of the view.

Tab moves the focus in the order of the tree, and Enter presses the focused
Button, as Space does, or submits the focused TextInput, or starts a new line in a TextArea. In a Table the core says
what Enter does. The arrow keys move
the focus too, except in a TextInput, a TextArea, a Slider or a Table, as in the dialogs of
Windows. Page Up
and Down, Home and End scroll the ScrollView around a control that has no use for
them. One in which nothing takes the focus takes it itself. The backend asks the
control with the focus whether it wants Enter or Escape, as the dialogs of Windows
do, and presses the primary Button or closes the Dialog itself. It disables the
windows behind a Dialog, and enables the next one before the Dialog goes. Ctrl with
Tab, Page Up or Page Down shows another page of the Tabs that the focus is in, as in
the property sheets of Windows.

The clipboard is used on a thread of its own as well, as only one program at a time can
have it. While another one does, the thread tries again for a second. A text that was
copied stays after the end of the application, which waits for that thread for two seconds
at most.

A dialog for files runs on a thread of its own, on which nothing of the application is
called. Windows ties the input of a window to that of its owner, also across threads. One
that is still closing when the application goes is waited for, for two seconds at most.

Menus are as Windows has them: a bar without room breaks into lines, a Separator shows
wherever it is, and a menu that is open changes at once, but closes when the menu of an
entry in it goes away. The names of keys are those of the keyboard, such as "Strg". The
role `quit` is "Exit", with Ctrl+Q. The documentation of Windows has nothing about dark
menus, so where applications are dark the backend draws the entries. An item has its
shortcut before a control in a NativeHost gets the key, but for those that the control
keeps, as nobody can ask it. What an editing role can do there is only known of
controls that answer the messages of a text field; for others it is enabled.

A context menu opens for a right click, the menu key and Shift+F10, where Windows asks for
one with `WM_CONTEXTMENU`. A text field and a widget in a NativeHost answer that first.

With the feature `host-input`, which the inspection switches on, the widget in a
NativeHost can be given the pointer and keys of a user: messages that are posted to its
window, for which a hook lends this thread the keys that belong to them. Nothing of it
leaves the thread, and the real pointer and keys stay as they are.

The Windows Imaging Component does not look at the colour profile of a picture. The mouse
goes through an Image to what is behind it, as through a Label.

Windows strings cannot hold the character U+0000; it is shown as U+FFFD.

A root that is no Window (`add_root`) is not shown: embedding it in a foreign
window has no API yet. An `accessible_label` or `accessible_description` of a
Column, Row or Grid reaches nobody, as it has no control.
"#
)]
#![cfg(windows)]

mod backend;
mod clicks;
mod context_menu;
mod controls;
mod dialog;
mod embedded;
mod ending;
mod event_loop;
mod files;
mod focus;
mod groups;
mod host;
#[cfg(feature = "host-input")]
mod host_input;
mod image;
mod list;
mod menu;
mod message;
mod radio;
mod ranges;
mod scale;
mod scroll;
mod sys;
#[cfg(windows)]
mod table;
mod tabs;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE;
use nativane_core::{Application, BackendError, InputSink, NodeId, TurnError, UsageError};

pub use backend::{Win32, Win32Backend};
pub use embedded::Sizes;
pub use sys::SIZE_CHANGED;
/// The crate with the types of Windows, such as that of [`Win32::handle`].
pub use windows;

/// Why [`run`] ended with an error.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The backend could not be built, for example on a Windows that is too old.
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

/// Makes an application with a Win32 backend. Its windows belong to the calling
/// thread, which can be any. Turns run while the thread handles its messages:
/// [`run_application`] does that until the application is finished.
///
/// A program with a loop of its own calls [`start`] instead.
///
/// From now on the windows of this thread have the scale of their monitor
/// (awareness "per monitor", version 2), also those of others. It stays so.
///
/// The windows of an application go when it is dropped.
pub fn application() -> Result<(Application, Win32), BackendError> {
    application_with(Win32Backend::new)
}

fn application_with(
    make: impl FnOnce(InputSink) -> Result<Win32Backend, BackendError>,
) -> Result<(Application, Win32), BackendError> {
    let mut handle = None;
    let app = Application::new(|sink| {
        let backend = make(sink)?;
        handle = Some(backend.handle());
        Ok(backend)
    })?;
    // `Application::new` has called the closure if it succeeded.
    let handle = handle.ok_or_else(|| BackendError::new("no backend was built"))?;
    Ok((app, handle))
}

/// Puts a window of the application into a NativeHost, in place of the one it has,
/// with which [`detach`] is done first. It may be called at any time after the node
/// was created, also before a turn has shown it, and in a handler. The window is in
/// the NativeHost at once, or as soon as the node is in a Window.
///
/// It has to be a child window of this thread that is in no other: made with the
/// style `WS_CHILD` and with `HWND_MESSAGE` for its parent, as [`control`] does.
/// These are its own business too, as in a dialog:
///
/// - It is shown if it has the style `WS_VISIBLE`.
/// - Tab stops at what has the style `WS_TABSTOP`, and goes into a window with
///   controls in it if that has the extended style `WS_EX_CONTROLPARENT`.
/// - What a control tells the window that it is in, such as `WM_NOTIFY` and
///   `WM_COMMAND`, comes back to the control itself, with `OCM__BASE` added to the
///   number of the message. `SetWindowSubclass` gets hold of it there. Text fields
///   and most of the common controls tell the window that they were made in,
///   whichever they are in later. [`control`] makes them in one that passes this
///   on. What one tells that the application has made with `HWND_MESSAGE` for its
///   parent reaches nobody, and one made in a window of the application tells that
///   window.
/// - A control without a font of its own (`WM_SETFONT`) has that of the other
///   controls, at the scale of the monitor.
///
/// **The size.** The window gets the frame of the node. A window cannot say how
/// large it wants to be, so its natural size is the one that it has when it is
/// attached, and whenever somebody but the backend gives it another
/// (`SetWindowPos`), it is that one, and the layout follows.
///
/// **The window belongs to the application.** Once it is detached, or the node is
/// destroyed, or the application has ended, it is a child of `HWND_MESSAGE` again,
/// until the application attaches it again or destroys it. A window that the
/// application destroys or takes away with `SetParent` is detached by that.
///
/// ```no_run
/// # fn build(app: &nativane_core::Application) -> Result<(), Box<dyn std::error::Error>> {
/// use nativane_win32::windows::Win32::UI::WindowsAndMessaging::WS_TABSTOP;
///
/// let host = app.create(nativane_core::WidgetKind::NativeHost)?;
/// let calendar = nativane_win32::control("SysMonthCal32", "", WS_TABSTOP, 230.0, 165.0)?;
/// nativane_win32::attach(app, host, calendar)?;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Nothing changes if the node is no NativeHost of the application, if the
/// application has another backend, or if the window cannot be hosted: one that is
/// gone or belongs to another thread, that is no child window, has a parent
/// already, or is the control of a node.
///
/// Windows belong to the UI thread, as the application does:
///
/// ```compile_fail,E0277
/// # use nativane_core::{Application, NodeId};
/// # use nativane_win32::windows::Win32::Foundation::HWND;
/// fn attach_elsewhere(app: Application, host: NodeId, window: HWND) {
///     std::thread::spawn(move || nativane_win32::attach(&app, host, window));
/// }
/// ```
pub fn attach(app: &Application, host: NodeId, window: HWND) -> Result<(), UsageError> {
    host::attach(app, host, window)
}

/// Takes the window out of a NativeHost and returns it, if there is one. It is in no
/// window then, and not seen.
pub fn detach(app: &Application, host: NodeId) -> Result<Option<HWND>, UsageError> {
    host::detach(app, host)
}

/// Makes a control of Windows for [`attach`]: a window of a class that is
/// registered, such as `SysMonthCal32`, with the styles of the class that are given
/// here. It has the current look without a manifest of the application, is a
/// visible child of `HWND_MESSAGE`, and has this size in logical pixels. It belongs
/// to the application, which destroys it with `DestroyWindow`.
///
/// The class is one of Windows or of comctl32, or one that the program has
/// registered with its own module (`GetModuleHandleW(NULL)`). A class that another
/// DLL registers has to be `CS_GLOBALCLASS`.
///
/// Call it when there is an [`application`], so that Windows does not enlarge the
/// picture of the control. A class of the application that needs a parameter
/// (`lpCreateParams`) gets none: call `CreateWindowExW` for such a one.
pub fn control(
    class: &str,
    text: &str,
    style: WINDOW_STYLE,
    width: f64,
    height: f64,
) -> ::windows::core::Result<HWND> {
    sys::create_free_control(class, text, style, |dpi| {
        let scale = scale::Scale::of(dpi);
        (scale.up(width), scale.up(height))
    })
}

/// The window of an embedded Window: a program puts it into a window of its own with
/// `SetParent`, and gives it its place, best whenever that gets `WM_SIZE`. The Window is
/// shown there instead of in one that the backend makes. Every call returns the same one.
///
/// Call it before the turn that shows the Window, best while the interface is built. What
/// comes back is a visible child window in no other window yet, with `HWND_MESSAGE` for its
/// parent. After [`start`] it has the natural size of its content.
///
/// It belongs to the program and ends with the window around it, or with `DestroyWindow`.
/// Then the Window closes, with `closed` and without `close_requested`. When the Window goes
/// first the window stays, empty, and the program destroys it.
///
/// - **Size:** Windows does not ask a window what size it needs, so the program does:
///   [`sizes`] says it. When the answer has changed, the window around gets a `WM_NOTIFY`
///   with the code [`SIZE_CHANGED`].
/// - **Scale:** Windows lets a window into another one only if both were made with the same
///   awareness of the scale. This one has that of the thread as [`start`] was called.
/// - **Keys:** Enter and the arrows stay in the tree while the focus is in it. Escape and
///   shortcuts go on to the program. Tab does what the loop does with it: with
///   `IsDialogMessage` for the window around, it goes into the tree and out again, and
///   without it goes around in the tree. What lies between the two windows needs
///   `WS_EX_CONTROLPARENT`.
/// - **Look:** the background is the one colour that the window around has at the corner of
///   this one, when it is asked to erase its background. Where that is dark, the application
///   is dark.
/// - **Dialogs** over the Window are over the window around it, and disable that.
///
/// ```no_run
/// use nativane_core::{PropertyId, WidgetKind};
/// use nativane_win32::windows::Win32::Foundation::HWND;
/// use nativane_win32::windows::Win32::UI::WindowsAndMessaging::SetParent;
///
/// # fn example(page: HWND) -> Result<(), nativane_win32::RunError> {
/// let running = nativane_win32::start(|app| {
///     let window = app.create(WidgetKind::Window)?;
///     let label = app.create(WidgetKind::Label)?;
///     app.set(label, PropertyId::Text, "Hello")?;
///     app.append(window, label)?;
///     let widget = nativane_win32::widget(app, window)?;
///     unsafe { SetParent(widget, Some(page)) }?;
///     Ok(())
/// })?;
/// // Before the program ends without destroying its window:
/// running.quit();
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// The node is no Window, the Window is shown in a window of its own already, its window is
/// gone, Windows cannot make one, or the application has another backend. Nothing changes
/// then.
pub fn widget(app: &Application, window: NodeId) -> Result<HWND, UsageError> {
    embedded::widget(app, window)
}

/// What size the content of an embedded Window needs, whose window is that of [`widget`]. The
/// heights are for a window that is so many physical pixels wide, or else for the natural
/// width. All are 0 once the Window is closed, while it is not `visible`, and for any other
/// window.
///
/// After a change of the content the window around gets a `WM_NOTIFY` with the code
/// [`SIZE_CHANGED`], from which it may ask again and give the window another size.
pub fn sizes(widget: HWND, width: Option<i32>) -> Sizes {
    embedded::sizes(widget, width)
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
    win32: Win32,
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

/// The thread ends, or the process, and the application still runs. Windows takes its windows
/// back itself. Nothing may be waited for, as the other threads may have been ended already.
impl Drop for Started {
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            self.win32.let_go();
            std::mem::forget((end, std::mem::take(&mut self.at_end)));
        }
    }
}

/// Builds an application within a program that has windows and a message loop of its own on
/// this thread, and returns after the first turn. The application goes on until its last
/// Window has closed or [`quit`](Running::quit) ends it, whether the handle is kept or not.
/// The program around it goes on after that.
///
/// Any loop will do that gets and dispatches the messages of the whole thread. A loop of
/// Windows does as well, such as that of `DialogBox` or a message box. Turns run when nothing
/// else waits. A hook of the thread (`WH_GETMESSAGE`) finds the keys for the application, so
/// Dialogs over an embedded Window need nothing from the loop.
///
/// The windows of the application have the awareness of the scale that the thread has now.
///
/// A panic of a handler ends the process, as no code of the application is around it.
pub fn start(
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<Running, RunError> {
    let (app, win32) = application_within()?;
    win32.with_styles(|| build(&app)).map_err(RunError::Build)?;
    Ok(start_application(&win32, move || drop(app)))
}

/// Makes an application like [`application`] for [`start_application`]: the thread keeps its
/// awareness of the scale, and the loop is that of the program.
pub fn application_within() -> Result<(Application, Win32), BackendError> {
    let (app, win32) = application_with(Win32Backend::within)?;
    win32.be_guest()?;
    Ok((app, win32))
}

/// What [`start`] does for an application that [`application_within`] has made and that has
/// its user interface already. `end` drops the application, and is called when that is
/// finished, which may be before this returns. The caller keeps it until then.
pub fn start_application(win32: &Win32, end: impl FnOnce() + 'static) -> Running {
    let started = Started {
        at_end: Vec::new(),
        end: Some(Box::new(end)),
        win32: win32.clone(),
    };
    let id = win32.after_turns(|id, is_over| {
        if is_over {
            end_started(id);
        }
    });
    if let Some(id) = id {
        STARTED.with_borrow_mut(|all| all.insert(id, started));
    }
    // So the program can ask what size it needs.
    win32.run_turn_now();
    // Its last Window may have closed before this call, in a turn of a loop of the program.
    if let Some(id) = id.filter(|_| win32.has_ended()) {
        end_started(id);
    }
    let win32 = win32.clone();
    Running { win32, id }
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
    win32: Win32,
    id: Option<u64>,
}

impl Running {
    /// The side of Windows of it, for the errors of its turns.
    pub fn win32(&self) -> &Win32 {
        &self.win32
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
        self.win32.quit_now();
    }

    /// Ends the application without another turn, so no handler of `closed` runs. Not within
    /// a turn.
    pub fn abandon(&self) {
        self.id.into_iter().for_each(end_started);
    }
}

/// Runs an application: `build` creates the user interface, and the call returns
/// when the application is finished, which it is when its last window has closed.
/// The process goes on, and the thread has the awareness of the scale that it had, also
/// after an error or a panic of a handler.
pub fn run(
    build: impl FnOnce(&Application) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
) -> Result<(), RunError> {
    let (app, win32) = application()?;
    build(&app).map_err(RunError::Build)?;
    run_application(&app, &win32)
}

/// The loop of [`run`] for an application that [`application`] has made and that
/// has its user interface already. Returns when it is finished, and at once if it
/// is.
///
/// Who calls `PostQuitMessage` on this thread ends the application like
/// [`Application::quit`], and the loops around this one do not see the message.
///
/// A panic of a handler leaves this function, also if it has happened while
/// Windows runs a loop of its own, as when the user resizes a window.
pub fn run_application(app: &Application, win32: &Win32) -> Result<(), RunError> {
    run_until(app, win32, || false)
}

/// [`run_application`] in steps, for a program that has a loop of its own: one round of the
/// loop, which waits for at most `timeout` if there is nothing to do. Returns whether the
/// application goes on. The error is the first one of a turn, as that of `run_application`,
/// and comes with the end.
pub fn step_application(
    app: &Application,
    win32: &Win32,
    timeout: Option<Duration>,
) -> Result<bool, RunError> {
    if win32.in_its_loop(app, || {
        event_loop::step(app, || win32.is_over(app), timeout)
    }) {
        return Ok(true);
    }
    first_error(win32).map(|()| false)
}

/// What is returned at the end.
fn first_error(win32: &Win32) -> Result<(), RunError> {
    let first = win32.take_errors().into_iter().next();
    first.map_or(Ok(()), |error| Err(error.into()))
}

/// The same, but returns as soon as `is_done` returns `true` as well. It is asked
/// whenever the messages that have waited are handled. For tests.
pub fn run_until(
    app: &Application,
    win32: &Win32,
    mut is_done: impl FnMut() -> bool,
) -> Result<(), RunError> {
    win32.in_its_loop(app, || {
        event_loop::run(app, || win32.is_over(app) || is_done())
    });
    first_error(win32)
}
