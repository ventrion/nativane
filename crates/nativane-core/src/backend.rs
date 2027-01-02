//! The interface between the core and one platform.

use std::ops::Range;
use std::sync::Arc;

use crate::{
    Capability, CopyRequest, EventKind, Given, ImageFileError, InputRequest, Insets, ListRows,
    NodeId, PasteRequest, PropertyId, Rect, Size, TableRows, Value, WidgetKind,
};

/// Mirrors the core's tree onto one platform's controls.
///
/// The core owns all state. A backend creates, changes and destroys platform
/// controls as it is told, and reports what the user does. It never decides
/// state, and the core never reads state back from a control, except for
/// inspection.
///
/// # Life of a backend
///
/// [`Application::new`](crate::Application::new) builds the backend and gives
/// it an [`InputSink`](crate::InputSink). From then on:
///
/// 1. The core asks for turns through [`turn_requester`](Self::turn_requester).
/// 2. The platform's loop, which the backend or its caller owns, answers each
///    request with [`InputSink::run_turn`](crate::InputSink::run_turn) and
///    handles the error it may return.
/// 3. After each turn it asks
///    [`InputSink::is_finished`](crate::InputSink::is_finished) and ends when
///    the application has.
///
/// All methods are called on the thread that created the application, and
/// never one inside another.
///
/// # Input
///
/// Platform callbacks push an [`InputEvent`](crate::InputEvent) into the sink,
/// which also requests the turn. They must not call application code or run a
/// turn themselves.
///
/// Only the user causes input. When a method of this trait makes a platform
/// control fire its signals, the backend must block or filter them. The one
/// exception is [`perform`](Self::perform), whose purpose is to act like the
/// user. The core reports input pushed during any other method as
/// [`InputError::Echo`](crate::InputError::Echo). It cannot recognize an echo
/// that a platform delivers later, so filtering that is up to the backend
/// alone.
///
/// Real input can arrive during such a call too: an input method commits its
/// text because the control is hidden or removed, or the platform runs a
/// nested loop. The core cannot tell this from an echo and refuses it, so the
/// backend must hold it and push it after the call has returned, for example
/// from an idle callback of the platform's loop. For an edit, push the content
/// that the control has by then, as the call may have replaced it. If the node
/// is gone by then, there is nothing to push.
///
/// Input for a control that the backend has made insensitive or invisible
/// needs no special care: the core drops what no longer applies.
///
/// # Showing the changes
///
/// A platform may lay out and draw later than `apply`, with its next picture
/// for example. Only the backend knows when that has happened, so it answers
/// [`is_current`](Self::is_current), and calls
/// [`InputSink::drawn`](crate::InputSink::drawn) when a root has become
/// current that somebody waits for. Nothing in the core waits for it; the
/// inspection does, so that it reports no frames from before a change.
///
/// # What the backend can rely on
///
/// - Every node passed to a method was created by an earlier `Create` and not
///   destroyed since.
/// - The kind of a node never changes, and every property and value sent fits
///   the kind and has passed [`PropertyId::check`].
/// - Handles are never used twice. Use the whole [`NodeId`] as the key, not
///   only its index, which is reused.
pub trait Backend {
    /// What this backend is and can do. The answer never changes.
    fn info(&self) -> BackendInfo;

    /// A function that makes the platform's loop run a turn soon.
    ///
    /// The core calls this method once, right after construction, and the
    /// function whenever a turn is due, from any thread. Requests are
    /// coalesced: the function is not called again before the requested turn
    /// has started. It must return without running the turn itself, and must
    /// not lose a request, because the core does not repeat it.
    ///
    /// The function cannot hold the sink, which belongs to the UI thread. Let
    /// it wake something there that does: a task that receives from a channel,
    /// or a callback that finds the sink in a thread-local variable.
    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync>;

    /// Carries out `ops` in their order. See [`Op`] for what each one means.
    ///
    /// A batch is never empty. It takes the mirror from one valid tree to the
    /// next; nothing in between should become visible to the user.
    ///
    /// An error ends the turn and reaches the caller of `run_turn`. The core
    /// counts the batch as sent and does not repeat any of it, so return an
    /// error only for what the backend cannot recover from. Do not panic.
    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError>;

