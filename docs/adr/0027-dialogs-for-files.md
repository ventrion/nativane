# Dialogs for files

An OpenDialog and a SaveDialog are the platform's own: `GtkFileDialog`, `IFileOpenDialog` and `IFileSaveDialog`, `NSOpenPanel` and `NSSavePanel`. Users know them, they have the places and the search of the desktop, and in a sandbox only they give access to a file.

**Decision.** They are kinds with an owner like a Message (ADR 0024), and end with the first answer. The event `confirm` carries the paths. That is the first value of an event that is no property, so the spec gives it a name and a type as `payload`.

**The core answers for the inspection.** An action goes through the control everywhere else. Here the dialog may belong to another process (macOS, a portal on Linux), and searching the windows of the others for a text field breaks with each version. So `set_value` and `close` make the core report what the user would have done, and the backend closes its dialog when the node is destroyed. The backends have no code for it, and cannot differ.

**An answer counts also behind another window.** The core drops clicks on what is covered, as the control is still there to be clicked again. This dialog is not: the platform has closed it before anybody hears of the answer.

**Hidden means closed.** No platform can hide its dialog and keep what the user has done in it. So a dialog that is hidden goes, and one that is shown again is a new one.

**A path that is no text cancels.** The alternatives were bytes as a second type of value in every binding, for names that hardly anybody has, or a text that cannot be opened, which fails later and elsewhere. The user has to hear of it, as the choice looked fine, so the core opens a Message. It is in English, as the library has no texts in other languages. The developer hears of it through the handler for errors.

**Without the capability it is cancelled** in place of an error. A program that ends its question in a handler goes on, and one that wants to do better can ask before.

**No "All files".** It would need a name in the language of the user, which GTK and Windows do not give. The filter is named by its patterns, `*.txt, *.md`.

**No extension is added with GTK.** Windows and macOS add it before they ask whether to replace a file. GTK does not add any, so a name that the backend completed later would replace a file without a question.
