//! What can go wrong when the core is used, or misused.

use crate::{
    BackendError, Capability, EffectId, EventKind, InputEvent, InvalidValue, NodeId, PropertyId,
    SignalId, Size, WidgetKind,
};

/// A call the application may not make. It changed nothing.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum UsageError {
    /// The handle's node was destroyed, or never existed.
    #[error("node {0:?} does not exist (any more)")]
    StaleNode(NodeId),
    /// The kind does not have the property.
    #[error("{} has no property \"{}\"", kind.with_article(), property.name())]
    NoSuchProperty {
        /// The node's kind.
        kind: WidgetKind,
        /// The property.
        property: PropertyId,
    },
    /// The property does not allow the value.
    #[error(transparent)]
    InvalidValue(#[from] InvalidValue),
    /// The property takes nodes of other kinds, see [`PropertyId::takes`].
    #[error("property \"{}\" takes no {}", property.name(), kind.name())]
    WrongNode {
        /// The property.
        property: PropertyId,
        /// The kind of the node given.
        kind: WidgetKind,
    },
    /// A node has one name.
    #[error(
        "another Label names this {} already: destroy that Label, or have it name another node", .0.name()
    )]
    AlreadyNamed(WidgetKind),
    /// The kind does not emit the event.
    #[error("{} has no event \"{}\"", kind.with_article(), event.name())]
    NoSuchEvent {
        /// The node's kind.
        kind: WidgetKind,
        /// The event.
        event: EventKind,
    },
    /// The parent takes no children, or the child is always a root.
    #[error("{} cannot be a child of {}", child.with_article(), parent.with_article())]
    InvalidParent {
        /// The kind of the intended parent.
        parent: WidgetKind,
        /// The kind of the intended child.
        child: WidgetKind,
    },
    /// The parent takes one child and has it.
    #[error("{} takes only one child", .0.with_article())]
    SecondChild(WidgetKind),
    /// The node would become its own ancestor.
    #[error("a node cannot be inserted into itself or its own subtree")]
    Cycle,
    /// The tree would get more levels than [`MAX_DEPTH`](crate::MAX_DEPTH), of
    /// which a Grid counts as [`GRID_DEPTH`](crate::GRID_DEPTH).
    #[error(
        "a tree cannot have more than {} levels, of which a Grid counts as {}",
        crate::MAX_DEPTH,
        crate::GRID_DEPTH
    )]
    TooDeep,
    /// There is no such position among the children.
    #[error("index {index} is past the end of {len} children")]
    IndexOutOfRange {
        /// The index given.
        index: usize,
        /// The number of other children, which is the largest valid index.
        len: usize,
    },
    /// A node with a parent cannot be a root.
    #[error("the node has a parent, so it cannot be a root")]
    HasParent,
    /// This kind has none: a Window or a Dialog, whose content can have one, and what is
    /// no control of its own.
    #[error("a {} has no context menu", .0.name())]
    NoContextMenu(WidgetKind),
    /// Only a Menu opens at a node.
    #[error("a {} cannot be a context menu", .0.name())]
    NotAMenu(WidgetKind),
    /// A Menu is in one place: in a Window, in another Menu, or at one node.
    #[error("the Menu has a parent, or is the context menu of a node already")]
    MenuInUse,
    /// This kind has a window of its own, and so is never in another node.
    #[error("{} has a window of its own and is in no other node", .0.with_article())]
    AlwaysRoot(WidgetKind),
    /// This kind is shown only in certain others.
    #[error("{} cannot be a root", .0.with_article())]
    NeverRoot(WidgetKind),
    /// This kind is shown by [`open`](crate::Application::open) alone.
    #[error("{} is shown by opening it over a window", .0.with_article())]
    NeedsOwner(WidgetKind),
    /// Only a Dialog and a Message are opened over a window.
    #[error("{} cannot be opened", .0.with_article())]
    NotOpened(WidgetKind),
    /// They are opened over a Window or a Dialog.
    #[error("nothing can be opened over {}", .0.with_article())]
    InvalidOwner(WidgetKind),
    /// They can only be over one that is open itself.
    #[error("the {} over which it is to be opened is not open", .0.name())]
    OwnerNotOpen(WidgetKind),
    /// It is open until it is closed or destroyed.
    #[error("the {} is open already", .0.name())]
    AlreadyOpen(WidgetKind),
    /// [`close`](crate::Application::close) was called for it.
    #[error("the {} is closing", .0.name())]
    Closing(WidgetKind),
    /// The control of this kind never takes the keyboard focus.
    #[error("{} cannot take the keyboard focus", .0.with_article())]
    NotFocusable(WidgetKind),
    /// Only a NativeHost holds a platform widget.
    #[error("{} cannot host a platform widget", .0.with_article())]
    NotAHost(WidgetKind),
    /// A NativeHost cannot hold this platform widget, for the reason given.
    #[error("the widget cannot be hosted: {0}")]
    InvalidContent(&'static str),
    /// Only a Window that no turn has shown yet can be embedded.
    #[error("the node cannot be embedded: {0}")]
    NotEmbeddable(&'static str),
    /// The backend does not have the capability the call needs: a second
    /// Window without `multiple_windows`, or a platform widget without
    /// `native_host`.
    #[error("the backend does not have the capability \"{}\"", .0.name())]
    MissingCapability(Capability),
    /// A handle has room for 2^22 slots, and all of them are taken.
    #[error("there are too many nodes")]
    TooManyNodes,
    /// The handle's signal was released, or never existed.
    #[error("signal {0:?} does not exist (any more)")]
    StaleSignal(SignalId),
    /// The handle's effect was released, or never existed.
    #[error("effect {0:?} does not exist (any more)")]
    StaleEffect(EffectId),
    /// Only a source can be changed; a derived signal is computed.
    #[error("signal {0:?} is derived, so it cannot be changed")]
    NotASource(SignalId),
    /// The core changes the signal of a row of a List, and releases it with the row.
    #[error("signal {0:?} belongs to a row of a List, which changes and releases it")]
    SignalOfRow(SignalId),
    /// This kind shows no records.
    #[error("{} takes no records", .0.with_article())]
    TakesNoRecords(WidgetKind),
    /// A Table or List takes at most [`MAX_RECORDS`](crate::MAX_RECORDS).
    #[error("a Table or List takes at most {} records, not {}", crate::MAX_RECORDS, .0)]
    TooManyRecords(usize),
    /// The rows of a List are together no higher than [`MAX_LENGTH`](crate::MAX_LENGTH).
    #[error("a List shows at most {most} rows of this height, not {count}")]
    TooManyRows {
        /// The number given.
        count: usize,
        /// The largest number for the height of a row that this List has.
        most: usize,
    },
    /// It would stay behind for every row that has come and gone.
    #[error(
        "a state cannot be made in the function that builds a row, as rows come and go; what has to last belongs into the record"
    )]
    SourceInRow,
    /// The rows of a List hold no other List: each would need a height and a position of
    /// its own, which go when the row does.
    #[error("a List cannot be in a row of another List")]
    ListInRow,
    /// There is no record at this place.
    #[error("there is no record {index}, counted from 0, among {count}")]
    NoSuchRecord {
        /// The place given.
        index: usize,
        /// How many there are.
        count: usize,
    },
    /// Two records have the same key.
    #[error("two records have the key {0:?}")]
    EqualKeys(String),
    /// A key is a text that is not empty.
    #[error("the key of a record cannot be empty")]
    EmptyKey,
    /// The record was replaced while a change of a copy of it was made, which would
    /// take the other change away.
    #[error(
        "the record {0:?} was replaced while `update` changed a copy of it: make all of \
         the change in one `update`"
    )]
    ReplacedWhileUpdated(String),
    /// The records have an order of their own, which nothing else gives them.
    #[error(
        "these records are kept sorted: put gives a record its place, and a click on a \
         column sorts them"
    )]
    KeptSorted,
    /// A record that is changed keeps its key.
    #[error("the key of a record cannot change from {from:?} to {to:?}, put another record in")]
    ChangedKey {
        /// The key of the record.
        from: String,
        /// The one it would have.
        to: String,
    },
    /// Something that only computes is running, which must not change a source: a
    /// derived signal is recomputed, or records are asked for their texts or sorted.
    #[error("nothing can be changed while a signal, a text of a row or an order is computed")]
    Recomputing,
    /// The function of a signal reads another state or signal than its inputs, of which
    /// the signal would not learn when it changes.
    #[error("this {0} is read but is no input: name it with `combine`")]
    UnnamedInput(&'static str),
    /// The function of a signal reads records that are no input of it.
    #[error(
        "these records are read but are no input: name what `selected` or `map` makes of \
         them with `combine`"
    )]
    UnnamedRecords,
    /// Signals and nodes of different applications cannot be combined.
    #[error("the signals or nodes belong to different applications")]
    OtherApplication,
    /// A handle has room for 2^22 slots, and all of them are taken.
    #[error("there are too many signals")]
    TooManySignals,
    /// A handle has room for 2^22 slots, and all of them are taken.
    #[error("there are too many effects")]
    TooManyEffects,
    /// What an extension, a library that makes a widget for a NativeHost, says of a call.
    #[error("{0}")]
    Extension(String),
    /// Something that does not keep the application alive was used after it.
    #[error("the application no longer exists")]
    ApplicationGone,
}

