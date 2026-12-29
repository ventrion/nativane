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
    let text: Text = glib::Object::new();
    text.imp().0.replace(request.text().into());
    display.clipboard().set_content(Some(&text))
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
pub struct TextImpl(RefCell<Rc<str>>);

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
        let bytes = glib::Bytes::from(self.0.borrow().as_bytes());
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
            return Ok(self.0.borrow().to_value());
        }
        let message = "there is only a text";
        Err(glib::Error::new(gio::IOErrorEnum::NotSupported, message))
    }
}