    /// The answer to a question about the size of a leaf node's control, in
    /// logical pixels, finite and not negative.
    ///
    /// The backend says what the content needs, and the core decides what it
    /// gets, by the rules of CSS. The width of a text that wraps is
    /// `max(MinContent, min(available, MaxContent))`: one that has to wrap is
    /// as wide as the space it has, not as its longest line, and one with a
    /// word that does not fit overflows. The core applies this rule, to every
    /// leaf and container, so a backend must not limit an answer itself. The
    /// core then asks for the height at the width it decided. How a text
    /// breaks into lines is defined in section 5 of the architecture document.
    ///
    /// The core computes in `f32`, so a width in a question may be smaller
    /// than an earlier answer by a rounding error. A platform whose text would
    /// then wrap should answer with widths rounded up to whole pixels.
    ///
    /// Called only with [`LayoutMode::Core`], after `apply`: during a turn,
    /// or out of [`InputSink::resize`](crate::InputSink::resize). Only nodes
    /// that take no children are measured, and none that is invisible or
    /// inside an invisible one. The core keeps the answers until a
    /// property changes that the API spec marks as changing the size
    /// ([`PropertyId::affects_size`]), or until
    /// [`InputSink::invalidate_measurements`](crate::InputSink::invalidate_measurements)
    /// or, for this node alone,
    /// [`InputSink::invalidate_measurement`](crate::InputSink::invalidate_measurement).
    /// A size that is not finite or negative ends the turn with
    /// [`TurnError::InvalidSize`](crate::TurnError::InvalidSize). The
    /// answer is about the content and the control's own decoration only. The
    /// core itself applies the properties `width`, `height`, `min_width` and
    /// so on.
    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size;

    /// What the control of a container keeps for itself at each of its edges, in
    /// logical pixels: the scroll bar of a ScrollView, if it takes room beside
    /// the content instead of lying over it. The children get what is left. A
    /// frame stays relative to the outer edge of the parent, so the first child
    /// begins at the left and top inset.
    ///
    /// It does not depend on the size or the content of the control: the room
    /// for a bar is kept also while there is nothing to scroll. Otherwise the
    /// bar would change the width, the width the height, and the height whether
    /// there is a bar.
    ///
    /// Asked for a ScrollView or a List that is shown, and with [`LayoutMode::Core`] kept
    /// like the answers of [`measure`](Self::measure): until its `axis` changes,
    /// or until
    /// [`InputSink::invalidate_measurements`](crate::InputSink::invalidate_measurements)
    /// or
    /// [`InputSink::invalidate_measurement`](crate::InputSink::invalidate_measurement).
    /// The core and the inspection ask too, to tell what is in view. Zero for any other
    /// kind.
    fn insets(&self, node: NodeId) -> Insets;

    /// What the platform really shows for a node, or `None` if it does not
    /// show it, for example because it is invisible or has no root.
    ///
    /// Used by inspection, and with [`LayoutMode::Platform`] the only source
    /// of frames. While the root of the node is not
    /// [current](Self::is_current), this is what the platform showed before.
    fn observe(&self, node: NodeId) -> Option<Observed>;

    /// Whether the control of a node, or what is in a NativeHost, has the focus, as
    /// [`observe`](Self::observe) says it: a ScrollView only if it has it itself, and a
    /// control also while a menu is open that gives it back. The core asks this for many
    /// nodes at once, so a backend whose `observe` does more should answer it by itself.
    fn has_focus(&self, node: NodeId) -> bool {
        self.observe(node).is_some_and(|observed| observed.focused)
    }

    /// The node in a root whose control has the focus, or gets it once the user turns to
    /// the window, also behind a Dialog: the one for which [`has_focus`](Self::has_focus)
    /// says so. The core asks before and after each batch, and so learns where the focus
    /// was that a control has lost, see [`InputSink::tab_order`](crate::InputSink::tab_order).
    ///
    /// A backend whose platform goes on from there by itself, as a browser does, leaves
    /// this as it is. `None` also if the root is not there.
    fn focused(&self, root: NodeId) -> Option<NodeId> {
        let _ = root;
        None
    }

    /// Whether the platform shows a root as `apply` and `perform` have made it:
    /// everything they have changed is laid out and drawn, at the size that the
    /// platform has given the root in the end.
    ///
    /// Always `true` on a platform that lays out as soon as somebody asks for a
    /// frame, and for a root of which there is nothing to show: one that is
    /// invisible, or that is no window and embedded nowhere. `false` for a
    /// window that the platform has not drawn yet, or does not draw because it
    /// is minimized, covered or on another workspace, once something in it has
    /// changed. That does not hold for a backend that knows the frames without
    /// drawing and draws for [`capture`](Self::capture), as Win32 does with a
    /// minimized window. A widget of the application that is still on its way into a
    /// NativeHost makes its root `false` as well.
    ///
    /// Also `false` while a picture of an Image that is shown is being decoded.
    fn is_current(&self, root: NodeId) -> bool;

