# Dialogs for files

An OpenDialog and a SaveDialog are the platform's own: `GtkFileDialog`, `IFileOpenDialog` and `IFileSaveDialog`, `NSOpenPanel` and `NSSavePanel`. Users know them, they have the places and the search of the desktop, and in a sandbox only they give access to a file.

**Decision.** They are kinds with an owner like a Message (ADR 0024), and end with the first answer. The event `confirm` carries the paths. That is the first value of an event that is no property, so the spec gives it a name and a type as `payload`.

**The core answers for the inspection.** An action goes through the control everywhere else. Here the dialog may belong to another process (macOS, a portal on Linux), and searching the windows of the others for a text field breaks with each version. So `set_value` and `close` make the core report what the user would have done, and the backend closes its dialog when the node is destroyed. The backends have no code for it, and cannot differ.

**An answer counts also behind another window.** The core drops clicks on what is covered, as the control is still there to be clicked again. This dialog is not: the platform has closed it before anybody hears of the answer.

**On Windows each dialog has a thread of its own.** `IFileDialog::Show` returns only when its dialog is closed, and runs a loop until then. On the UI thread, turns would have to come with a timer, and the dialogs of two Windows would be nested: the answer of the first would wait until the user has ended the second. So `Show` runs on a thread with its own COM apartment, as in Chromium, and its answer comes with the next turn. To close it, the UI thread sends a message to a window of that thread, which first ends the question whether to replace a file, if that is open: it has a loop of its own, without whose end `Show` does not return. Between the dialog and its owner is a window that nobody sees: a dialog disables its owner and enables it again, at any moment for the UI thread, which would have a window disabled that it has just enabled. **What it costs:** Windows ties the input of the two threads together, as always when a window has an owner on another thread. Measured with a dialog that hung for 4 s: turns and posted work went on at once, and what was typed in another Window arrived after these 4 s. Activating the owner as such a dialog is taken back waited for it too, 6 s of 6, so the thread of the dialog passes the keyboard on itself, before it closes.

**A dialog of Windows behind another one is disabled by its thread,** as a message that does not wait, since a window of another thread is not among those that the backend disables itself. A dialog that is not on the screen yet would come up in front of everything and take the keyboard, so it is taken back and shown once it is in front again.

**The backends block the owner themselves** where the platform does not do it as for a Dialog. On Windows the backend disables the owner and enables it, in the same order as for Dialogs and Messages, and brings it to the front. If a portal shows the dialog, GTK blocks all windows that have no `gtk::WindowGroup`, but not the owner that has one. So every Window has one from the start, and the backend takes the pointer and the keys from whatever is covered.

**Hidden means closed.** No platform can hide its dialog and keep what the user has done in it. So a dialog that is hidden goes, and one that is shown again is a new one.

**A path that is no text cancels.** The alternatives were bytes as a second type of value in every binding, for names that hardly anybody has, or a text that cannot be opened, which fails later and elsewhere. The user has to hear of it, as the choice looked fine, so the core opens a Message. It is in English, as the library has no texts in other languages. The developer hears of it through the handler for errors.

**Without the capability it is cancelled** in place of an error. A program that ends its question in a handler goes on, and one that wants to do better can ask before.

**No "All files".** It would need a name in the language of the user, which GTK and Windows do not give. The filter is named by its patterns, `*.txt, *.md`.

**On macOS a delegate decides about extensions,** not the types of `allowedContentTypes`. These go by kinds of files: measured on macOS 27.3, a name without an extension gets `.jpeg` for `jpg`, and a proposed `new.png` becomes `new.txt`; by the documentation, `txt` stands for every plain text. The delegate says for each file whether it is offered, and gets the name before macOS asks whether to replace a file, so it can add the extension.

**A panel of macOS is a sheet** in the order of the others, and a Message that is opened over it is a sheet of the panel. A window that is hidden keeps the sheets of Dialogs and Messages, but not a panel, which takes no change. Each sheet is ended on the window that it was over, as AppKit does not say that any more once the lower one is gone, and would show it again by itself. `endSheet:` takes a panel down also while its own question is open, where `cancel:` only ends the question. A panel that was taken down gives no answer when it is shown a second time, so a new one is made. What it shows is drawn by another process, and no program can press its buttons. The tests therefore use the panels that AppKit still draws in the application itself, by a setting for the process of the test, which is documented nowhere.

**No extension is added with GTK.** Windows and macOS add it before they ask whether to replace a file. GTK does not add any, so a name that the backend completed later would replace a file without a question.
