# An extension is a library that only makes a widget, and is described as data

The contract is section 11 of the architecture document; what a NativeHost has for it is in sections 6 and 7. The owner has decided on [the proposal](../proposals/m5-extensions.md), section 1: a library of its own, bindings generated from a description, which others can use too. This says how, and why it bears the browser view and the canvas.

## Decisions

**The library knows nothing of Nativane.** C++, Python and Go have the core in one shared library, and Rust has it in the program, so a library that called the core would find a second one, or none. The binding puts the widget into a NativeHost, with functions that every application has. So a library can be tested, and used in C, without Nativane.

**An instance is a handle of its own, not the widget.** The trial used the address of the widget for both. But a widget of GTK has references, a window of Win32 has none, and an engine may come later than the window that it is shown in, or never. With `new`, `widget` and `free` the end is the same everywhere: the binding calls `free` when the node is gone.

**The binding learns the end of the node from a callback that belongs to it.** Every callback has a release function, which runs once when its node ends (ADR 0011). So `free` needs no new function in the C ABI, and it also comes if the application ends.

**The library may not be called while it calls.** An event only hands a value over; the binding posts the handler, which then runs in a turn like every other. So nobody who writes a library has to think of a handler that destroys the widget in the middle of its click, which is where most libraries of widgets have their worst bugs. The price is one turn between the click and the handler, as with every control of ours.

**An internal event is a question, so it is answered at once.** At first `frame` of the canvas was posted as every event. Then the first picture was empty, a Dialog gave its first focus to the control after the canvas, as there were no parts yet, and a window that got wider showed the old drawing for a picture or more. The pen only computes, as the functions that give a Table its texts, and those run within the call of the platform too. So does the pen now: at the end of a layout, or when somebody wants to give the focus. It may call the library in it, which holds nothing while it asks. What a pen may not do is what `map` may not: change a state.

**An event names its property, so that an old value never replaces a new one.** Handlers are posted, and signals settle after each. If the widget tells of `b` and then of `c` before the turn, the state is `b` for a moment, and a property that simply followed it would take a browser back to `b`. The core holds such a value back for its own controls; here the binding does it, as only it knows both the events and the signal. For that it gives the library its function for such an event at once, also if the application has no handler.

**Callbacks have no release function here.** The binding gives one function for each event, once, and keeps what it points to until `free` has returned. A release function would be one more thing to do right in every library, and only the binding calls it.

**A status and a text for each error,** with the numbers of Nativane, so that the bindings report an error of an extension like their own: with the type, the method and the line of the application.

**A trait for a library in Rust, functions for one in C.** From the description comes a trait. Who writes in Rust implements it for each platform, and the exported functions are generated from it, with what they need against a panic and a wrong pointer. The Rust binding uses the trait directly, so it needs no C, which matters in a browser, where a widget is an object of JavaScript and no address. For a library in C the implementation of the trait is generated too, and calls it.

**The shared properties come from the binding of Nativane, not from the generator.** `width`, `grow`, `enabled` and the others are in each binding once more, as something that a kind of an extension takes over: a base class in Python, a template in C++, a type parameter in Go, a macro in Rust. If the generator wrote them, an extension would have those of the Nativane that its author had, and every extension would have to be made anew for a new one. So the generator needs nothing of the API spec but the names that are taken.

**The value of a host is a property, its parts are a function.** The value follows a signal like every property, and the tree shows it without anybody being asked. Parts have frames, which change with the size, and a chart that moves may have thousands in each picture. Nobody needs them but the inspection, so it asks, and without it they cost nothing. The texts of a Table are asked for in the same way.

**What an agent does to a host are events of their own,** `set_value` and `click_part`, and not `change` and `click`. `on_click` of a NativeHost would look as if it told of the clicks of the user, which go to the widget. The core does not store a value that was set: whether it is taken is up to the application, which says so by its own value. If that has neither changed nor is what was asked for, the answer tells which one it still is, which is no error: the application may take the value later, as a browser view does whose address changes when its engine reports it, or not at all. So a refusal needs no way back of its own.

**Room for keys and the pointer.** `click` on a host names a part. A click, a drag or a key at a place, sent as the platform sends them, will be actions with names of their own, as they go to the widget and not to a function of the application. A host with parts but without `on_click_part` is `unsupported` until then, and may get a real click in the middle of the part later.

**One name for everything.** The name of the package, such as `nativane-sample` or `acme-gauge`, is unique where it is published, so it is also the prefix of the C functions and the name of the library. Names that begin with `nativane` are ours.

**What is generated for a kind is a few lines, and the rest is in the binding.** `nativane::extension` in Rust, `<nativane/extension.hpp>` in C++ and what Python and Go have for it keep the instance, the signals that its properties follow, its events and what an agent does. The generated code names functions of the library and their types, and nothing more. In Rust handles are `Copy`, so the application knows its instances by their nodes; in the other languages a handle refers to its instance.

