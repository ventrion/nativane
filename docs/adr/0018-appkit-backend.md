# AppKit: the controls lie side by side in the content view, and turns run when the loop is about to sleep

The contract is in sections 3, 5 and 7 of the architecture document. What is said here of macOS was tried on macOS 15 and 26, on a screen with one pixel for each point, and what two pixels change on macOS 15 alone, except where it says otherwise.

## The controls of a window

**All controls are subviews of the content view, as with Win32 ([ADR 0017](0017-win32-backend.md)). A Column or Row has no view.** Those in a ScrollView are in the view that it scrolls (below). The backend adds up the places, and gives each control whether it is visible and enabled.

- **Clicks:** AppKit looks for what is under the mouse only within the bounds of a view. With a view for each container, a button that sticks out of its Row would be shown, as `overflow: visible` of section 5 wants it, and could not be clicked.
- **Moving a node** within its window changes the order of the views in one call (`setSubviews`), which leaves alone what stays, so the control keeps the focus. Taken out of one view and put into another, as with a ScrollView, it loses it, and the backend gives it back.
- **Disabling:** AppKit hides a view with the one around it, but knows no disabled views, only disabled controls. So the backend has to compute that in any case.
- **The order of the tree** is that of the views, in which they are drawn and VoiceOver finds them, and of the key view loop, which the backend links itself. AppKit would compute one from the places on the screen.
- **A TextInput** is a view like the others. The field editor, which has the focus in its place and is shared by all of a window, is a view inside of it while it is edited, so the backend looks for the focus from the inside out.
- **A NativeHost** is a view of its own among these, and holds the `NSView` of the application.
- **A Column or Row with an `accessible_label`** has no view that could carry it. The content view tells VoiceOver of an element without a view (`NSAccessibilityElement`), a group with the frame and the children of the node, and the controls in it say that they are in that. In a window without such a name everything is left to AppKit.

**A control or window that is gone lives a little longer.** Turns run while AppKit follows the mouse on a button, and the turn may destroy that button, in the middle of one of its methods. So the backend takes it off the screen at once and releases it when the loop is back in its usual mode.

## The controls

**The frame of a node is the alignment rectangle of its control:** what one sees of it, without the shadow. Up to macOS 15 the view of a button is 14 points wider and 12 higher than that, in macOS 26 it is the same. So gaps are what the application asked for, neighbours without a gap touch, and `issues` compares with what is seen. A Label has 2 points beside its text, which are not in the frame either, so a text begins exactly where a button above it does.

**A Button** is the usual one of macOS (`NSBezelStylePush`), which has one line and one height. In a higher frame it stays as it is, in the middle, and one would see less than the node has. So a Button that is higher than its natural size, or whose text has line breaks, gets the look for that (`NSBezelStyleFlexiblePush`). The size is measured with a button that nobody sees, because the control answers for the look that it has, and the layout must not depend on what was shown before.

**A Label** is an `NSTextField`, and its cell measures (`cellSizeForBounds`), so a text is measured as it is drawn; a test compares the pixels. Two things differ from section 5 by themselves:

- AppKit breaks a word that is too long for the line anywhere. So the view of a Label is at least as wide as its longest word, and shows that beyond the frame of its node. Where the lines may end, for the longest word, Core Foundation tells by the rules of Unicode (`CFStringTokenizer`).
- A disabled one looks like any other. The backend gives it the colour for that.

**Names for VoiceOver** go to the cell of a control, as that is what AppKit shows it, and not the control.

**Return** presses the Button with the focus, and else the primary one, as on all platforms. In macOS it belongs to the default button, whatever has the focus. So the window looks at the key in `sendEvent:`, before any view, and leaves it to a text field and to the content of a NativeHost. The colour of a default button comes only with the key equivalent Return. A primary Button has that, and its `performKeyEquivalent:` answers to nothing. When a button comes into a window, or the window is shown, AppKit leaves the key to one of several, so the backend sets it once more then. AppKit shows the colour only in the window that has the keyboard, so in one that is behind no Button has it.

**A Dialog** is a sheet ([ADR 0024](0024-windows-with-an-owner.md)). What that brings with it:

- **One at a time.** AppKit has a second sheet of a window wait until the first one is gone. So the second Dialog is a sheet of the first, whatever its owner is. When the first one goes, the second is taken down and put up again on the window.
- **A sheet blocks while it slides**, about 0.27 s each way on macOS 27.3 (measured with the screen locked): `beginSheet` and `endSheet` do not return before that, and turns and posted work wait. No documented way to go without it was found. `animationBehavior`, `animationResizeTime:`, an `NSAnimationContext` with no duration, a critical sheet and another style change nothing. So there are as few steps as can be. A window that is ordered out keeps its sheets, which come and go with it at once, and of several that go the lowest goes first, as those over it are off the screen then and go in a few milliseconds. To put a sheet up again blocks all the same: to hide the first of three takes three steps with a slide, to show it again four.
- **The loop** runs while a sheet slides, in the middle of a turn, and may find true there what is not after it. A loop that has ended itself so goes on; it does not take that for somebody else stopping it, which ends the application.
- **No title bar.** The `title` is a line in bold above the content, and the title of the window, which VoiceOver reads. The size of the Dialog, its `window_frame` and its picture are those of the content without that line, as a title bar is no part of a Window either. A long title is cut off.
- **Escape** is taken in `sendEvent:`, too. A text field turns it into the command `cancelOperation:`, once an input method has no use for it, and what a view of the application does not take comes to the window at last.
- **The focus** goes to what Tab reaches first. Without the setting "Keyboard navigation" that is no Button, so in a Dialog with nothing but Buttons nothing has the focus, and Return presses the primary one.
- **A window that is minimized** comes back from the Dock for a sheet. AppKit shows none without its window.
- **`NATIVANE_BACKGROUND=1`:** `beginSheet` brings the window in front of those of other applications. So a window with a sheet is one level below them.

**A Message** is a sheet of our own on the code of the Dialog, built like an alert: the icon of the application, the question in bold, the text and the buttons. Two short buttons are side by side, the one that confirms at the right, others below each other. VoiceOver gets the question as the name of the window and the text as its help.

**The icon of a Message is asked for on a thread of its own** (`sys/app_icon.rs`). macOS has every icon from the service of IconServices, and on the virtual Macs of GitHub with an Intel processor and macOS 26 that service does not answer: `+[NSImage imageNamed:]` for the application, `-[NSWorkspace iconForFile:]` and `iconForContentType:`, and `+[NSAlert new]`, which takes the icon itself, wait in a synchronous XPC call inside a `dispatch_once`, so every later call on any thread waits with them. The main thread therefore never asks. It waits 100 ms for the thread, so the icon is there with the Message where the service answers, and otherwise the Message comes up without it and gets it through the loop of the main thread, or never. The view shows the pixels, 128 by 128, not the `NSImage` of the service, which would ask it again when drawn. Nothing else in the backend asks for an icon: the sort indicators of a Table and symbols come with the system and answered there.

`NSAlert` was tried first, on macOS 27.3. Much of it would have fitted: its window works as a sheet in our order, `layout` follows a change of the texts while it is open, a button without a title goes and comes back, and buttons with an action of ours do not end it. What does not fit is that the window is not ours:

- **Its keys do not pass the backend.** The rules for Return, Space and Escape are kept in `sendEvent:` of our windows. `NSAlert` answers by the key equivalents of its buttons, and presses the one called "Cancel" on Escape, whatever the core would say. A monitor for the events of the whole application (`addLocalMonitorForEventsMatchingMask`) could catch them before, but only those that come through `NSApplication`.
- **Neither do its clicks,** so the second click of a double click would press its button.
- **Its content cannot be taken into a window of ours:** the next `layout` throws an exception.

With our own window all rules of the Dialog hold as they are. What it costs is the layout of a few views, and that a new look of alerts would not reach it. The lengths are those of macOS 27; macOS 15 has the icon and the texts of an alert in the middle, and ours has them at the left there too.

