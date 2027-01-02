# Nativane

Nativane is a code-first UI toolkit that drives each platform's own controls from one language-independent API, and lets a coding agent inspect, operate and correct the running UI.

## Language

### Structure

**Node**:
One element of the UI tree, identified by a handle and owned by the core.
_Avoid_: Element, component, view

**Widget kind**:
The type of a node (Button, Column, ...), defined in the API spec.
_Avoid_: Class, control type

**Dialog**:
The widget kind of a small window over another one, with what the application puts into it, which the user cannot go behind until it is closed.
_Avoid_: Modal, popup, sheet

**Message**:
The widget kind of a question to the user, or something to tell, in the platform's own form, with up to three buttons.
_Avoid_: Alert, message box, alert dialog

**ScrollView**:
The widget kind that shows a part of its one child, and scrolls to the rest, in one direction.
_Avoid_: Scroll area, scroller, viewport (which is the part that is seen)

**Select**:
The widget kind that shows one of several options and lets the user choose another from a list.
_Avoid_: Combo box, drop-down, pop-up button, picker

**RadioGroup**:
The widget kind that shows all of its options one below the other, each with a radio button, of which the user chooses one.
_Avoid_: Radio button (that of one option), radio list, choice group

**Option**:
One text of a Select or a RadioGroup to choose from. The chosen one is the `value`, by its text and not by its place.
_Avoid_: Item, entry, index

**Toggle**:
The widget kind of a switch that is on or off, with its text before it.
_Avoid_: Switch (a keyword of several host languages), toggle button

**Grid**:
The widget kind that places its children in rows and columns, which they fill row by row.
_Avoid_: Form, table

**Cell**:
The place of a child in a Grid: a row, and one or more columns of it. Also where a Table shows one text.
_Avoid_: Slot, area

**Tabs**:
The widget kind that shows one of several pages, with a row of tabs above it. Which one is its `value`.
_Avoid_: Notebook, tab view, tab control, TabBar

**Tab**:
A page of Tabs: a node with one child, and the text by which the user chooses it. The page that is not shown is a hidden page.
_Avoid_: Tab item, panel

**Table**:
The widget kind that shows the texts of many records as rows, which the user can select.
_Avoid_: List view, grid, tree view

**List**:
The widget kind that shows records as rows of nodes, all equally high, which a function of the application builds. Only those in view and some around them exist.
_Avoid_: List view, virtual list, repeater

**TableColumn**:
A column of a Table, with its header. It is a child of the Table and of nothing else.
_Avoid_: Field, header

**Separator**:
The widget kind of a line across its container, between what comes before it and after it.
_Avoid_: Divider, rule, spacer

**Menu**:
The widget kind of a list of commands that opens. Those of a Window are its menu bar.
_Avoid_: Menu strip, submenu (it is a Menu in a Menu)

**Context menu**:
A Menu that belongs to a node and opens there, with the right button for example. It is no child of the node.
_Avoid_: Popup menu, shortcut menu, right-click menu

**MenuItem**:
The widget kind of one command in a Menu.
_Avoid_: Command, menu entry, action (which is something the inspection performs)

**Shortcut**:
The keys that choose a MenuItem while its Menu is closed, such as `Ctrl+S`.
_Avoid_: Accelerator, key equivalent, hotkey

**Role**:
What a MenuItem is for, if it is one that every platform has, such as "Quit" or "Copy".
_Avoid_: Standard item, stock item

**TextArea**:
The widget kind of a text field with several lines, which scrolls by itself. Its value has a line feed between two lines, on every platform.
_Avoid_: Textarea, TextView, Editor, MultilineInput

**Slider**:
The widget kind of a handle on a line that the user moves to choose a number.
_Avoid_: Scale, range, trackbar (the names of single platforms)

**Image**:
A control that shows the picture in a file, PNG or JPEG, which the application gives as bytes.
_Avoid_: Picture alone for the control, icon

**ProgressBar**:
The widget kind of a bar that shows how far something is, or that something goes on.
_Avoid_: Progress indicator, gauge

**Property**:
A typed, named value on a node, defined in the API spec. Its current value lives in the core.
_Avoid_: Attribute, option

**Root**:
A node without a parent that a platform surface displays. A Window is a root, and so is a Dialog, a Message or a dialog for files that is open.
_Avoid_: Top-level, frame (a frame is a rectangle)

**Embedded Window**:
A Window whose content is in a widget that another application has put into its own window, or in an element of a page.
_Avoid_: Panel, plug, foreign root

**Owner**:
The root that a Dialog, a Message or a dialog for files was opened over: a Window or a Dialog. The user cannot operate it while that is shown.
_Avoid_: parent, transient parent

**Dialog for files**:
The platform's own dialog in which the user chooses files: an OpenDialog or a SaveDialog.
_Avoid_: file chooser, file picker, panel

**Primary button**:
The Button that Enter presses in its Window or Dialog unless the control with the focus takes the key.
_Avoid_: default button

**Id**:
The application-chosen string that names a node for tests and agents. Not the handle.
_Avoid_: Name, key, test id

**Name**:
What screen readers call a node: its `accessible_label`, or else the text of the Label whose `names` it is, or else its own `text`.
_Avoid_: Id (which is for tests and agents), caption, buddy

**Group**:
A Column, Row or Grid with a name or a description, as screen readers hear it: what is in the container is in the group. Without both it is no group.
_Avoid_: group box, landmark, region

