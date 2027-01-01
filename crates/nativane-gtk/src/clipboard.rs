//! The clipboard of the desktop, for texts.

use std::cell::{Cell, RefCell};
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gdk, gio, glib};
use nativane_core::{CopyRequest, PasteRequest};

/// How long the program that has the text may take to give all of it. GDK waits for ever
/// for one that hangs.
const PATIENCE: Duration = Duration::from_secs(30);

/// The text is given by this process while it runs. When it ends, `gtk::Application` hands
/// it to the clipboard manager, if there is one.
pub fn copy(request: &CopyRequest) -> Result<(), glib::BoolError> {
    // There is always one, as GTK is initialized.
    let Some(display) = gdk::Display::default() else {
        return Ok(());
    };
    display
        .clipboard()
        .set_content(Some(&Text::new(request.text())))
}

pub fn paste(request: PasteRequest) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let cancellable = gio::Cancellable::new();
    let waiting = Rc::new(Cell::new(Some(request)));
    let late = Rc::downgrade(&waiting);
    let stop = cancellable.clone();
    glib::timeout_add_local_once(PATIENCE, move || {
        if let Some(request) = late.upgrade().and_then(|waiting| waiting.take()) {
            request.fail("the program that has the text does not give it");
            stop.cancel();
        }
    });
    let clipboard = display.clipboard();
    let read = clipboard.clone();
    let is_empty = move || {
        let formats = read.formats();
        formats.mime_types().is_empty() && formats.types().is_empty()
    };
    clipboard.read_text_async(Some(&cancellable), move |text| {
        let Some(request) = waiting.take() else {
            return;
        };
        match text {
            Ok(text) => request.answer(text.unwrap_or_default()),
            // What is there is no text, or there is nothing.
            Err(error) if error.matches(gio::IOErrorEnum::NotSupported) => request.answer(""),
            Err(_) if is_empty() => request.answer(""),
            Err(error) => request.fail(error.message()),
        }
    });
}

/// Has Copy and Cut of a TextArea, by the keys and the menus, and what is only selected in
/// it, which the middle button pastes, offer the text as [`copy`] does: GTK hangs with a
/// long one, see [`Text`]. Dragged text is still given by GTK.
pub fn copy_from_area(view: &gtk4::TextView) {
    view.connect_copy_clipboard(|view| {
        view.stop_signal_emission_by_name("copy-clipboard");
        copy_selection(view);
    });
    view.connect_cut_clipboard(|view| {
        view.stop_signal_emission_by_name("cut-clipboard");
        copy_selection(view);
        let buffer = view.buffer();
        buffer.begin_user_action();
        buffer.delete_selection(true, view.is_editable());
        buffer.end_user_action();
        view.scroll_mark_onscreen(&buffer.get_insert());
    });
    offer_selection(view);
}

fn copy_selection(view: &gtk4::TextView) {
    if let Some(text) = selected(&view.buffer()) {
        let _ = view.clipboard().set_content(Some(&Text::new(&text)));
    }
}

fn selected(buffer: &gtk4::TextBuffer) -> Option<glib::GString> {
    let (start, end) = buffer.selection_bounds()?;
    Some(buffer.text(&start, &end, false))
}

/// Has Copy and Cut of a TextInput offer the text as [`copy`] does. What is only selected
/// in it, and what is dragged out of it, is still given by GTK, which gives no way to do
/// that for it.
pub fn copy_from_entry(entry: &gtk4::Entry) {
    let Some(text) = entry.delegate().and_downcast::<gtk4::Text>() else {
        return;
    };
    let copy = |text: &gtk4::Text| {
        if let Some((start, end)) = text.selection_bounds() {
            let selected = Text::new(&text.chars(start, end));
            let _ = text.clipboard().set_content(Some(&selected));
        }
    };
    text.connect_local("copy-clipboard", false, move |values| {
        let text = values.first()?.get::<gtk4::Text>().ok()?;
        text.stop_signal_emission_by_name("copy-clipboard");
        copy(&text);
        None
    });
    text.connect_local("cut-clipboard", false, move |values| {
        let text = values.first()?.get::<gtk4::Text>().ok()?;
        text.stop_signal_emission_by_name("cut-clipboard");
        copy(&text);
        // What GTK does for Backspace over a selection can be undone, unlike
        // `delete_selection`.
        if text.selection_bounds().is_some() {
            text.emit_by_name::<()>("backspace", &[]);
        }
        None
    });
}