## The browser view fits

| It needs | It has |
|---|---|
| `address`, `html`; `on_title`, `on_address`, `on_error`, `on_new_window`, `on_message`; `back`, `forward`, `reload`, `send` | properties, events with a text, calls with and without a parameter. All of it is generated, nothing by hand |
| an address that the user changes by a link | `{ name = "address", property = "address" }`, as with an edit. It is also the `value`, so an agent reads it and sets another |
| a widget that lives long | the instance ends with the node only, not when that is hidden, moved or in a hidden page |
| an engine that comes later (WebView2), or is missing | `new` gives a window at once, and the library keeps what is set until the engine is there; a missing one is the event `error`. If the library itself cannot be loaded, making the node is an error that says why |
| functions that an `<iframe>` lacks | the status `unsupported`, which is an error with the line of the application |

## The canvas fits

| It needs | It has |
|---|---|
| a drawing in one call | **shapes.** The description names each with its fields and a number. A kind with shapes has one function, `draw`, which takes a list of numbers and one text. The generated writer has a method for each shape |
| `polyline`, `text`, `part` | fields of the types `points`, which has its length first, and `string`, which has its length in bytes among the numbers and its bytes in the text |
| colours that follow light and dark | a field of the type `color`: two numbers, for light and dark, each `0xRRGGBBAA`, or the negative code of a role. The library looks them up when it paints, so nothing is drawn anew |
| a call for each picture: size and time | an internal event without a value, told right before the picture, and a call that `returns` width, height and time |
| `measure` | a call that `returns` two numbers |
| parts for each picture | they are in the drawing, so the library has those of the last one, and tells them when the inspection asks |
| `glide` | the time of `view` and whether anybody sees it; the way itself the pen in each language computes |
| whether a part is chosen | a call `is_chosen`. The library knows it from the click on, before the application has heard of it, so the next drawing shows it, as with every control. At first the pen was to compute this from the value of the application |

The pen, and the function `canvas(ui, months, draw)`, are written by hand in each language, about as much as in the trial. They are in the same package, next to what is generated. The calls and the event that only they need are listed as `internal`, so that an application sees neither them nor a function `canvas(ui)` that draws nothing.

**On Windows the canvas is one window, drawn in the memory.** Direct2D draws into a bitmap without the graphics card, and GDI copies it. So `PrintWindow` and `WM_PRINT`, with which the inspection takes its pictures (ADR 0017), get the same as the screen, there is no picture to bring back from the card, and nothing flickers. A window for each part would have given the keys and the screen reader for nothing, but not two parts that overlap or lie between pixels, nor a thousand of them.

**What a screen reader gets there is written by hand,** about 500 lines with UI Automation, and not with AccessKit (`accesskit_windows` 0.35, MIT or Apache-2.0). It would hang its tree below the window of the canvas as well, whose parent has one of its own. But it needs `windows` 0.62 next to our 0.101, `accesskit`, `accesskit_consumer` and `parking_lot`, all of them in each shared library, and a tree of its own to be kept in step with the parts. What we need is one level of radio buttons, and `nativane-win32` has the same kind of code already, so nobody has to learn anything new for it.

**On macOS the canvas is one view,** which draws with the paths and the texts of AppKit. Those are Core Graphics and Core Text below, and what a Label has comes for nothing: its font, its lines and its widths. Core Text itself would have been one more package. For a screen reader each part is an `NSAccessibilityElement`, which has a name and asks the view for the rest, so nothing has to be kept in step.

**A disabled NativeHost says so with `isEnabled`.** AppKit has no disabled views, so a view in it could neither fade nor tell a screen reader. The view of the host now answers the method that every `NSControl` has, and has what is in it drawn anew. A library needs no function of Nativane for it, and one that nobody has written for Nativane is not touched.

**What glides has a timer beside the clock of the screen,** four times a second. macOS stops that clock while the window is covered or the screen is off, and what is on its way has to end then too. One timer covers all of these cases, in place of a notification for each, and it runs only while something glides.

## Rejected

- **Events with several values.** A handler gets one value everywhere. An event and a call that returns the rest do the same.
- **One function for all properties, with a name as text.** Shorter for the library, but ADR 0006 holds here too: a wrong name should not compile.
- **A refusal by the function for `set_value`.** It would be the first handler that returns something.
- **`reset` as a `set_...`, which tells nobody.** So it was at first. Then neither the state of the application nor the value for an agent would learn of the new number. A call may cause events, a `set_...` may not.
- **The value and the parts of an extension as part of its events.** They would be sent for every picture although nobody looks.

## Consequences

- An event of an extension comes one turn after the click, also in C++ and Rust. An internal one that names no property comes at once.
- Two extensions with the same name cannot be in one program.
- A library is found by each language in its own way, as that of Nativane, so there is a second file to give to others with every program.
- The parts are for the inspection only. A screen reader sees what the widget itself tells the platform.
