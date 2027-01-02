# A container with a name is a window on Windows, once somebody asks

The contract is in section 2 of the architecture document, under "First widget set".

A Column, a Row or a Grid is no control: it only places what is in it. With a name it is a group for screen readers, which say "Address, group" before the first field in it. GTK4 and a browser have a widget and an element for it. On Windows and macOS a container has nothing of its own. AppKit lets any object be an element for the accessibility, with a parent and children that we say. Windows knows windows, and two interfaces for screen readers: UI Automation, and MSAA, by which NVDA reads the controls of Windows, such as `Button`, `Edit` and `ComboBox`.

**A trial came first.** It had a group with a text field and a button, a group in that, one around a NativeHost and one in a ScrollView, made in each way worth considering, and a client in another process that prints both trees, the way from each control up, what is at a point and what has the focus. It ran on Windows Server 2025.

| Way | UI Automation | MSAA |
|---|---|---|
| A provider for the window around, with the groups as fragments, that overrides the providers of the controls (`IRawElementProviderHwndOverride`) | right, but the window itself changes: its title bar comes before the content, and a ScrollView loses its name | no group, neither down from the window nor up from a control |
| The same with `GetEmbeddedFragmentRoots` | the groups are there, empty, and the controls stay beside them | no group |
| A box beside the controls, as in the dialogs of Windows (`BS_GROUPBOX`) | a group with nothing in it | the same. NVDA guesses from the places what is in it |
| Another parent for a control by annotation (`PROPID_ACC_PARENT`) | nothing changes | only the way up is right |
| **A window for the group, with the controls in it** | right | right |

## Decisions

**A group is a window,** of the class `Nativane.Group`, with the role and the name by annotation, as the window around the buttons of a RadioGroup has them. All the rest comes from Windows: the order, the places, what is at a point, the events, and that a group is gone for whoever still holds it. No object of ours answers a screen reader, so none can be asked after its end.

**It is made when somebody asks.** A window with a name costs 0.3 ms, and most applications are never asked. Who wants to know what a window or a control is sends it `WM_GETOBJECT`. Windows itself sends none: not on a Windows Server 2025 of GitHub with an application that starts, comes to the front, gets letters in a TextInput and a TextArea and opens the list of a Select, nor with the input methods for Chinese and Korean. That machine has no touch screen, so the touch keyboard was not tried. With the first question that reaches a window of the application, or a control that can have the focus, the backend makes the groups, before it answers. So also the first answer is right, unless they have to wait. From then on a group is made together with its controls.

**They wait for two things.** One is a change that the backend is in the middle of: then they come at the end of that. The other is what the user holds: a Button that is pressed, the thumb of a Slider, a selection that is being drawn, the open list of a Select. Windows ends these when a control changes its window, and a click that has just brought the window to the front could be lost that way. So as long as a window of the thread has the mouse captured, nothing is made, by no turn either. `EVENT_SYSTEM_CAPTUREEND` tells when that is over.

**Nothing else knows of the groups.** For the layout, the inspection and the ScrollViews a control is where it would be without them: in the window, the view, the page or the row that holds it. Only where Windows is told its place, the corner of its group is taken off (`groups.rs` in `nativane-win32`).

- **It looks as without the group,** as a container draws nothing itself. The window of the group is as large as the container and all controls in it, which may stick out, but its region has the places of these controls alone. So it cuts nothing off, and hides nothing that is in the gaps between them, such as a control of another container that sticks out of that. At a point in a gap one finds what is there without a group, in most cases the window around. The place that a screen reader is told is that of the whole group. `WM_PRINT`, which draws a minimized window, knows nothing of regions, so the backend applies it there.
- **In a ScrollView** a group may be longer than Windows can count, with 16 bits. Its window ends 16,384 pixels from the corner of the view.
- **A group without a size** and without controls is not shown, as UI Automation leaves out such a window and MSAA does not.

**A disabled group says so by annotation** (`PROPID_ACC_STATE`), which both interfaces read. Its window stays enabled, or a ScrollView in it would not scroll any more.

**A control changes its window when the name of its container comes or goes,** as it does when the application moves it. It keeps its text, its selection, what can be undone and the focus. Windows tells of the focus once more, and an open list of a Select closes. A name that only changes moves nothing.

**No control is lost with a group.** Windows destroys what is in a window with it. So a group whose name is gone, or that is destroyed, ends only after all controls of the turn are where they belong. And while the application goes on, all windows of nodes end in one place (`ending.rs`), which looks at what is really in them: what belongs to a node that stays is taken out before, and put where it belongs. Only a TextArea that is made anew for another `wrap` ends its old control by itself, and that has nothing in it.

**The keys do the same as before.** `IsDialogMessage` moves the focus with Tab and with the arrows from one Button to the next, also into a group and out of it. A test compares Tab, the arrows, Enter, Escape and a letter with Alt in each control before and after the first question. Alt and a letter reach no control in either case, also none of the application with an `&` in its text.

**On macOS a group is an element** (`NSAccessibilityElement`) that asks the backend for everything when it is asked. It was there already. It says now whether it is disabled, and one whose name is gone says nothing and is reported as destroyed.

## Rejected

- **The provider that overrides.** It is the way that Microsoft has for this, and right for a screen reader that uses UI Automation alone, such as Narrator. But NVDA reads a button with MSAA and goes up from there. An object of our own for MSAA would not help: NVDA takes a window with a provider as one for UI Automation, and replaces the parent that MSAA gives it by the element of that window (`correctAPIForRelation`). The group would be lost for the most used free screen reader.
- **A window for each group from the start.** It is simpler, but 100 groups would cost every start 30 ms, for nearly nobody.
- **A window for every container.** Nobody wants to hear of the others.

## Consequences

- While a screen reader runs, a container with a name is one more window. In a List that is one for each row that has one.
- The first question may come in the middle of typing. What an input method holds at that moment ends, as with every control that moves.
- While the user holds the mouse button, a screen reader that has just come finds the controls without their groups. It hears of the groups as of everything that is new.
- A name that comes or goes while the user drags a control in that container ends the drag.
- Some programs for other things ask, too, such as password managers and tools for tests. Then the groups are made as well.
- A Label asks for nothing. Who begins at one and goes up finds the group at the second question. A screen reader begins at a window or at the focus.
- No real screen reader was tried yet. What NVDA does is read from its source.