/// Does what the buffer of a view does for the primary clipboard, with a content of ours.
/// GTK is kept from it while the view is realized, which is when it does it.
fn offer_selection(view: &gtk4::TextView) {
    let buffer = view.buffer();
    let selection: Text = glib::Object::new();
    selection
        .imp()
        .0
        .replace(Source::Selection(buffer.downgrade()));
    view.connect_realize(|view| {
        view.buffer()
            .remove_selection_clipboard(&view.primary_clipboard());
    });
    let ours = selection.clone();
    view.connect_unrealize(move |view| {
        let primary = view.primary_clipboard();
        if primary.content().as_ref() == Some(ours.upcast_ref()) {
            let _ = primary.set_content(gdk::ContentProvider::NONE);
        }
        // GTK takes it away again, right after this.
        view.buffer().add_selection_clipboard(&primary);
    });
    let weak = view.downgrade();
    let offer = Rc::new(move |buffer: &gtk4::TextBuffer| {
        let Some(view) = weak.upgrade().filter(|view| view.is_realized()) else {
            return;
        };
        let primary = view.primary_clipboard();
        let is_ours = primary.content().as_ref() == Some(selection.upcast_ref());
        // Not `has_selection`, which GTK sets only after this handler of `mark-set`.
        match (buffer.selection_bounds().is_some(), is_ours) {
            // For those who keep what is selected.
            (true, true) => selection.content_changed(),
            (true, false) => {
                let _ = primary.set_content(Some(&selection));
            }
            (false, true) => {
                let _ = primary.set_content(gdk::ContentProvider::NONE);
            }
            (false, false) => {}
        }
    });
    let changed = Rc::clone(&offer);
    buffer.connect_changed(move |buffer| changed(buffer));
    buffer.connect_mark_set(move |buffer, _, mark| {
        if *mark == buffer.get_insert() || *mark == buffer.selection_bound() {
            offer(buffer);
        }
    });
}

/// The format that programs ask for.
const FORMAT: &str = "text/plain;charset=utf-8";

glib::wrapper! {
    /// A text for other programs and for the controls of this one.
    ///
    /// GDK writes a string through a converter, which it closes on this thread. On X11 a text
    /// of 256 KB or more goes in parts, and closing it waits for ever for the program that
    /// reads it (GTK 4.18). So this one writes the text itself, as it is.
    pub struct Text(ObjectSubclass<TextImpl>) @extends gdk::ContentProvider;
}

#[derive(Default)]
pub struct TextImpl(RefCell<Source>);

/// Where the text is from.
enum Source {
    Copied(Rc<str>),
    /// What is selected there, as it is when somebody asks.
    Selection(glib::WeakRef<gtk4::TextBuffer>),
}

impl Default for Source {
    fn default() -> Source {
        Source::Copied("".into())
    }
}

impl Text {
    fn new(text: &str) -> Text {
        let content: Text = glib::Object::new();
        content.imp().0.replace(Source::Copied(text.into()));
        content
    }
}

impl TextImpl {
    fn text(&self) -> Rc<str> {
        match &*self.0.borrow() {
            Source::Copied(text) => Rc::clone(text),
            Source::Selection(buffer) => {
                let text = buffer.upgrade().and_then(|buffer| selected(&buffer));
                text.map_or_else(|| "".into(), |text| text.as_str().into())
            }
        }
    }
}

#[glib::object_subclass]
impl ObjectSubclass for TextImpl {
    const NAME: &'static str = "NativaneText";
    type Type = Text;
    type ParentType = gdk::ContentProvider;
}

impl ObjectImpl for TextImpl {}

impl ContentProviderImpl for TextImpl {
    fn formats(&self) -> gdk::ContentFormats {
        gdk::ContentFormatsBuilder::new()
            .add_mime_type(FORMAT)
            .add_type(glib::Type::STRING)
            .build()
    }

    fn write_mime_type_future(
        &self,
        _: &str,
        stream: &gio::OutputStream,
        priority: glib::Priority,
    ) -> Pin<Box<dyn Future<Output = Result<(), glib::Error>> + 'static>> {
        // GDK asks only for one of the formats above.
        let bytes = glib::Bytes::from(self.text().as_bytes());
        let stream = stream.clone();
        Box::pin(async move {
            match stream.write_all_future(bytes, priority).await {
                Ok((_, _, None)) => Ok(()),
                Ok((_, _, Some(error))) | Err((_, error)) => Err(error),
            }
        })
    }

    fn value(&self, kind: glib::Type) -> Result<glib::Value, glib::Error> {
        if kind == glib::Type::STRING {
            return Ok(self.text().to_value());
        }
        let message = "there is only a text";
        Err(glib::Error::new(gio::IOErrorEnum::NotSupported, message))
    }

    /// Another program or widget has the clipboard now: nothing stays selected, as GTK
    /// does it.
    fn detach_clipboard(&self, _: &gdk::Clipboard) {
        let buffer = match &*self.0.borrow() {
            Source::Selection(buffer) => buffer.upgrade(),
            Source::Copied(_) => None,
        };
        if let Some(buffer) = buffer.filter(|buffer| buffer.selection_bounds().is_some()) {
            let caret = buffer.iter_at_mark(&buffer.get_insert());
            buffer.move_mark(&buffer.selection_bound(), &caret);
        }
    }
}