    /// Why the platform has no picture of the file of an Image whose header is fine
    /// ([`ImageFile::read`](crate::ImageFile::read)): it cannot decode what follows
    /// ([`ImageFileError::Content`](crate::ImageFileError::Content)), or, where it
    /// tells that apart, there was no memory for the picture
    /// ([`ImageFileError::Memory`](crate::ImageFileError::Memory)). Such an Image
    /// shows nothing and is nothing by nature. `None` for one that shows its
    /// picture or waits for it. Files with another header need no answer, as the
    /// backend shows none of them.
    fn decode_error(&self, node: NodeId) -> Option<ImageFileError>;

    /// Somebody waits for a root to be [current](Self::is_current). If it is
    /// not, the backend has the platform draw it, also if nothing else would
    /// lead to that, and calls [`InputSink::drawn`](crate::InputSink::drawn)
    /// when it is, but not out of this method.
    ///
    /// A backend that cannot know whether something has changed, such as the
    /// widget of the application in a NativeHost, counts the root as not
    /// current here, and draws it once more.
    ///
    /// It must neither wait nor try again and again: a window that the platform
    /// does not draw just does not become current.
    fn request_drawing(&mut self, root: NodeId);

    /// The platform's name for the type of the widget that a NativeHost holds,
    /// such as `GtkDrawingArea` or the tag of an element, for inspection.
    /// `None` if it holds nothing, and for a node of any other kind. It does
    /// not matter whether the node is shown.
    fn content_type(&self, node: NodeId) -> Option<String>;

    /// Does to the platform control what the user would do, so that the real
    /// signal path runs and ends in an [`InputEvent`](crate::InputEvent), or
    /// for [`Action::Resize`] in
    /// [`InputSink::resize`](crate::InputSink::resize). That is the only
    /// effect; the backend must not push an event of its own where the control
    /// stays silent.
    ///
    /// The core has already checked that the node and its ancestors are
    /// visible and enabled, and that `apply` has received every change.
    ///
    /// The core also calls this itself: at the end of a turn with
    /// [`Action::Focus`] and [`Action::ScrollTo`], when the application has asked
    /// for that, and with [`Action::ScrollTo`] before another action, so that the
    /// user could reach the node.
    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError>;

    /// Gives the widget in a NativeHost the pointer or keys of a user, as events of the
    /// platform. They must take the way that those of a user take in this program, and never
    /// call a handler instead. That takes several turns of the loop, so this only begins with
    /// it, and the request is [answered](InputRequest::answer) when it is over. Requests are
    /// carried out one after the other.
    ///
    /// Nothing may leave the program, and the pointer and the keyboard of the person at the
    /// computer stay as they are. Before each step the backend asks the platform what is at
    /// the place, and before each key what has the focus, and goes on only if that is the
    /// widget in the host or in it; but a move with a button pressed may leave it while it
    /// holds the pointer. Nothing stays pressed, whatever ends the input.
    ///
    /// The core has checked the same as for [`perform`](Self::perform), that something is in
    /// the host, and that the first place is in it. A backend without the capability
    /// `host_input` answers [`NotPossible`](ActionError::NotPossible), with what to do
    /// instead.
    fn input(&mut self, node: NodeId, request: InputRequest);

    /// Puts a text on the clipboard of the platform, in place of what is there, also if it
    /// is empty. Line breaks are written as the platform has them.
    ///
    /// It must not wait, for another program that uses the clipboard at this moment for
    /// example: then the request is kept, and carried out later or
    /// [refused](CopyRequest::fail). A [`paste_text`](Self::paste_text) that is called
    /// after this gets the text. If the application ends with the next turn, the text is
    /// copied all the same.
    fn copy_text(&mut self, request: CopyRequest);

    /// Reads the text on the clipboard of the platform and
    /// [answers](PasteRequest::answer) with it, at once or later. It must not wait, for the
    /// user or another program, nor run the platform's loop. A clipboard that holds
    /// something else has no text, and that is no [failure](PasteRequest::fail).
    fn paste_text(&mut self, request: PasteRequest);