- **Its size** follows from what is in it, and the user cannot change it. Texts break at 220 points, at 380 if they would be higher than that is wide, and at 760 if they would be higher than the screen. A text that has no room then is in an `NSTextView` that only scrolls, which Tab reaches.
- **Low on the screen:** a sheet hangs below the title of its window, so its buttons could be out of reach. The backend tells AppKit to have it begin higher (`window:willPositionSheet:usingRect:`), and AppKit moves the window up for it as well. One that is up grows from its middle, and AppKit ignores another place for it. If it would leave the screen, the backend moves the window up.
- **A button that goes while it has the focus** gives it to nobody: the user may be about to press Space.

**The second click of a double click** presses no Button in another window than the first (`clickCount`). The count goes by the time and the place, whatever window is there by then. The window notes in `sendEvent:` where a row of clicks begins, and the button looks in `mouseDown:`.

**A click by the inspection** has the control send its action, as it does after a click. `performClick` draws the button pressed as well, and takes 0.1 s for that in macOS 26. `close` goes through the button of the title bar (`performClose`).

**Dark mode**, the accent colour and more contrast need nothing: the controls and the window follow by themselves, and no size depends on them. Nor does macOS have a setting for the font of controls. The texts are measured anew if the installed fonts change or if a window comes to a screen with another scale.

**The keyboard:** Tab reaches a Button only with the setting "Keyboard navigation" of macOS, which is off by default, and then in the order of the tree. The setting is about Tab alone: a Button takes the focus from `focus` in any case, and then Space presses it. So `focus` works on every Mac, and the conformance suite passes with and without the setting. When a window opens, AppKit gives the focus to the first control that Tab reaches, so with the setting to a Button and without it to none, as in any application of the user. Afterwards nobody inherits it: the backend takes the focus from a control before that goes, as AppKit would give it to the next one.

## Text fields

**A TextInput is an `NSTextField` in one line,** as high as a Button. While it has the focus, its text, caret and selection are those of the field editor (`NSTextView`), so the backend reads and writes there. `setStringValue` would keep the selection as it is, which is not what rule 5 says.

- **What is composed is marked in the text of the editor,** and is no part of the `value` until the input method gives it, as with GTK. The backend takes it out of what it reads. AppKit says nothing when the first key of a composition replaces what was selected, so the backend also looks whenever the selection changes while something is marked.
- **When the application writes another text meanwhile,** the composition ends, and what was composed is gone. It cannot go on: any change of the text takes the marks away and has the input method begin anew, also a change around the marked part in the storage of the editor, and also if the marks are put back (tried with the one for Chinese). A text that the control has already does not touch it.
- **The one for Korean marks nothing.** It writes each key into the text and replaces the character before the caret with the next, so each is a `change`. It goes on if the application writes a text with the same character there. With another one, the backend has it begin anew (`discardMarkedText`), as it would replace a character that is not its own.
- **A click on a control ends the composition:** what was composed is accepted, and its `change` comes before the click. A click takes the focus from a text field on other platforms and not in macOS, so the application would get a text without the word that the user sees in it. The same holds for every other event of the user in the window.
- **The caret:** AppKit does not say at which end of a selection it is. The backend finds out from how the selection changes.
- **Undo:** each field has its own `NSUndoManager`, as the one of the window also has what a view of the application can undo. It is emptied when the application writes a text: the user takes back only what they have done. A text that an agent or assistive software writes into a field without the focus has no editor that would note it, so the backend does, as one step with the whole text before it. The field does not always tell that something was taken back, so the backend listens to the undo manager as well.
- **Return** is taken in `control:textView:doCommandBySelector:`. AppKit would end the edit and select the whole text. While something is composed, the input method gets the key. The action `submit` has the field send its action, as it does on Return, and is refused during a composition.
- **Tab and a click into the field** do what AppKit does, so Tab selects the text, and `focus` too.
- **What macOS changes in a text** is left as `NSTextField` has it: text replacements, spelling corrections and completions if the user has them switched on in the settings, and neither quotes nor dashes. Pasted line breaks become spaces.
- **An action without the focus:** the field has no editor then, and does not tell of a text that it is given. The backend writes it and calls `textDidChange:`, which is what the editor calls after a key.
- **A text from assistive software,** as with dictation, goes the same way. AppKit alone writes it into the control and tells nobody if the field has no focus. The cell of the field is a class of the backend for that.

