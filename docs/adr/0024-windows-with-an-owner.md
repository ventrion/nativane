# Windows with an owner

A Dialog is a window over another one, and the user cannot operate that one meanwhile. A Message works the same way, and so will the file dialogs.

**Decision.** The core knows the owner. `open(dialog, owner)` makes the Dialog a root and sends the op `Open`. One rule says who can be operated: of a Window and everything that is open over it, only the last one opened that is shown. The core enforces it for actions and for input that waits, and the platform for the user. A window closes the Dialogs over it before itself.

**Why the core, if every platform has modal windows?** The platform only stops what the user does from then on. A second click of a double click is already in the queue, and an action of the inspection does not come from the user at all. Both would reach a window that the application believes to be out of reach.

**Two Dialogs over one window.** Work that was posted may open a message while a Dialog is open. The alternatives were:

- *Refuse it.* Then every message needs a check for whether something is open, and is lost otherwise.
- *Put it over the Dialog in front.* It would be closed with that one: `message.open(window); progress.close()` would close the message before anybody has seen it.
- *Wait until the first one is closed,* as AppKit does with two sheets of one window. The application would believe it to be shown.

So both belong to the window that they were opened over, and the later one is in front. A backend whose platform has another order, as AppKit, has to arrange for that ([ADR 0018](0018-appkit-backend.md)).

**`closed` runs for a Dialog that goes with its window,** as it does for every window at `quit`: it is where an application lets go of what it holds for the Dialog. `destroy` on the owner stays without events, as for every node.

**The core also finds the primary button.** The platforms differ: on macOS Enter presses the default button although another one has the focus, on Windows the button with the focus becomes the default one, with GTK a Checkbox takes Enter, and a browser knows this only in a form. A TextInput has the event `submit` besides. With the platforms' own means the same interface would do different things. The backends report only that nothing took the key. The price is that a platform does not show the button as pressed.

**And it has a say in the first focus.** A Button with the focus presses itself, so a Dialog whose first control is "Cancel" would cancel on Enter while "Delete" has the colour, and delete on a Mac where buttons get no focus. The backend says which control its platform would focus first, and the core answers with the primary button where that control is a Button (`InputSink::initial_focus`).

## A Message

**It is a kind of its own with three named buttons,** and the core treats it as one more root with an owner. Every rule about order, covering and closing is the same code as for a Dialog.

**The core decides what Enter and Escape answer.** A backend reports the button that was pressed (`Answer`), or `Enter` and `CloseRequested` as for a Dialog. Whether Escape cancels, confirms or does nothing follows from the buttons there are. The dialogs of the platforms each have a rule of their own.

**The first answer marks it as closing,** before the handler runs. What waits in the queue is then dropped as for any window that closes, so a double click answers once also where the platform still shows the dialog.

**The button that confirms is always there.** With an empty text for all three the user could not go on. NSAlert, `TaskDialogIndirect` and `GtkAlertDialog` add a button then, each with another text. The core stores "OK" instead, so no backend has to know.

**`destroy` takes a question back.** It has no `close`: that runs `closed`, which would be an answer that the user did not give.

**On the web it is the `dialog` element of the Dialog** with `role="alertdialog"` and buttons of our own. `window.confirm` stops the page, has two buttons and cannot name them.

**With GTK4 it is a window of our own,** built like that of GTK's message dialog and with the same classes of the theme, not a `GtkAlertDialog`. An `AlertDialog` makes a private window from what it holds when it is shown, so a property that changes later would not show. Neither the inspection nor the rule for a held key could reach its buttons, but by searching the windows of the application for one that GTK promises nothing about. And it reads `_` in the text of a button as the mark of a shortcut. It could be closed without an answer, with a `GCancellable`, which is not enough. Buttons that would make the window wider than 600 pixels, or than the screen, are one below the other, with the one that confirms at the top, as GNOME has them. The window is as wide as its texts, not only as its buttons: the text wraps at 60 characters, and the title, whose font is larger, at 36.

**The second click of a double click presses nothing elsewhere.** The first may open a Message or answer one, and the second is then a click on a button that nobody has seen. The core cannot drop it, as it names a node that is open and may be pressed, so the backends see to it, also for the Buttons of Windows and Dialogs. A browser counts the clicks of a series whatever they fall on, so the web only keeps where the first fell. GTK counts for each widget, so that backend keeps the last press of the application, and ends a series when the pointer moves on, as far as it can tell: it knows no place on the screen, only one in a window.