    /// A picture of a node with its subtree, as the platform has drawn it last;
    /// see [`is_current`](Self::is_current). It does not wait for the next one:
    /// if there is none yet, that is [`CaptureError::NotReady`]. For a Window
    /// it is the content area, for another node the part of that at its frame,
    /// with what is behind the node. Of a node that is partly out of view in a
    /// ScrollView it is the part in view; one that is wholly out of view is
    /// refused before. Returns [`CaptureError::Unsupported`] without
    /// the capability `screenshot`.
    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError>;
}

/// One change the core asks a backend to make to its mirror.
///
/// The core sends the difference between the tree and the mirror, not the
/// history of calls: a node that came and went, or a value that was changed
/// and changed back, does not show up.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// Make the control for a new node. It has no parent, no children, and the
    /// default of the API spec in every property of its kind. Write every
    /// default explicitly where the platform's own differs; the core sends
    /// only what differs from the spec.
    ///
    /// A Window is a root from the start. Any other node is shown only once it
    /// is inserted, or once the application embeds it through an API of the
    /// backend.
    Create {
        /// The new node.
        node: NodeId,
        /// Its kind.
        kind: WidgetKind,
    },
    /// Change a property. A batch has at most one `Set` per node and property,
    /// and the value differs from the one the mirror has. The exception is the
    /// `checked` of a MenuItem, which also comes when it is first set, if it is to
    /// `false`: the item then has a box.
    ///
    /// For the text of a TextInput or a TextArea, compare with the control's content
    /// nevertheless, and touch the control only if it differs, so that the
    /// caret and an ongoing input-method composition survive.
    Set {
        /// The node.
        node: NodeId,
        /// The property, one of the node's kind.
        property: PropertyId,
        /// The new value.
        value: Value,
    },
    /// Put `child`, which has no parent, among the children of `parent`, so
    /// that it is at `index` afterwards. The index is not larger than the
    /// number of children so far.
    Insert {
        /// The parent, whose kind takes children.
        parent: NodeId,
        /// The node to insert.
        child: NodeId,
        /// Its position, counted from 0.
        index: usize,
    },
    /// Show a Dialog, a Message or a dialog for files over its owner, a root that is open. From now on it is a root, and
    /// stays one until its `Destroy`, which comes before that of the owner.
    ///
    /// It is shown while it and all that it is over are visible, once it has its first
    /// frame; a Message gets none, as its size is the platform's. While it is, the user can operate nothing of the owner, and, as several can
    /// be open over one Window, directly or over each other, only the last of them that
    /// was opened and is shown. It gets the focus, and what had it before gets it back.
    Open {
        /// The Dialog, Message, OpenDialog or SaveDialog.
        node: NodeId,
        /// The Window or Dialog that it is over.
        owner: NodeId,
    },
    /// Take `child` away from its parent, and keep its control and its whole
    /// subtree: it is inserted elsewhere later in the batch, or in a later
    /// one, or destroyed without having been inserted again. Until then the user neither
    /// sees nor reaches it, and nothing that it says is heard: for the application the node
    /// may be gone already, as the rows of a List are.
    Remove {
        /// The parent so far.
        parent: NodeId,
        /// The node to remove.
        child: NodeId,
    },
    /// Destroy the control and forget the node. Its children have been
    /// destroyed or removed before. If it still has a parent, take it away
    /// from there first; there is no `Remove` for it.
    Destroy {
        /// The node.
        node: NodeId,
    },
    /// Show these rows in a Table, instead of those so far. It comes after every other
    /// change of the Table in its batch, but its TableColumns may be inserted later in
    /// that.
    ///
    /// The control has as many rows as `count` says, all equally high, each with the
    /// texts that are known of it, or empty. The view keeps its position by number, as
    /// far as there still are so many rows; if other rows get into view,
    /// [`rows_in_view`](crate::InputSink::rows_in_view) says so. `selected` says which
    /// rows are shown as selected, also if the user has just selected others.
    ///
    /// The backend keeps the value and draws from it. It never asks for more, but
    /// reports which rows are in view. The property `selection` is not sent: it
    /// holds keys, and this the places of those that there are.
    SetRows {
        /// The Table.
        node: NodeId,
        /// All its rows.
        rows: TableRows,
    },
    /// Show the rows of a List: its children, each at the place that `rows` says for it,
    /// counted from 0. It comes after the last `Insert` of the batch, and whenever the
    /// children, their order or their places have changed.
    ///
    /// A List scrolls vertically like a ScrollView, over a content that is `count` times
    /// the height of a row high, whatever its children are: only they have a node, and
    /// there may be gaps between them, as a row that has the focus is kept wherever it is.
    /// With [`LayoutMode::Core`] each of them has its place as its frame, which is relative
    /// to the beginning of the content. What sticks out of a row is cut off, also where it is
    /// a Row or a Column. The view keeps its position, as far as the content goes.
    ///
    /// The backend reports the rows in view with
    /// [`rows_in_view`](crate::InputSink::rows_in_view), whenever they have changed. While
    /// the height is `None` or 0 it reports nothing, and with [`LayoutMode::Platform`] gives
    /// the rows the height that they need, one below the other.
    SetListRows {
        /// The List.
        node: NodeId,
        /// All its rows.
        rows: ListRows,
    },
    /// Show this page of Tabs, one of its Tabs, and no other; `None` if there is none that
    /// is visible. It comes after the last `Insert` of the batch, when the page is another
    /// one than before, and what the user has chosen counts as that. The page stays the same
    /// whatever else happens to the Tabs: where a platform goes to another one by itself, as
    /// when the page moves, the backend goes back.
    ///
    /// The focus that was on the page that goes is that of the Tabs from now on, unless the
    /// application has hidden, disabled or destroyed that page: then it is lost. All pages
    /// are laid out and have their frames, so with [`LayoutMode::Core`] the control can
    /// show one at once, before the core has heard of it. Which page it is follows from
    /// the `value` of the Tabs, which the backend is not sent.
    ShowPage {
        /// The Tabs.
        node: NodeId,
        /// The Tab.
        page: Option<NodeId>,
    },
    /// Whether the header of a TableColumn reacts to the user, because the application
    /// hears its `click`. It does not until this says so.
    SetClickable {
        /// The TableColumn.
        node: NodeId,
        /// Whether it does.
        is_clickable: bool,
    },
    /// Give a node this Menu as its context menu, or take away the one that it has. The
    /// Menu has no parent and is the context menu of no other node, and the node has none:
    /// `None` always comes before another Menu, and before the `Destroy` of the node or of
    /// the Menu. An open menu closes then.
    ///
    /// The Menu opens when the user asks for it as the platform has it: with the right
    /// button at the pointer, or with a key at the control that has the focus. Which one
    /// it is that opens at a node says
    /// [`InputSink::context_menu_at`](crate::InputSink::context_menu_at). A backend without
    /// the capability `menus` ignores it.
    SetContextMenu {
        /// The node.
        node: NodeId,
        /// Its Menu.
        menu: Option<NodeId>,
    },
    /// The `names` of this Label is the node, or that of none is any more: `None` always
    /// comes before another Label, and before the `Destroy` of the node or of the Label.
    /// The same Label comes again when `gives_name` changes. The Label can be anywhere,
    /// also hidden, in no window or in another one.
    ///
    /// The name itself comes as the `accessible_label` of the node, and again each time it
    /// changes, so a backend may ignore this. It is for a platform that also knows which
    /// text belongs to which control.
    SetNamedBy {
        /// The node.
        node: NodeId,
        /// The Label.
        label: Option<NodeId>,
        /// Whether the name comes from the Label. If not, the node has an
        /// `accessible_label` of its own, or the Label says nothing: then assistive
        /// technology must not be sent to the Label, but a click on it means the node as
        /// before. False without a Label.
        gives_name: bool,
    },
    /// Move and size the control. Only with [`LayoutMode::Core`], and always
    /// in a batch of its own, with `SetMinSize`, that follows the changes the
    /// layout is based on.
    ///
    /// A control has the frame 0, 0, 0, 0 until the first one, and keeps its
    /// frame until the next, also when it is moved to another parent. An
    /// invisible node gets none.
    ///
    /// For a root the frame is the size of its content area, at the origin.
    /// The first one says which size to open with, a later one that the
    /// application asks for another size by changing `width` or `height`.
    /// Ignore these two properties of a Window themselves. If the platform
    /// does not take the size, report the real one with
    /// [`InputSink::resize`](crate::InputSink::resize). Every root gets a
    /// first one, even if the platform reported this very size before.
    ///
    /// All four numbers are finite, whatever the application asks for: the
    /// core limits every length to 33,554,432 pixels.
    SetFrame {
        /// The node.
        node: NodeId,
        /// The rectangle, relative to the parent.
        frame: Rect,
    },
    /// The smallest useful content area of a root: the `min-content` width of
    /// CSS, and the height the content needs at the current width. Use it to
    /// limit how far the user can resize a window. Content that refuses to
    /// shrink, with `shrink` 0 for example, may still overflow at this width.
    /// Only with [`LayoutMode::Core`], only for visible roots, and only when it
    /// changes; it is zero until then. It comes before the root's `SetFrame`
    /// in its batch.
    SetMinSize {
        /// The root.
        node: NodeId,
        /// The smallest size.
        size: Size,
    },
}