**A TextInput is the first control that a new window gives the focus to,** by itself, as in every application of macOS.

**The menu "Edit"** has the usual items. Without them, Command with X, C, V, A or Z does nothing, also in a view of the application.

## Check boxes

**A Checkbox is an `NSButton`** (`checkboxWithTitle`). It changes its mark itself, and the core undoes that if the application does not take it over. Its text breaks only at a line break. A narrower one ends with "…" in macOS 26 and is cut off in macOS 15; the inspection says `text_clipped` in both. A third state is switched off.

## ScrollView

**An `NSScrollView`,** with a view of the backend for what it scrolls, which counts from the top. That has the controls side by side, like the content view, and is as long as the content. It draws nothing, so its length costs nothing: a button below 16,000,000 points is drawn and can be clicked.

- **The bars** lie over the content or take room, as the user has set it. That can change while the application runs, as when a mouse is connected (`NSPreferredScrollerStyleDidChangeNotification`): then the backend asks for the layout anew. A test has the process see the other setting.
- **Springing back:** the user can pull the content beyond its ends for a moment. For the inspection, and for what scrolls to a node, the view is at that end already.
- **The wheel:** `NSScrollView` keeps every event, so a horizontal view in a vertical one would stop it. The backend gives on what goes along the other axis, and what goes further than the end if there is a ScrollView around. A movement of the fingers stays with the view that its first step is for. A view that overrides `scrollWheel:` has to say that it can scroll beside the main thread's work (`isCompatibleWithResponsiveScrolling`).
- **Keys** are carried out by the backend, at once and by the same rules as on Windows. `NSScrollView` did nothing with Page Down from a button while the screen was locked. Page Up and Down, Home and End scroll the vertical ScrollView around a control that has no use for them; a TextInput gives on `scrollPageDown:` and `scrollPageUp:`. The arrows scroll from a button, a check box and a switch too, as nothing else in macOS uses them there. A view that has no further to go leaves the key to the one around it.
- **A view in which nothing takes the focus** takes it itself with Tab, with the setting "Keyboard navigation", also while it is disabled.
- **Tab** goes from control to control. The links of `NSScrollView` into itself are not used. After Tab the backend scrolls to what has the focus.
- **Another parent:** AppKit takes the focus from a control that leaves its view, and ends the edit of a text field. The backend accepts what an input method composes, as a click does, notes the selection, gives the focus back once the control is in its new view, and undoes the scrolling to the caret that AppKit does then. Undo belongs to the field and stays. A Slider hears no more of a drag that has begun before.
- **A ring of the focus** at the edge of a view is cut off there, as in a browser.
- **Groups:** a Column with a name in a ScrollView is in that for VoiceOver, and what is in the ScrollView in no group outside of it.

## List

**The same view that scrolls, and in it a view around each row that there is.** That one cuts the row off (`clipsToBounds`) and tells screen readers its place. What scrolls is as high as all rows, and each row is at its place in it, so a step of the wheel moves nothing, and AppKit scrolls as it does everywhere. The other platforms place the rows relative to the view, as they count in 32 bits. AppKit and Core Animation count in `f64`: a tree of layers like that of a List, drawn by Core Animation without a screen (`CARenderer`), had its rows at the exact pixel with 33,554,032.5 points above them, and also with 2,400,000,001.

- **The rows around the view are shown too,** so they are drawn before they are scrolled to. Tab and VoiceOver pass over them, as the backend gives both only the rows in view and the one with the focus.
- **The order of Tab** is made when Tab goes down, not only when AppKit asks for the next view: a text field without one behind it keeps the key, and that is so for one that has come into view by scrolling. What AppKit has in a text field while the user edits it is left out of the order; before, a view of the application lost its order when the window changed meanwhile.
- **The List itself takes the focus also without the setting "Keyboard navigation",** as every list of macOS does. `NSScrollView` would have Tab go on from itself and so back to the List, so the backend takes that key first. The ring of the focus follows what is in view.
- **AppKit scrolls to the caret** of a field that gets the focus, also to what its row cuts off. After Tab the List goes back to where it was, and then as far as the row needs.
- **A row that leaves the List** is hidden with all that is in it, and taken out of the window when the core destroys it: that costs as much as to make it. One with a NativeHost is taken out at once.
- **For VoiceOver** it is a table (`AXTable`) that calls itself a list, with the number of all rows, and each row an `AXRow` with its place: a list of macOS (`AXList`) has neither. SwiftUI and `NSTableView` do the same.
- **A Button or Checkbox gets a copy of the cell of another one.** `buttonWithTitle` and `checkboxWithTitle` measure the control that they make, the second one twice, so they take 0.3 and 0.6 ms in macOS 27. With the copy it is 0.1 ms, and the archives of both are the same. The backend also remembers the sizes of a thousand texts.