/// Why a turn ended early.
///
/// Whatever the reason, the tree is valid, holds everything the application
/// did, and can be used further. Input that was not handled yet stays queued.
/// Except after [`Unsettled`](Self::Unsettled) the core has requested another
/// turn if anything is left to do.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum TurnError {
    /// A turn was run from inside a turn, a recomputation or a call to the
    /// backend. Nothing
    /// happened, and the turn under way continues.
    #[error("a turn cannot run inside a turn, a recomputation or a call to the backend")]
    Reentrant,
    /// Handlers kept causing new events, or effects new changes of signals.
    /// The backend is up to date with the
    /// tree, except for properties with a user edit among the remaining
    /// events: their changes are held back until it is handled. The next turn
    /// continues with what is left, but the core
    /// does not request it, because that would only repeat this error.
    #[error("the turn did not settle within {} rounds", crate::turn::MAX_ROUNDS)]
    Unsettled,
    /// The backend reported impossible input, which is a bug in the backend.
    /// The input was dropped and changed nothing.
    #[error("the backend reported invalid input")]
    Input(#[from] InputError),
    /// [`Backend::apply`](crate::Backend::apply) failed. The core counts the
    /// whole batch as sent and never repeats it, because it cannot know which
    /// part was applied. The mirror may differ from the tree from now on, so
    /// unless the backend knows better, the application should end.
    #[error("the backend could not apply a change")]
    Apply(#[source] BackendError),
    /// The backend measured a node, or reported the size of a root, as a size
    /// that is not finite or is negative, which is a bug in the backend. Such
    /// a measurement counts as zero, such a report is ignored.
    #[error("the backend gave node {node:?} the size {size:?}")]
    InvalidSize {
        /// The node.
        node: NodeId,
        /// What the backend said.
        size: Size,
    },
    /// The platform has not taken a text of
    /// [`Application::copy_text`](crate::Application::copy_text), and says why.
    #[error("the text was not copied to the clipboard: {0}")]
    NotCopied(String),
    /// The platform has refused the text for
    /// [`Application::paste_text`](crate::Application::paste_text), and says why. The
    /// application has got an empty text.
    #[error("no text was read from the clipboard: {0}")]
    NotPasted(String),
}

/// Input that a correct backend never reports.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum InputError {
    /// Nodes of this kind do not have such input.
    #[error("{} does not have the input {event:?}", kind.with_article())]
    WrongKind {
        /// The input.
        event: InputEvent,
        /// The node's kind.
        kind: WidgetKind,
    },
    /// The edited property does not allow the value.
    #[error("the user edit {event:?} has an invalid value")]
    InvalidValue {
        /// The input.
        event: InputEvent,
        /// What is wrong with the value.
        source: InvalidValue,
    },
    /// The user has chosen a file whose path is no text. The user was told, and the
    /// application was told that the dialog was cancelled.
    #[error("what the user has chosen in the {} has no path that is a text: {}", kind.name(), names.join(", "))]
    WithoutPath {
        /// The kind of the dialog.
        kind: WidgetKind,
        /// What was chosen, as well as it can be shown.
        names: Vec<String>,
    },
    /// The platform could not show the dialog for files. The application was told that it was
    /// cancelled.
    #[error("the {} cannot be shown: {reason}", kind.name())]
    NoDialog {
        /// The kind of the dialog.
        kind: WidgetKind,
        /// What the platform says.
        reason: String,
    },
    /// The input was pushed while the backend carried out a call other than
    /// `perform`. So the user did not cause it: it is an echo of the call,
    /// which the backend must filter out.
    #[error("{event:?} is an echo of a call to the backend, not user input")]
    Echo {
        /// The input.
        event: InputEvent,
    },
}

/// The application a [`Poster`](crate::Poster) belongs to no longer exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the application no longer exists")]
pub struct ApplicationGone;