/// What a backend is and can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendInfo {
    /// A short lower-case name, such as `gtk4`.
    pub name: &'static str,
    /// The capabilities it has.
    pub capabilities: &'static [Capability],
    /// Who computes the layout.
    pub layout: LayoutMode,
}

/// Who computes the frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayoutMode {
    /// The core. It calls [`Backend::measure`] and sends [`Op::SetFrame`] and
    /// [`Op::SetMinSize`].
    Core,
    /// The platform, from the layout properties. It never gets either.
    Platform,
}

/// A question about the size of a leaf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeasureRequest {
    /// The narrowest width the content can adapt to: that of the longest word
    /// for a text that wraps, and the same as for `MaxContent` if nothing
    /// adapts. The height does not matter.
    MinContent,
    /// The width the content takes if nothing limits it: a text breaks only
    /// where it contains a line break. The height does not matter.
    MaxContent,
    /// The height the content needs in this width, in logical pixels. The
    /// width of the answer does not matter.
    Width(f64),
}

/// What the platform really shows for a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observed {
    /// The rectangle relative to the parent. For a root it is the content
    /// area, at the origin. In a ScrollView it is the one that it has while
    /// nothing is scrolled, so that it does not change by scrolling.
    pub frame: Rect,
    /// The rectangle relative to the content area of the root, where the node
    /// really is. In a ScrollView it may lie outside of the view and even of the
    /// window.
    pub window_frame: Rect,
    /// The size the content needs in order to be shown completely, at the
    /// current width if it wraps. Larger than the frame means clipped.
    pub content_size: Size,
    /// Whether the node has the keyboard focus of its window, which need not be the active
    /// one. No node behind a Dialog or a Message has it.
    pub focused: bool,
}