## Table

**A Table is an `NSTableView` with views for its cells,** in an `NSScrollView`. AppKit is only told the number of the rows. It makes views for those in view and a few beside them, about 30 in a window of 600 points, and uses them again. The older way, with one `NSCell` that draws all cells, needs no views, but is deprecated, puts the text at the top of the row, and VoiceOver finds less there. With views a step of the wheel takes far less than a picture has, also with 100,000 records.

- **AppKit gets the texts from what the core has sent last.** When others come, the backend writes them into the views that there are, only for the rows that have changed, and does not have AppKit load anything again. So the selection, the focus and the position stay, and nothing flickers.
- **The style is the plain one.** The usual one since macOS 11 has space beside the first and the last column, so that columns that share the width would not fill it. The space between two columns of 8 points belongs to their width here, and AppKit has it beside the width.
- **The headers lie over the rows,** and so does a bar that takes room in some cases. The backend asks the clip view for its `contentInsets` to know what is in view. On the screen macOS blurs what is behind the headers; a picture that the views draw does not have that, so there the header fills its ground first.
- **The backend follows the mouse on the headers itself.** AppKit does that in a loop of its own that remembers the place of a column, and a turn may take a column away meanwhile. So a drag of a width ends when columns come, go or change places, and a header that nobody listens to does not look pressed. `sort` is only an image in the header: AppKit gets no sort descriptors and sorts nothing.
- **A drag over the rows is that of AppKit,** which goes on whatever happens to the table. When it is disabled, hidden or gone, the backend answers the question which rows may be selected with those that are (`selectionIndexesForProposedSelection`).
- **A click in a window that is not in front** only brings it there, as macOS has it for every table.
- **VoiceOver** finds the table with its name, the headers with theirs and the direction of `sort`, and the texts of the cells, and can press a header. AppKit does not pass on the `accessible_description` of a header.

## Tabs

**Tabs are an `NSSegmentedControl` over the edge of the box of an `NSTabView`, and a view for each page beside them.** On the screen an `NSTabView` is the same, but it keeps its row of tabs to itself: no tab can be disabled, neither can the whole, and it takes the views of the pages that it does not show out of the window. This was tried on macOS 27.3 alone.

- **The box** is an `NSTabView` without tabs, so it looks as macOS has it, and says where a page is in it (`contentRect`). The segments let through what is behind them, and the line of the box would go through the texts. `NSTabView` leaves its box open there, so the backend shows it in three parts, to the left, to the right and below the row.
- **A page** is a view that cuts off what sticks out, and is a group with the name of the page for VoiceOver. One that is not shown is hidden and stays in the window with all that is on it, so a view of the application keeps its window and a ScrollView its place.
- **More tabs than fit:** on macOS 27, `NSSegmentedControl` takes the same from each tab, shortens the texts, and makes no tab narrower than 24 points. macOS 15 takes all of it from the first tabs until nothing is left of them, and on macOS 26 the narrowest ones lie over each other. So the backend sets the width of each tab, as macOS 27 does it; what AppKit adds to that differs by version, and is measured. Where the row would have to be narrower than all of them at that width, it keeps it, sticks out of the Tabs, which cut it off, and is shifted so that the chosen tab is in view. A click gives a tab no focus, so the wheel and a swipe shift it too, as in a browser; at its ends they go to what is around the Tabs.
- **Keys:** the backend takes the arrows, Home, End and Space in `sendEvent:`, as for a RadioGroup. `NSSegmentedControl` itself chose no other segment with an arrow.
- **From inside a page** no key leads to another one. An `NSTabView` did nothing with Ctrl and Tab either, which leave a text field, as everywhere on macOS.
- **The focus** goes to the row before the page is hidden. AppKit would give it to the next view that takes it. The same holds for a focus that the batch moves off the page: its view is moved later, so it is noted first and given back then.
- **VoiceOver** finds a group of tabs (`AXTabGroup`) with a button for each (`AXTabButton`), as in an `NSTabView`. The segments call themselves radio buttons, so the backend gives them the other role, the name and the description, anew after each change of the tabs.

