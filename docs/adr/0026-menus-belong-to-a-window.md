# Menus belong to a Window

A Window can have a menu bar. The three platforms with menus disagree about nearly all of it: whose the bar is, who looks for the key of a shortcut and when, and what "Copy" acts on.

**Decision.** A Menu is a child of its Window, next to the content, and what is in it are nodes like any other. The core checks shortcuts, knows which items can be operated, and says which keys the control with the focus keeps. The backend shows the bar as its platform has it and reports `Click`.

**Why the Window, if macOS has one bar for the application?** An item acts on a window: "Save" on the one in front. On Windows and GTK4 each window has its bar, so a bar of the application would have to be copied into each, and its items would not know which one is meant. The other way is easy: on macOS the bar shows the Menus of the Window in front, and changes with it. If that Window has none, or none is open, it shows what it shows today.

**What macOS has of its own** stays: the menu of the application, "Edit" and "Window". There,

- `about`, `settings` and `quit` go into the menu of the application, wherever the application has put them, in place of the entries there; a Menu that is left empty by that is not shown, and neither is a Separator that is left at an edge or behind another one;
- a Menu with an item of the role `copy` takes the place of "Edit". The keys for editing work in a text field only through the items there, so the backend sends them to the field itself when no enabled item does: a Menu without "Select All", or with "Copy" disabled, must not take Cmd+A or Cmd+C from the user;
- a shortcut of the application comes before the same one in these menus, such as `Ctrl+W` or `Ctrl+M`;
- behind a Dialog, the items of the application do nothing, as everywhere. The editing roles go on, as they act on the text field in the Dialog, whose keys work through them.

**Children, not a property.** `child` takes the Menus in any order with the content, and the Window still has at most one child that is laid out. The alternative was a method `menus(...)`; it would need rules of its own for moving, removing and destroying, and paths in the inspection. A Menu has no frame: it is outside the content, and on macOS outside the window.

**The core has the rules for keys** ([Menus](../architecture.md#menus)). GTK4 gives a key to the control with the focus first, Windows translates it before any control sees it, and AppKit asks the menu before the field. With each platform's own order, Delete would delete a file on Windows while the user corrects its name. So `WidgetKind::keeps` says which keys a control has for itself, and `InputSink::shortcuts` which items a window has at this moment. The backend only finds out which key was pressed, by the letter as its platform does.

**`Plus` and `Minus` have names,** because `+` divides the parts of a shortcut and because a program with a zoom wants the key, not the character: on a US keyboard `+` needs Shift, and users press Ctrl and that key without it. So they cannot be combined with `Shift`.

**A letter needs `Ctrl`.** `Alt` and a letter opens a menu on Windows and types a character on a Mac. A shortcut that would work on one platform alone is refused on all.

**The keys of text fields are refused, also for an item with the role.** It has them already. So `shortcut` and `role` can be set in either order, and a text that is wrong is wrong everywhere.

**`quit` is done by the core,** on `Click`: it asks each Window to close, in the order of their creation, as the button of the window does. The editing roles are done by the platform, as only it knows the selection, the history and the clipboard. They push no `Click`. Neither they nor `quit` call a handler, because AppKit sends such items straight to the control or the application.

**On the web there are none.** A browser keeps many shortcuts for itself, and has no control for a menu bar. A program with Menus runs there unchanged: the nodes exist and nothing shows them. An error, as for a second Window, would force every program to ask first.

**A context menu** is a Menu that belongs to a node instead of a Window, with the same items and the same code in the backends.

- **Not a child.** As one, it would have a place in the order of the children, take a slot in a ScrollView, and be refused in a Label. So a node has one next to its children, and the backend is told of it with an op of its own, `SetContextMenu`. The core always sends `None` before it destroys the node or the Menu or gives the node another one. A node that is only taken away or hidden keeps its menu, so a backend also closes an open one when its node leaves its parent or is hidden, where the toolkit does not do that itself.
- **The core says which one opens,** with `InputSink::context_menu_at`. The platforms agree on the innermost one, but not on what a disabled control does, and none of them knows that a Menu has no visible entry.
- **A Menu in use is refused,** where a child would be moved. Who gives one Menu to several nodes means a menu for each, and would find it at the last one only.
- **The row is selected first.** On macOS a right click leaves the selection and marks the row, so a handler would have to ask which row was meant. That needs an event with a record, and the same program would delete other rows on another platform.
- **Its shortcuts are only shown.** They belong to the bar, where the user can look them up. If they worked, it would have to be decided for each node with the focus which menu counts, and the same key twice, in the bar and here, is the usual case.
- **A TextInput keeps the menu of its platform** inside a node that has one: without Cut, Copy and Paste there, a menu on a form would take something away from each field in it.
