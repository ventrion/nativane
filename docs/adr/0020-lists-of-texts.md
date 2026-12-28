# Lists of texts are one more type of value, and a choice is named by its text

The contract is in sections 2, 3, 7, 8 and 10 of the architecture document. Select is the first kind with such a property; RadioGroup, Table and the file dialogs use the same type.

## The type

**`strings` is a value like the others:** a list of texts in UTF-8, which is set, compared and bound as a whole. There is no call that adds or removes one text. A property that follows a signal gives the whole list anyway, and a list of nodes, one for each option, would need a loop in the application that adds and destroys them.

- **In the core it is shared** (`Strings`, an `Arc<[String]>`), because one value goes through the tree, the batch and the backend. A copy costs nothing, two that share their texts are equal at once, and any others are compared text by text. An equal list is not sent, so a control does not lose its open list or its place for nothing.
- **What a property demands of its list is in the spec,** not in the type: `distinct = true` says that the texts are all different and none is empty. It holds for `options` and will for keys. File endings need no such rule.
- **As the value of an event** the type is meant to work too, and nothing in the design is in the way: `ValueType::Strings` is a type of `EventSignature`, and the generators name the function type `nva_strings_event_fn`. It gets the pointers, the lengths and the number, valid until the handler returns, each text with a NUL after it. It is not built before the first event needs it.

## The C ABI

`const char *const *texts, const size_t *lengths, size_t count`

- **Two lists and not a list of structs,** because ADR 0011 has no struct. `lengths` may be NULL, and one of them may be `NVA_STRLEN`: that text ends with a NUL. So a program in C passes `(const char *const[]){"A4", "Letter"}, NULL, 2`.
- **Everything is copied before the call returns.** The program may free the texts and both lists at once.
- **`texts` may be NULL only with the number 0,** as for a string with the length 0. A text that is NULL, or not UTF-8, refuses the whole list, and the message says which one it is. Nothing of the list is taken.
- **One text with separators,** such as `"A4\nLetter"`, was the alternative. It needs no new type of argument, but then a text cannot have the separator, and a mistake gives two options instead of an error.

## The bindings

| | Takes | Reason |
|---|---|---|
| Rust | arrays, slices and vectors of `&str` or `String` | An empty one needs the type of its texts, as `Vec::<String>::new()`: from `[]` alone the compiler cannot tell it. |
| C++ | `{"A4", "Letter"}`, and a range whose texts exist already and that can be read while it is `const` | A range that makes each text as it is read, such as a `transform` that returns a `std::string`, does not compile: the text would be gone before the library copies it. Nor does a view that cannot be read while it is `const`, such as a `filter`: a program makes a `std::vector` of it first. In braces an element is what stands for one text, so a null pointer reaches the library, which refuses the list, and two pointers in braces are two texts. |
| Python | any sequence of `str`, but not a `str` | A `str` is a sequence of its characters, so `options("A4")` would be the options `A` and `4`. At run time it is an error. The type checkers refuse it through the protocol `Texts`, whose `__contains__` takes any object, which that of a `str` does not. A set has no order and is refused. |
| Go | `Options("A4", "Letter")`, `Options(list...)`, `BindOptions` | cgo allows no pointers to pointers of Go. The binding hands over one text with all in it and their lengths, and C finds where each begins. |

## The value of a Select

**It is the text of the option.** The proposal compares this with a position and with a key. The type `string` is that of a TextInput, and the property is the same `value`.

- **A value without an option is no error.** `options` and `value` are set one after the other, in either order, and options may come from another thread. So the core keeps both as they are, and the backend shows what fits: after each change of either it looks for the value among the options.
- **A choice counts at once.** What the user has chosen is the value that the control looks up, also before the core has handled the edit. A backend that looked up the value it has last applied would bring back the option from before, while the core stores the choice and never sends it, as the control is taken to show it already. If the options that arrive in between lack the choice, it still wins in the core, and the control shows nothing until the options have it again or the application sets another value.
- **An option is one line,** as `value` is already: the core removes CR and LF from both. Whether two options are equal, or one is empty, is decided without them, or `"A4"` and `"A4\n"` would be the same option in the control and two in the core.
- **The inspection cannot choose what the user cannot:** the core refuses `set_value` with a text that is none of the options, so also with `""`, before it asks the backend.

**When `change` comes.** The platforms differ in what the arrow keys do in an open list: by its documentation, the control of Windows tells of each step (`CBN_SELCHANGE`) and then whether the user has chosen (`CBN_SELENDOK`) or not (`CBN_SELENDCANCEL`). A browser tells only of the end. The rule is that of the browser, as an application that saves or loads something with `change` should not do it for each option that is passed: an open list changes nothing until the user takes an option from it, and leaving it otherwise changes nothing at all. That holds for GTK, Windows and macOS. On the web the browser decides (below).

**The wheel** never changes the value. Where a control takes the option next to the chosen one when the wheel turns over it, as that of Windows does, the backend passes the wheel on. In a ScrollView the user otherwise changes a setting without noticing, while wanting to read on.

**Built for GTK4 and the web.** The controls of Win32 and AppKit are not, and what is said here of them is the contract that they have to keep, and is not tried.

**GTK4** has `GtkDropDown` over a `GtkStringList`. It tells of a choice only when an option is taken, not while the arrow keys move in the open list. It also tells when its list of items is changed, which the backend does not pass on while it writes. It closes the list without a choice when the options change and when the control is disabled or hidden. Three things it does not do as the contract asks:

- It cannot show that nothing is chosen while it has items, as it chooses the first. So while the value is none of the options, there is one more item in front of them, an empty one, whose row takes no room. The row has the keyboard when the list opens, as with a row that takes no focus the list has none at all, and no key moves in it. So Up, Home and PageUp from the options go to the first one, and assistive technology is told that the row is not there, and which of the options each other row is. Typing does nothing in the list.
- It is as wide as the chosen item. The button has a factory of its own, whose label takes the width of the longest option and cuts a text off with an ellipsis.
- Its list keeps the highlight on the row that the arrow keys were on when it was left, so the highlight is set to the chosen option when the list opens.

**The web** has `<select>`, with `selectedIndex = -1` for nothing. The browser decides what is a choice: each `change` event is one, at once. A closed control changes with each arrow key. Chromium also gives the highlighted option when an open list is left with Escape or with a click, and when the control is disabled while its list is open, as seen on Linux; Firefox keeps the option with Escape. To take such a choice back, a backend has to guess from the keys and clicks around the event whether the option was taken. A guess like that fails when the list is left by the wheel, by a new size of the window, by a click on the control or with a held Escape, and loses a real choice where a browser sends none of these events. So nothing is taken back, and a page of Nativane behaves as other pages do. New options leave the list of Chromium open, and hiding the control closes it without a choice. The wheel changes nothing in a closed `<select>` of Chromium and Firefox on Linux, so the backend does nothing about it.

Not tried are browsers on Windows and macOS, a choice with the mouse in the list of Chromium, which the tests without a screen cannot click into, and screen readers.