We decided against setting the tabs of an `NSTabView` disabled in the segments that it has inside. They can be found among its views, but nothing says that they stay there.

## Views of the application

**The application gives an `NSView`,** which everything in AppKit is. The contract is in section 6 of the architecture document.

- **The view of the backend around it** is what is moved, hidden and disabled. It stays the same when the node moves, so the content does not leave it.
- **It cuts nothing off.** macOS draws the ring of the focus and the shadow of a button beyond the frame of a view, and since macOS 14 AppKit does not clip by default for this reason. The view itself gets exactly the frame. One that draws too much has `clipsToBounds` for that.
- **Disabled:** AppKit knows only disabled controls. The view of the backend lets no click (`hitTest`) and no key with Command (`performKeyEquivalent`) through, and Tab passes it over.
- **Its size:** `fittingSize`, which counts the constraints and `intrinsicContentSize`, and the size that it came with where neither says anything, as for a view that only draws. A view that asks for another size (`invalidateIntrinsicContentSize`, or a longer text somewhere inside) tells nobody who does not lay out with constraints. So the backend asks each content for its size whenever the loop is about to sleep. That takes about 20 microseconds for each.
- **A view that is laid out with constraints itself** (`translatesAutoresizingMaskIntoConstraints` is false) gets constraints to the edges of the host, as AppKit would not leave it the frame.
- **The order of Tab** inside is made when the user presses Tab, because the view may have got others in it meanwhile. An order that the application has made with `nextKeyView` holds, also one that it makes while the view is shown; so do those of AppKit, as of a view that scrolls. What is linked stays together, and the rest comes in the order of the views. The links of an `NSScrollView` into itself stay: given another one, its views make a ring that Shift and Tab do not leave. The backend links to the scroll view and from what is in it, as AppKit does. The backend links the first and the last with the controls around the host, and puts back what was there when the view goes, or before it links anew, where a link is still the one that it has made.
- **Let go in its own click:** the view leaves the host at once, and the backend drops its reference when the loop is back in its usual mode, like a control's.

## The loop

**`NSApplication` runs it**, so everything works that AppKit does there. A turn is not an event but an observer of the run loop, for the moment before it falls asleep, and the last in the order of those: after the timers, after the events, and after Core Animation has brought to the screen what was drawn. A request sets a variable and wakes the loop, from any thread. It cannot get lost, as the loop never sleeps without having asked.

- **A loop of the program itself** may poll: handle what waits and go on at once, as a game does. Core Foundation does not tell its observers then that it falls asleep, because it does not, and no turn ran (tried with `CFRunLoopRunInMode` and with `nextEventMatchingMask`, both without a time to wait). So outside `run` a turn also runs when a run of the loop ends. There it may come before the event that has ended the run is handled, which is why `run` does not do the same.
- **Work without an end** therefore holds up neither input nor drawing: there is always one round of the loop between two turns. A block for `dispatch_get_main_queue`, or a source of the run loop, would come before the drawing.
- **While AppKit follows the mouse**, as when the user resizes a window, holds a button or has a menu open, it runs the same loop in another mode. The observer belongs to all the common modes, so turns run there like anywhere, at full speed.
- **The end:** `stop` and an event for `NSApplication` to notice it, not `terminate`, which ends the process. `run` can be called again, for the next application of the process. Before it returns, the loop goes round once more without waiting: macOS 26 takes the window that was closed last off the screen only then, and it would stay there while the program goes on without a loop.
- **A menu that is open at the end** is closed (`cancelTracking`), as its loop goes on until the user closes it, and `run` with it. AppKit tells which menu that is in a notification, also for one of the application. Only then the outer loop is stopped, as the menu would take the event for that. The same at the end after a panic. A menu that was open already when `run` was called, from a timer or a dispatch block, has its loop below that of `run`: it cannot close before `run` returns, so `run` does not wait for it and leaves it open.
- **A panic** is caught where AppKit calls the backend, stops the loop, and goes on behind `run`. If the user is dragging something, that is when they let go. In the loop of a program that runs `NSApplication` itself there is nobody to hand it to; there it is only printed.