**Handle**:
The opaque number that refers to a node across the API. It goes stale when the node is destroyed.
_Avoid_: Pointer, reference

### Execution

**Backend**:
The part that mirrors the core's tree onto one platform's controls (GTK4, web, headless, ...).
_Avoid_: Renderer, driver, platform layer

**Op**:
One change the core asks a backend to make to its mirror.
_Avoid_: Command, patch, mutation

**Turn**:
One pass of the core: handle input events, settle state, apply ops, lay out.
_Avoid_: Tick, frame, render

**Step**:
One round of the platform's loop, for a program that has a loop of its own and drives the platform's with it.
_Avoid_: Tick, pump, iteration

**Input event**:
What the user did to a platform control, reported by the backend to the core.
_Avoid_: Platform event, signal

**Event**:
What the core tells the application's handler, defined in the API spec.
_Avoid_: Callback, notification

**Signal**:
A changeable value that properties can be bound to. The value lives in the host language, the ordering in the core.
_Avoid_: Store, observable, atom

**Effect**:
A callback that runs after the signals it depends on have changed, and that belongs to a node.
_Avoid_: Binding, watcher, subscription

**Bound property**:
A property that follows a signal: after every turn it has the signal's value.
_Avoid_: Data binding, two-way binding (see Binding, which is something else)

**State**:
A signal whose value the application sets. A derived signal is computed instead.
_Avoid_: Store, variable

**Input**:
A signal, or records, from whose value a derived signal is computed and which it follows. It is named when the signal is made. Below the bindings it is called a dependency.
_Avoid_: Source, argument, input event (which is something else)

**Records**:
A list of the application whose items change in place and are found by their key. It is a signal; one of its items is a record.
_Avoid_: Model, data source, collection, items

**Key**:
The text by which the application names a record, of which no two in a list have the same, or a page of Tabs, which without one is named by its text.
_Avoid_: Index, id (which names a node), position

**Row**:
What a Table or a List shows of one record. That of a Table is no node; that of a List is the node that the application builds for it, with what is in it.
_Avoid_: Item, line, entry

**Sender**:
What another thread gives values to the application through. The handler that gets them stays on the thread of the application.
_Avoid_: Channel, proxy

**Host language**:
The language the application is written in.
_Avoid_: Client language

**Frame**:
A node's rectangle in logical pixels, relative to its parent.
_Avoid_: Bounds, geometry

**Picture**:
What the platform draws of a root at one time. A platform may lay out only with it, so after the turn that has made the change. A root is current when its last picture shows the last change, and outdated until then.
_Avoid_: Frame, repaint

**Out of view**:
A node that is shown, but of which the user sees nothing without scrolling. It is not invisible: `visible` is about what the application wants.
_Avoid_: Hidden, offscreen, clipped

### Interoperability

**API spec**:
The data files in `spec/` that define every widget kind, property, event and enum.
_Avoid_: Schema, IDL

**Binding**:
The generated, idiomatic API for one host language.
_Avoid_: Wrapper, SDK

**Typed handle**:
What a binding gives the application for a node: a handle that knows its widget kind, and builds and changes the node.
_Avoid_: Builder, widget object

**Native host**:
A node whose content is a platform widget supplied by the application.
_Avoid_: Embed, foreign view

**Part**:
A place in the widget of a native host that has a name and a frame, such as a bar of a chart. An agent sees it and can click it. It is no node. On a canvas the user chooses it, as an option of a RadioGroup.
_Avoid_: Item, region, hotspot

**Extension**:
A library of its own that makes a widget and knows nothing of Nativane, with the bindings that are generated from its description.
_Avoid_: Plugin, add-on, module

**Description**:
The file from which everything about an extension is generated, in the format of the API spec.
_Avoid_: Manifest, schema, IDL

**Instance**:
What an extension makes for one node: the widget and what belongs to it. It ends with the node.
_Avoid_: Object, context

**Call**:
Something that the application has the widget of an extension do, such as `reload`. It is no property, as it leaves no value behind.
_Avoid_: Command, method, action (which is something the inspection performs)

**Shape**:
One entry of a drawing that an application gives to an extension at once, such as a circle with its place and size.
_Avoid_: Op (see there), primitive

**Drawing**:
All that an extension with shapes shows at one time: a list of shapes, each on top of those before. A new one takes the place of the last.
_Avoid_: Picture (which is what an Image shows), scene, frame (which is a place)

**Pen**:
With what a function of the application draws on a canvas. It writes the drawing, and is written by hand in each language.
_Avoid_: Context, painter

**Glide**:
The way of a number in a drawing from its last value to a new one, with the pictures.
_Avoid_: Animation (which is what the user can switch off), transition, tween

**Clipboard**:
Where the platform keeps what was copied, for all programs. On macOS it is called the pasteboard.
_Avoid_: Pasteboard, selection

**Capability**:
A named feature a backend may or may not have, queried at run time.
_Avoid_: Feature flag

### Agent tooling

**Inspection**:
Reading the running tree, frames and issues, and performing actions, through the inspection protocol.
_Avoid_: Debugging, devtools

**Action**:
A simulated user operation on a node, carried out through the platform control.
_Avoid_: Event (an event is what results)

**Issue**:
A defect the inspection finds by itself, such as clipped text or a duplicate id.
_Avoid_: Warning, lint

**Conformance suite**:
The scenarios every backend must pass unchanged.
_Avoid_: Integration tests