/// What the user can answer to a Message: the button that is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Answer {
    /// Yes, or that it was read. Also Enter, unless the focus is on another button.
    Confirm,
    /// No.
    Reject,
    /// Neither: all stays as it is. Also Escape.
    Cancel,
}

impl Answer {
    /// All of them, in the order of the API spec.
    pub const ALL: [Answer; 3] = [Answer::Confirm, Answer::Reject, Answer::Cancel];

    /// The event that a Message emits for it.
    pub const fn event(self) -> EventKind {
        match self {
            Answer::Confirm => EventKind::Confirm,
            Answer::Reject => EventKind::Reject,
            Answer::Cancel => EventKind::Cancel,
        }
    }

    /// The property with the text of the button.
    pub const fn property(self) -> PropertyId {
        match self {
            Answer::Confirm => PropertyId::Confirm,
            Answer::Reject => PropertyId::Reject,
            Answer::Cancel => PropertyId::Cancel,
        }
    }

    /// The name of the event, which is also that of the property.
    pub const fn name(self) -> &'static str {
        self.event().name()
    }
}

/// A simulated user operation on a node.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Activate it, like a click with the pointer.
    Click,
    /// Replace the content, as typing would, or choose an option, as from its list.
    /// The core refuses a text that is none of the options, so it is always one of
    /// those that the backend was sent last. For a Table a key or several, which the
    /// backend gets as [`SelectRows`](Self::SelectRows). For an OpenDialog the path or a
    /// list of paths, and for a SaveDialog the path that the user is to have chosen: the
    /// core answers these itself, and the backend closes its dialog at the `Destroy`.
    SetValue(Value),
    /// Click on the [part](crate::Part) of the widget in a NativeHost that has this name.
    /// The core gives it to the application, and a [`SetValue`](Self::SetValue) for a host
    /// too. Neither reaches the backend.
    ClickPart(String),
    /// Change a check mark to the other state.
    Toggle,
    /// Confirm the input, like the Enter key.
    Submit,
    /// Give it the keyboard focus.
    Focus,
    /// Scroll every ScrollView and List around it, from the inner to the outer ones, no
    /// further than needed to show it whole: what is above or left of the view goes
    /// to its start, what is below or right of it to its end. Of a node that is
    /// larger than the view, the view then shows as much as fits, from the edge
    /// that is nearest. Nothing moves if the node is in view, or fills it.
    ///
    /// At once, without an animation, and by the frames that the core has sent:
    /// the platform may not have laid them out yet. Only for a node in a
    /// ScrollView or a List. It causes no input, and a disabled node can be shown too.
    ScrollTo,
    /// Scroll a Table or a List until the record with this key is in view. Only to be
    /// given to [`Application::perform`](crate::Application::perform), from which the
    /// backend gets a [`ScrollToRow`](Self::ScrollToRow).
    ScrollToKey(String),
    /// Scroll a Table or a List, no further than needed to show the row at this place
    /// whole, at once and without an animation. It causes no input but, if the view
    /// moves, a report of the rows in view. For the backend alone.
    ScrollToRow(usize),
    /// Select these rows of a Table and no other, as the user would: in ascending
    /// order, and no more than one without `multiple`. For the backend alone, which
    /// gets it for a [`SetValue`](Self::SetValue) with keys.
    SelectRows(Arc<[Range<usize>]>),
    /// Choose this page of Tabs, as with a click on its tab. For the backend alone, which
    /// gets it for a [`SetValue`](Self::SetValue) with the name of a page.
    ShowPage(NodeId),
    /// Press this button of a Message. The core refuses one that is not there.
    Answer(Answer),
    /// Ask to close the window, like its close button. An OpenDialog or a SaveDialog is
    /// cancelled, by the core itself.
    Close,
    /// Change the size of the content area of a window, like dragging its
    /// border: the platform decides what the window gets, and the backend
    /// reports that with [`InputSink::resize`](crate::InputSink::resize). No
    /// property changes. Only for a Window.
    ///
    /// The numbers are logical pixels, finite and greater than 0, and at least
    /// one of them is given. [`Application::perform`](crate::Application::perform)
    /// refuses any other without asking the backend.
    Resize {
        /// The new width; `None` keeps the one there is.
        width: Option<f64>,
        /// The new height; `None` keeps the one there is.
        height: Option<f64>,
    },
}

