# A text with several lines is one value, with line feeds alone

The contract is in sections 2 and 3 of the architecture document. TextArea is the first kind whose `value` has several lines.

## The line breaks

**`\n` alone, made in the core.** GTK4 keeps CR LF as it is pasted, the control of Windows knows nothing else, and a browser turns all into `\n` by itself. If each backend passed on what its control has, a program that splits the text at `\n` would be right on one platform and have a CR at the end of each line on another. So the core stores one form, whoever writes the value, as it does with the line breaks of a TextInput.

- **It is a rule of the kind, not of the property.** `value` is one property of TextInput, TextArea, Select and RadioGroup, and has one line in all but the TextArea. A property of its own, spelled `value` as the number of a Slider is (ADR 0020), was the alternative: the type is the same here, and a client of the inspection would see no difference.
- **An edit with other line breaks goes back to the control** by rule 5 of section 3, so that a bound signal, the core and the control agree. That happens only after a paste of such a text on GTK4. The price is that this paste cannot be undone.
- **The control of Windows gets CR LF from whoever writes into it:** the backend, a paste, a screen reader or another tool. It shows a line feed alone as no line at all, while the text would already equal that of the core, so that nothing would be sent back. The backend corrects the messages that carry a text, and gives the core `\n`.
- **A signal keeps what it was given,** also with CR LF. State goes one way.

- **On macOS a paste gets `\n` before it is in the control,** so that it can be undone. Control or Option with Return would insert U+2028 there; they begin a line like Return.
- **Nothing is replaced while the user types on macOS,** neither quotes nor dashes, words or links. In a TextInput the settings of the user decide, but there they are asked for one line; a text of a TextArea may as well be a configuration or a message with code, and the other platforms do none of it.

## A new value

**The control is told only of what differs.** On GTK4 the backend finds the beginning and the end that both texts have and replaces what is between them. Replacing all has GTK lay out every line again, and it forgets where the text was scrolled to; so it keeps the lines in view by itself, unless the first of them is replaced. A browser replaces all, and is told the position again. So does Windows, where the backend looks for the first line in view in the new text. On macOS only what differs is replaced too, and the backend does the same, as AppKit keeps the distance from the top. It has AppKit lay out the text with the older of its two ways (TextKit 1): the newer one guesses how high the lines are that were not in view yet, so that no place in the text is where it seems to be.

**Undo ends there.** A browser forgets its steps when a program writes the text, and so does `gtk_text_buffer_set_text`, as they are about a text that is no longer there. A handler that rewrites what is typed therefore takes the undo away. It is the same in a TextInput on every platform.

**Another `wrap` is another control on Windows,** which asks for that only when it makes one. The new one gets the text, the selection, the focus and the place of the old one, but not its undo.

## The keys

**Tab leaves the field.** GTK4 and AppKit would insert a tab character. A form has to be usable with the keyboard on every platform in the same way, and somebody who cannot see the screen would otherwise be caught in the field. An application that needs tabs, as an editor for code does, hosts a widget of its own.

**Enter never submits.** There is no `submit`: Ctrl+Enter, which some applications have for that, is a shortcut of a MenuItem.

## The whole text with each edit

An edit carries the text and not what has changed. A difference would need a second type of event in all languages, and every application would have to put it into its own copy of the text, where a mistake shows only later. How much time this takes is measured in the proposal of the milestone.