**"Quit"** (Command and Q, the Dock, the end of the session) asks each Window to close, as if the user had clicked its button, in the order of their creation, and no Dialog: one that is not shown is not what the user means. So `close_requested` runs, a window may stay, and the application goes on with it. If all windows close, the application ends by itself a moment later. Without a window there is nobody to ask, so the application that `run` runs ends as by `quit`: it may be one that opens its first window later. The answer to macOS is "not now" in all these cases, because "yes" would end the process, and `run` would never return. Only a process in which there is no window and no `run`, one that runs `NSApplication` itself and has got its delegate from an earlier `run`, is let go. While a sheet is open, AppKit refuses Quit itself and asks nobody (`preventsApplicationTerminationWhenModal`), so nothing happens: the user has to answer the sheet first. **What it costs:** macOS takes this for a refusal, so logging out or shutting down stops there, and the user has to ask for it again.

## The windows

**The minimum size:** AppKit knows one height for all widths, as Windows does, so it gets the width alone. The backend limits the size that the user asks for (`windowWillResize`), and has a window grow that somebody else has made too small.

**A window that fills the screen** keeps its size like a maximized one elsewhere, and gets the one asked for meanwhile when it leaves that. One that was only zoomed still has borders, so it can be resized.

**In front or behind:** a program without a bundle, started from a terminal, is nothing for the user in macOS, so `run` gives it a place in the Dock and a menu bar, and its first window brings it to the front. For that the backend calls `activateIgnoringOtherApps`, which is deprecated: `activate`, which replaces it, asks the application in front to give way, and a terminal does not. With `NATIVANE_BACKGROUND=1` it is an accessory without a place in the Dock, whose windows open behind all others.

**The menu** has what every application has, for itself and for its windows, in English. Command and W closes a window. A program that has a menu, a delegate or a bundle keeps its own.

## Menus

