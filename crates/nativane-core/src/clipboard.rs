//! Copying a text to the clipboard and reading one from it: ADR 0031.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use crate::turn::Work;
use crate::{Application, Poster, TurnError, UsageError};

type PasteHandler = Box<dyn FnOnce(String)>;

/// The calls that no turn has passed on yet, and the questions without an answer.
#[derive(Default)]
pub(crate) struct Clipboard {
    waiting: RefCell<VecDeque<Call>>,
    handlers: RefCell<BTreeMap<u64, PasteHandler>>,
    last: Cell<u64>,
}

enum Call {
    Copy(String),
    Paste(u64),
}

impl Clipboard {
    /// Whether the backend still has to be told of a call.
    pub fn has_waiting(&self) -> bool {
        !self.waiting.borrow().is_empty()
    }
}

/// Without the characters that a text on the clipboard does not have, and with `\n` for
/// each line break.
fn tidy(text: String) -> String {
    if !text.contains(['\r', '\0']) {
        return text;
    }
    let text = text.replace('\0', "");
    text.replace("\r\n", "\n").replace('\r', "\n")
}

impl Application {
    /// Puts a text on the clipboard of the platform, in place of what is there, for a
    /// button "Copy link". Text controls copy by themselves.
    ///
    /// The backend gets it in the current or next turn. Line breaks become `\n`, which a
    /// backend writes as its platform has them, and NUL characters are left out, as with
    /// most platforms the text would end there. If the platform refuses the text, that is
    /// the [error of a turn](TurnError::NotCopied).
    ///
    /// Refused while something only computes, like a change of a source.
    pub fn copy_text(&self, text: impl Into<String>) -> Result<(), UsageError> {
        self.check_not_computing()?;
        self.ask_clipboard(Call::Copy(tidy(text.into())));
        Ok(())
    }

    /// Reads the text that is on the clipboard, and gives it to `handler`, with `\n` for
    /// each line break.
    ///
    /// The handler runs exactly once, in a later turn than this call and never inside it,
    /// as many platforms answer later, and some ask the user first. It gets an empty text
    /// if there is none on the clipboard, or if the platform or the user refuses. Why, if
    /// the platform says it, is the [error of a turn](TurnError::NotPasted). If the
    /// application ends before the answer, the handler is dropped.
    ///
    /// What a [`copy_text`](Self::copy_text) before this call has put there is what it
    /// gets. One that comes after it may be carried out before the answer, so that may be
    /// the text from before or after it.
    ///
    /// Refused while something only computes, like a change of a source. The handler is
    /// dropped then.
    pub fn paste_text(&self, handler: impl FnOnce(String) + 'static) -> Result<(), UsageError> {
        self.check_not_computing()?;
        let clipboard = &self.inner.clipboard;
        let id = clipboard.last.get() + 1;
        clipboard.last.set(id);
        let handler: PasteHandler = Box::new(handler);
        clipboard.handlers.borrow_mut().insert(id, handler);
        self.ask_clipboard(Call::Paste(id));
        Ok(())
    }

    fn ask_clipboard(&self, call: Call) {
        self.inner.clipboard.waiting.borrow_mut().push_back(call);
        self.inner.request_turn();
    }

    /// Passes the calls on to the backend, in their order.
    pub(crate) fn use_clipboard(&self) {
        loop {
            let call = self.inner.clipboard.waiting.borrow_mut().pop_front();
            let Some(call) = call else {
                return;
            };
            let poster = self.poster();
            self.inner.call_backend(|backend| match call {
                Call::Copy(text) => backend.copy_text(CopyRequest { text, poster }),
                Call::Paste(id) => backend.paste_text(PasteRequest {
                    id: Some(id),
                    poster,
                }),
            });
        }
    }

    /// The application has ended, so nobody is to get what is on the clipboard.
    pub(crate) fn drop_pastes(&self) {
        // Not borrowed any more, as this may call the application.
        drop(self.inner.clipboard.handlers.take());
    }

    fn answer_paste(&self, id: u64, text: String) {
        let handler = self.inner.clipboard.handlers.borrow_mut().remove(&id);
        if let Some(handler) = handler {
            handler(text);
        }
    }
}

/// A text that a backend is to put on the clipboard, see
/// [`Backend::copy_text`](crate::Backend::copy_text). It may be taken to another thread.
pub struct CopyRequest {
    text: String,
    poster: Poster,
}

impl CopyRequest {
    /// The text. Its line breaks are `\n`, and it has no NUL.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The platform has not taken the text. `reason` is for the developer: what the
    /// platform says, and nothing of what is on the clipboard.
    pub fn fail(self, reason: impl Into<String>) {
        let error = TurnError::NotCopied(reason.into());
        // Fails if the application has ended.
        let _ = self.poster.post(|app| {
            app.inner.enqueue(Work::Failed(error));
        });
    }
}

impl fmt::Debug for CopyRequest {
    /// Without the text, which may be a password.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CopyRequest").finish_non_exhaustive()
    }
}

/// The question for the text on the clipboard, see
/// [`Backend::paste_text`](crate::Backend::paste_text).
///
/// It is answered on any thread and at any time, also within the method of the backend: the
/// application gets the answer in a later turn, which is requested. One that is dropped
/// has the answer that there is no text.
pub struct PasteRequest {
    /// `None` once it is answered.
    id: Option<u64>,
    poster: Poster,
}

impl PasteRequest {
    /// The text on the clipboard, with any line breaks; empty if there is none.
    pub fn answer(mut self, text: impl Into<String>) {
        self.post(text.into(), None);
    }

    /// The platform refuses to give the text, or cannot. The application gets an empty one.
    /// `reason` is for the developer: what the platform says, and nothing of what is on
    /// the clipboard.
    pub fn fail(mut self, reason: impl Into<String>) {
        self.post(String::new(), Some(TurnError::NotPasted(reason.into())));
    }

    fn post(&mut self, text: String, error: Option<TurnError>) {
        let Some(id) = self.id.take() else {
            return;
        };
        // Here, as this may be a thread that nobody waits for.
        let text = tidy(text);
        // Fails if the application has ended.
        let _ = self.poster.post(move |app| {
            if let Some(error) = error {
                // Before the handler, which may panic. The turn gets to it after that.
                app.inner.enqueue(Work::Failed(error));
            }
            app.answer_paste(id, text);
        });
    }
}

impl Drop for PasteRequest {
    fn drop(&mut self) {
        self.post(String::new(), None);
    }
}

impl fmt::Debug for PasteRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PasteRequest").finish_non_exhaustive()
    }
}
