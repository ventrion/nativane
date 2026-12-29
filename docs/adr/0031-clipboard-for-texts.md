# The clipboard, for texts

`ui.copy_text(text)` and `ui.paste_text(handler)`. The contract is in section 2 of the architecture document.

**Two calls, and only texts.** Copy and paste belong to the text controls, which have both with all that a platform adds: styles, undo, the middle button on Linux. What is left is a button such as "Copy link", and seldom one that reads. Pictures, files and formats of an application would need a type in every language and a list of what is there. They can be added beside these two without changing them.

**Reading answers in a handler.** GTK and browsers answer later in any case, and macOS asks the user, during which its call does not return. So no language has a call that returns the text, also not where the platform could. The answer is posted: it comes in a later turn on every platform, so that nobody relies on one that is quick, and a handler that asks again each time cannot keep a turn going.

**An empty text for every "no".** Whether nothing was copied, a picture was, or the user has refused is not told apart. A program would do the same in each case, and macOS and browsers do not say it reliably. An error value in four languages for that would have to be written by everybody and looked at by nobody. Why the platform has failed, if it says so, goes to the handler for errors, as with the dialogs for files (ADR 0028): a page from `http` has no clipboard at all, and a developer has to find that out. A copy that fails is told in the same way, as the user sees nothing.

**No capability.** Every backend has a clipboard, and whether a browser allows it is known only at the moment of the click. An application that hid its button before would guess.

**The core keeps the handlers and one form of the text.** A request that goes to the backend can be taken to another thread and answered there. One that a backend loses is answered with an empty text when it is dropped, so "exactly once" does not depend on each branch of five backends. Line breaks and NUL are handled in the same place. A NUL cannot be kept: the format of Windows ends there, and so do the texts of GTK.

**Windows and macOS use a thread of their own.** Only one program at a time can have the clipboard of Windows open, and Windows does not say when it is free, so one has to try again; browsers do so too. And a text that another program has only promised is made while the caller waits. On macOS the call waits for the user. On the UI thread both would stop the interface. The thread does one request after the other, which keeps the order; a copy after a question therefore waits for the answer there, while GTK and browsers do not have it wait. So the contract leaves open which text such a question gets. At the end the application waits for this thread, at most 2 s, so that "Copy and quit" works.

- **Windows:** another program may keep the clipboard for 1 s, with a try every 10 ms. The memory for the text is filled before the old content is thrown away.
- **GTK:** GDK waits without a limit for a program that hangs, so a question ends after 30 s. A content provider of our own writes the text. With `gdk_clipboard_set_text` alone, GTK 4.18 hangs on X11 as soon as another program reads 256 KB or more: it closes its converter on the main thread, and waits there for an event that only this thread could handle. Text controls of GTK copy like that, so a long text from a TextArea still has this fault.
- **The web:** `navigator.clipboard`. `document.execCommand` was the other way for pages from `http`. It is obsolete, needs a selection in the document, and takes the focus for that, and it cannot read.

**The inspection does not reach it.** What is on the clipboard comes from other programs, often a password, and an agent that inspects an application has no reason to get it. It could be given only what the application itself has copied, but nobody could tell the two apart. A test reads it with the headless backend, whose clipboard belongs to the application: `Headless::clipboard` and `set_clipboard`.

**Tests leave the clipboard of the user alone.** An application with `NATIVANE_BACKGROUND=1`, which every script sets for the tests on a Mac that somebody works on, has one of its own, with the number of the process in its name. Where macOS has none for the process, as for one that was started over ssh, a place in the memory of the process stands in for it, so the suites run there too; without the variable such an application hears that there is no clipboard. A variable of its own would be one more to forget, and the purpose is the same: that nobody is disturbed. In the container for GTK and on the runner of GitHub for Windows nobody is there, so the tests use the real one.

Looked at and not taken: a signal that follows the clipboard. It would read it all the time, which macOS and browsers are about to forbid.
