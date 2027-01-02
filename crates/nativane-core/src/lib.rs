//! The portable part of Nativane. It has no OS, GUI or browser dependency.
//!
//! An [`Application`] owns the tree of nodes and every property value. A
//! [`Backend`] mirrors that tree onto one platform's controls: it receives
//! batches of [`Op`]s and reports what the user does as [`InputEvent`]s. The
//! documentation of [`Backend`] is the complete contract for its author.

mod application;
mod arena;
mod backend;
mod bind;
mod clipboard;
mod diff;
mod error;
mod event;
mod focus;
mod generated;
pub mod grid;
mod host_input;
mod image_file;
mod layout;
mod list;
mod parts;
mod post;
mod rows;
mod scale;
mod scroll;
mod shortcut;
mod signals;
mod tree;
mod turn;
mod value;

pub use application::{Application, Moment, is_application_id};
pub use backend::{
    Action, ActionError, Answer, Backend, BackendError, BackendInfo, CaptureError, Image,
    LayoutMode, MeasureRequest, Observed, Op,
};
pub use clipboard::{CopyRequest, PasteRequest};
pub use error::{ApplicationGone, InputError, TurnError, UsageError};
pub use event::{Event, Files, InputEvent, InputSink};
pub use focus::TabOrder;
pub use generated::*;
pub use host_input::{
    Given, HostInput, HostKey, InputRequest, InputStep, Inputting, InvalidKey, KeyPress, Modifiers,
    Place, PointerButton, clipboard_refused,
};
pub use image_file::{
    DecodedFile, FileShown, FilesShown, ImageFile, ImageFileError, Pictures, ShownFile,
};
pub use layout::{MAX_LENGTH, RootSizes};
pub use list::{ListRows, RowSource};
pub use parts::{Part, Parts};
pub use post::{POST_BUDGET, Poster};
pub use rows::{COLUMN_WIDTH, MAX_RECORDS, RecordSource, Row, TableRows, column_widths};
pub use scale::{OutsideLimits, Scale, SliderMove, progress_shown};
pub use scroll::{Around, View, cut_to_row, positions_to_show};
pub use shortcut::{InvalidShortcut, Key, Shortcut};
pub use signals::{EffectId, SignalId, WeakApplication};
pub use tree::{GRID_DEPTH, MAX_DEPTH};
pub use value::{
    Bytes, Insets, InvalidValue, Length, NodeId, Rect, Size, Strings, Value, ValueType,
};
