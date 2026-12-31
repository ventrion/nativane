# A Label is a heading, or names the control beside it

The contract is in section 2 of the architecture document, under "First widget set".

**`style` is the look and the role in one.** SwiftUI has a second word for screen readers, which is easily forgotten. So there is no free choice of fonts: a text that only looks like a heading would be none.

- **GTK4 fixes the role of a widget** once a screen reader may have seen it, and refuses another one with a message in the log. That ends when the widget leaves its window. So for a change of the role the backend takes the Label out of its place and puts it back at once, in the same batch. The widget stays, with its text, its context menu and what it names, which a new widget would have to be given. A Label never has the focus, so nothing is lost.
- **Windows takes the heading level of a plain `STATIC` by an annotation** (`IAccPropServices`), as UI Automation shows in a test. So the backend need not answer for the text itself, as it does for a Slider.
- **AppKit has had no constant for the role before macOS 26.** But Safari has told VoiceOver of `AXHeading` for long, with the level as its value, and AppKit has a spoken name for it. The backend does the same with a cell of its own class on every version. We have not listened to VoiceOver on an older one.

**A property whose value is a node.** `names` is the first one. It has the type `node`, with the `kinds` that it can be of, so that the spec, the C ABI, the tests in C and the interface `every` of all bindings know it like any other property, and nothing about it is written by hand for one language.

- **A method of its own,** like `context_menu`, was the other way. It would have been seven pieces written by hand, and no suite would have asked for them.
- **No signal has a node.** A node is a handle to something that may be gone, and nothing that an application computes. So `names` takes a node alone, and the C ABI has no `bind` for it.
- **There is no way to take a name back** but to destroy the Label or to name another node. A word for that can be added when somebody needs it.
- **A second Label for one node is an error** and does not replace the first. It is nearly always a line that was copied and not changed, which would leave the right control without its name, unseen.

**The core makes the name.** It sends the backend the text of the Label as the `accessible_label` of the node. So the name is the same on every platform and in every case: for a Label that is hidden, in no window or in another one, and one platform cannot forget to follow the text. What a platform knows of the two beyond that it gets with `SetNamedBy`. The op holds as long as `names` does, and says with `gives_name` whether the name comes from the Label. An `accessible_label` of the control takes the name away from the Label but not the click, and a Label without a text yet, from a signal, must not hide the text of a Checkbox. GTK4 and macOS relate the two only while the Label gives the name.

- **GTK4:** the relation "labelled by".
- **Web:** `aria-labelledby` while the Label gives the name, and always `for` where a click is to go to the control.
- **macOS:** `accessibilityTitleUIElement`, in place of the text, or VoiceOver might read it twice. It is used where the control has no text of its own and the Label is a plain text that is shown in the same window; the value of a heading is its level and not its text. Elsewhere the control has the text as its label.
- **Windows:** nothing. It takes names as texts.

## Considered options

- **Only the relation of each platform.** AppKit makes the view of a Label only once it is in a window, a browser finds only what is in the document, and Windows has none. Three backends would have to write the text as well, each at other times.
- **The name from the Label before the control,** as Windows guesses it. A hint between two fields would become the name of the second.