What holds is in [Menus](../architecture.md#menus) and [ADR 0026](0026-menus-belong-to-a-window.md). Here is how the one bar of macOS keeps it.

**Each node in a Menu is an `NSMenuItem`,** which stays the same one while the tree changes. AppKit puts entries of its own into some menus ("Close All" into "Window", those for the full screen into "View"), so the backend finds its entries by themselves and never by their place.

**The Window in front** is the one that AppKit tells of last (`NSWindowDidBecomeMainNotification`), and the owner while a sheet is over it. If it is hidden, minimized or gone, the one before it counts. For a window that is not of a backend the bar has no Menus. A program that has made a bar itself gets it back whenever no Window with Menus is in front. "Edit" of macOS is behind the first Menu, which is "File" as a rule.

**Keys.** AppKit asks the window in front (`performKeyEquivalent:`), then the bar, and then sends the key to what has the focus; keys that type something, such as Delete, come there at once. So the window of the backend looks for a shortcut in both ways, before the bar does, and gives the key to the control if that keeps it or an input method composes. The key equivalents in the bar are for the eye, and for what the backend does not find, such as a digit without Shift on a French keyboard, which AppKit chooses itself. That goes through the same rules. A key that has chosen an item is remembered by its number until another one goes down, as AppKit does not tell when one is let go that was held with Command.

- **A view of the application** gets a key with Command by its own `performKeyEquivalent:`, as it does everywhere, and each other key by `keyDown:`. What it gives on chooses an item. An `NSTextView` gives on what is no command for it.
- **AppKit goes no further than to the first entry with a key,** also if that is disabled. And of several entries with a key that call different methods, it leaves the key to one, for as long as they are in the bar. So "Close" of macOS has no key while an item of the application has Command and W.
- **The editing keys:** where a Menu is in the place of "Edit", a hidden one with these six comes before all others. AppKit does what is in it all the same. So they work in every text, also in a Dialog or in a panel of macOS, whatever the application says of its items.

**The editing roles** call the method of AppKit (`copy:` and so on) in what has the focus or is around it, and ask it whether it can (`validateMenuItem:`, `validateUserInterfaceItem:`), with an entry that nobody sees: for Undo, `NSWindow` would write "Undo Typing" over the text of the application. They are asked when a menu opens, as nothing tells of a change. The automatic enabling of AppKit is off, but for the menu of the application, whose other entries are those of macOS.

## Pictures

The views draw themselves into the picture (`cacheDisplayInRect`), so nobody has to be asked for the permission to record the screen, and it does not matter whether the window is covered, minimized or behind others. The background belongs to the view around the content view, so that one is asked for its part, and the round corners are filled. As with Win32, a window is therefore never outdated: a control is where it was put when the call returns. Its text is heavier in the picture than on the screen.

**What the views leave out** is taken from what the window server has composed of the window (`CGWindowListCreateImage`): what Metal or OpenGL draws, videos, in macOS 15 a `WKWebView`, the moving bar of a ProgressBar without an end, and in macOS 26 the rows of a Table. With a Table the whole picture comes from there, as the views then also leave out the background and other controls. macOS gives a process its own windows without the permission to record the screen; that was tried in an application that did not have it, and the permission is never asked for. It works for a window that is covered, but not for one that is minimized or hidden or with a locked screen, where this part stays as the views drew it. The server composes on its own, so such a part may be one picture behind. Which views of an application are drawn elsewhere, the backend knows by the names of the classes of their layers.

A whole picture from the server would show text as the screen does, but is not taken for every window: it can be behind, it differs from what a minimized window gives, and with it pictures taken right after a change failed tests on macOS 15.

The function is deprecated since macOS 14. What replaces it, ScreenCaptureKit, needs the permission also for the windows of the process itself. So the backend looks for the function when it needs it, and does without if a later macOS lacks it.

## macOS 27

The tests of the crate, the conformance suite and the examples were also run on a Mac with macOS 27, whose screen was locked and switched off. What holds for macOS 15 and 26 holds there too, as far as that can tell: a window cannot have the keyboard then, animations stand still, and the window server composes nothing. So the space bar on a control, dragging a border, a closed window that leaves the screen, and pictures of what the graphics card draws were not seen there.

## What was not tried

- VoiceOver itself: only what the controls, the groups and the entries of the menus tell of themselves.
- The bar with the mouse, and before macOS 27. The tests of the crate open a Menu over a window, and ask window and bar for the keys in the order of AppKit, as an application behind others gets none. A test that comes to the front, and one with an input method, run where `CI` is set.
- A shortcut with a digit on a French keyboard, which is left to AppKit without Shift.
- A Message before macOS 27, and a double click of a real mouse whose first click opens a Dialog or a Message: the tests send the events with their count.
- Page Up and Down, Home and End in a Table: AppKit scrolls with an animation, which stands still while the screen is locked. Nor a click on a header in a window that is in front, which the tests hand to the header itself.
- Scrolling with the wheel or the fingers on a real screen: an `NSScrollView` does not scroll while the screen is locked. The tests look at which view gets the events.
- Input methods other than Pinyin, the Japanese one with Latin letters and the Korean one with two sets, and where the window with the words to choose from opens. `tests/composition` types with these three on the runner.
- A view of SwiftUI (`NSHostingView`) in a NativeHost.
- A real screen with two pixels for each point. A test adds a virtual one on macOS 15, moves a window there and back and looks at frames and pictures, with `CGVirtualDisplay`, which is private. On the runner with macOS 26 that screen gets no modes and does not come, so two pixels were not tried there.
- A window that fills the screen, and logging out.
- A program with a bundle, other than the `Python.app` of Homebrew.
- C++, Python and Go before macOS 27. Their tests have run there, with the screen locked.
- Intel processors, and macOS before 15. The calls that the backend makes exist since macOS 11.