impl Action {
    /// Whether a control of this kind can do it at all. Whether this one can now is
    /// for the backend to say.
    pub(crate) fn check(&self, kind: WidgetKind) -> Result<(), ActionError> {
        let is_there = match self {
            Action::Click => matches!(
                kind,
                WidgetKind::Button
                    | WidgetKind::Checkbox
                    | WidgetKind::Toggle
                    | WidgetKind::TableColumn
                    | WidgetKind::MenuItem
            ),
            Action::Toggle => matches!(kind, WidgetKind::Checkbox | WidgetKind::Toggle),
            Action::SetValue(_) => {
                matches!(
                    kind,
                    WidgetKind::TextInput
                        | WidgetKind::TextArea
                        | WidgetKind::Slider
                        | WidgetKind::Table
                        | WidgetKind::Tabs
                        | WidgetKind::NativeHost
                ) || kind.has_options()
                    || kind.is_file_dialog()
            }
            Action::ClickPart(_) => kind == WidgetKind::NativeHost,
            Action::Submit => matches!(kind, WidgetKind::TextInput | WidgetKind::Table),
            Action::Focus => kind.is_focusable(),
            Action::ScrollTo => kind.is_item(),
            Action::ScrollToKey(_) => matches!(kind, WidgetKind::Table | WidgetKind::List),
            Action::Answer(_) => kind == WidgetKind::Message,
            // The core makes them itself.
            Action::ScrollToRow(_) | Action::SelectRows(_) | Action::ShowPage(_) => false,
            Action::Close => kind.is_window() || kind.is_file_dialog(),
            Action::Resize { .. } => kind.is_window(),
        };
        if !is_there {
            return Err(ActionError::Unsupported);
        }
        // No property has it: see `Application::answer_by_action`.
        if kind.is_file_dialog() {
            return Ok(());
        }
        if let Action::SetValue(value) = self {
            let property = match kind {
                // A key, or a list of them.
                WidgetKind::Table if matches!(value, Value::String(_)) => return Ok(()),
                WidgetKind::Table => PropertyId::Selection,
                WidgetKind::Slider => PropertyId::Number,
                WidgetKind::NativeHost => PropertyId::HostedValue,
                _ => PropertyId::Value,
            };
            let checked = property.check(value);
            checked.map_err(|error| ActionError::Failed(error.to_string()))?;
        }
        Ok(())
    }
}

/// Why an action was not performed.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ActionError {
    /// The node was destroyed.
    #[error("node {0:?} does not exist (any more)")]
    StaleNode(NodeId),
    /// The backend cannot act at this moment: the tree has changes that no turn
    /// has sent yet, or the call came out of another call to the backend.
    #[error("the backend cannot act on the node before the next turn")]
    NotReady,
    /// The node or an ancestor is invisible, or it does not belong to a root.
    /// On the web also if the page has made the application inert.
    #[error("the node is not shown")]
    Hidden,
    /// The window that the node is in is behind this one, a Dialog or a Message.
    #[error("a Dialog or Message is in front of the window that the node is in")]
    Covered(NodeId),
    /// The node or an ancestor is disabled.
    #[error("the node is disabled")]
    Disabled,
    /// The control has no such operation.
    #[error("the control does not support this action")]
    Unsupported,
    /// The platform cannot do it, or must not. For the backend to return, with the reason and
    /// what to do instead.
    #[error("{0}")]
    NotPossible(String),
    /// Something else is in front of the widget of a NativeHost at this place. For the backend
    /// to return.
    #[error("{0}")]
    Behind(String),
    /// Anything else. For the backend to return.
    #[error("{0}")]
    Failed(String),
    /// The widget in a NativeHost has got a part of the input, and the rest was refused.
    /// Whoever asks again should not ask for that part.
    #[error("{given}: {error}")]
    Partly {
        /// How much it has got.
        given: Given,
        /// Why it has not got the rest.
        error: Box<ActionError>,
    },
}

/// A picture as a PNG file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// The content of the file.
    pub png: Vec<u8>,
}

/// Why there is no picture.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum CaptureError {
    /// The node was destroyed.
    #[error("node {0:?} does not exist (any more)")]
    StaleNode(NodeId),
    /// No turn has sent the node yet, the platform has not drawn it yet, or the
    /// call came out of another call to the backend.
    #[error("the platform has not drawn the node yet")]
    NotReady,
    /// The backend does not have the capability `screenshot`.
    #[error("the backend cannot take screenshots")]
    Unsupported,
    /// Anything else. For the backend to return.
    #[error("{0}")]
    Failed(String),
}

/// A failure of the platform that the backend cannot recover from.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct BackendError(String);

impl BackendError {
    /// An error with a message for the developer.
    pub fn new(message: impl Into<String>) -> Self {
        BackendError(message.into())
    }
}

#[cfg(test)]
mod site {
    use std::collections::BTreeMap;

    use super::*;

    /// The website says which commands of the inspection each kind takes.
    #[test]
    fn the_website_names_the_actions_of_each_kind() {
        let actions: [(&str, Vec<Action>); 8] = [
            (
                "click",
                vec![
                    Action::Click,
                    Action::Answer(Answer::Confirm),
                    Action::ClickPart(String::new()),
                ],
            ),
            ("set-value", vec![Action::SetValue(Value::Bool(false))]),
            ("toggle", vec![Action::Toggle]),
            ("submit", vec![Action::Submit]),
            ("focus", vec![Action::Focus]),
            (
                "scroll-to",
                vec![Action::ScrollTo, Action::ScrollToKey(String::new())],
            ),
            ("close", vec![Action::Close]),
            (
                "resize",
                vec![Action::Resize {
                    width: None,
                    height: None,
                }],
            ),
        ];
        // One line for each command: its name and the kinds.
        let written: BTreeMap<&str, Vec<&str>> = include_str!("../../../site/src/data/actions.txt")
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                Some((words.next()?, words.collect()))
            })
            .collect();
        assert_eq!(written.len(), actions.len());
        for (command, actions) in actions {
            let mut kinds: Vec<String> = WidgetKind::ALL
                .iter()
                .filter(|&&kind| {
                    actions
                        .iter()
                        .any(|action| action.check(kind) != Err(ActionError::Unsupported))
                })
                .map(|kind| format!("{kind:?}"))
                .collect();
            let mut listed = written[command].to_vec();
            kinds.sort();
            listed.sort();
            assert_eq!(listed, kinds, "{command} in site/src/data/actions.txt");
        }
    }
}
