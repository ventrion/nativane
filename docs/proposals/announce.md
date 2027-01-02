# Say what has changed

A proposal for version 0.4.0. The owner has said yes to all seven questions on 2027-01-02. Nothing of it is built yet. It is a plan, not a contract: each slice moves its part into [architecture.md](../architecture.md) and `spec/nativane.toml`. Terms are those of [CONTEXT.md](../../CONTEXT.md). Written on 2027-01-02 against the branch `extensions`.

## In short

**The gap.** A blind user hears what has the focus, and nothing else. They press "Sign up", the window shows "Welcome, Bo!", and the screen reader is silent. The same holds for "All files are copied" after a minute of work. We heard this silence with Orca on GNOME and with NVDA on Windows.

**What you get.** Two properties of a Label. With `announced` its text is spoken when it changes. With `describes` it belongs to a field, as the line with the error below it does, and is spoken together with the field.

**Questions to the owner.** I recommend yes to each.

1. **Is it a property of the Label, `announced`, and off by default?** The developer marks the one line that says how it went. Nothing is ever spoken that is not marked, neither a Label nor a ProgressBar. The price: who does not know of it still has a silent program, so our examples and guides have to show it.
2. **Do we leave out a function such as `ui.announce("Copied")`?** With it one can tell blind users something that nobody sees, and forget those who see. It would also be written by hand in six languages, while a property is generated. The price: a program that only wants to say "Copied" needs a Label for it. The function can be added later.
3. **Does a Label get `describes`, next to `names`?** Today the text of an error has to be given twice, to the Label and to the `accessible_description` of the field, and the second is easily forgotten. With it, one line does both. The price is one more property, in the same manner as `names`.
4. **Is there no choice between "polite" and "urgent"?** Orca 48 does not look at it, and so it would promise what one platform does not keep. What cannot wait belongs into a Message, which takes the focus and is read at once.
5. **Does Nativane wait until a text has rested for 0.3 seconds?** If "10 %", "20 %" and so on follow each other quickly, only the last one is spoken. In our trial, both screen readers read all ten. The price is this third of a second before every announcement.
6. **Does an announcement wait while the user works in another program?** They hear it when they come back. Today NVDA drops it, and Orca speaks into the other program. The price: each backend has to tell the core whether the application is in front.
7. **Can an agent list what was announced?** With `nativane announcements`, a test checks it without a screen reader. It shows what Nativane has handed to the platform, not what was really spoken.

**How much:** five tickets ([section 7](#7-what-it-costs)). The first is a fault that we found on the way and can be mended without any decision: on Windows NVDA does not hear of an error while one types, because we do not send the event for it.

## 1. Two programs

The form of `signup`, in Python. Two lines are new, and nothing else in the program knows of screen readers.

```python
from nativane import Align, App, Ui


def build(ui: Ui) -> None:
    name, result, accepted = ui.state(""), ui.state(""), ui.state(False)

    def problem(name: str) -> str:
        return "A name has no digits" if any(sign.isdigit() for sign in name) else ""

    def submit() -> None:
        if name.get().strip() and not problem(name.get()) and accepted.get():
            result.set(f"Welcome, {name.get().strip()}!")

    field = ui.text_input().value(name).on_change(name.set).on_submit(submit).focus()
    terms = ui.checkbox().text("I accept the terms").checked(accepted)
    ui.window().title("Sign up").width(320).child(
        ui.column().padding(16).gap(12).align(Align.STRETCH)
        .child(ui.label().text("Name").names(field))
        .child(field)
        .child(ui.label().text(name.map(problem)).describes(field))  # new
        .child(terms.on_change(accepted.set))
        .child(ui.button().text("Sign up").on_click(submit))
        .child(ui.label().text(result).announced(True))  # new
    )


App("org.example.Signup").run(build)
```

What a blind user hears:

| They do | They hear |
|---|---|
| type `Bo5` | "5", then "A name has no digits" |
| leave the field and come back | "Name, edit, A name has no digits, Bo5" |
| correct it, accept the terms, press Enter in the field | "Welcome, Bo!" |

The work of `progress`, with a bar:

```python
import time
from threading import Thread

from nativane import Align, App, Ui


def build(ui: Ui) -> None:
    done, status = ui.state(0.0), ui.state("")

    def work() -> None:
        for percent in range(0, 101, 5):
            ui.post(done.set, percent)
            time.sleep(0.1)  # stands for the real work
        ui.post(status.set, "All files are copied")

    def start() -> None:
        status.set("Copying")
        Thread(target=work, daemon=True).start()

    ui.window().title("Progress").width(280).child(
        ui.column().padding(16).gap(12).align(Align.STRETCH)
        .child(ui.progress_bar().accessible_label("Copying").value(done))
        .child(ui.label().text(status).announced(True))  # new
        .child(ui.button().text("Start").on_click(start))
    )


App("org.example.Progress").run(build)
```

They hear "Copying" and, when it is done, "All files are copied". **What counts goes into the ProgressBar, what has happened into the Label.** A Label with "35 %" should not be `announced`: if the work is slow, each number would be spoken.

The two lines in each language:

```rust
.child(ui.label().text(name.map(problem)).describes(field))
.child(ui.label().text(result).announced(true))
```

```cpp
.child(ui.label().text(name.map(problem)).describes(field))
.child(ui.label().text(result).announced(true))
```

```go
ui.Label().BindText(nativane.Map(name, problem)).Describes(field),
ui.Label().BindText(result).Announced(true),
```

```ts
ui.label().text(name.map(problem)).describes(field),
ui.label().text(result).announced(true),
```

```csharp
ui.Label().Text(name.Map(problem)).Describes(field),
ui.Label().Text(result).Announced(true),
```

## 2. `announced`

`announced` (`bool`, false) is a property of Label alone. The rules are in the core, so they are the same on every platform:

- **What is spoken** is what the screen reader says of the Label: its `accessible_label`, or else its text. It is spoken when it changes, when the Label itself becomes visible, and when it is put into a window that is open. An empty text is not spoken.
- **What opens with its surroundings is no change.** The Labels of a window, a Dialog, a page of Tabs or a row are not announced when that appears.
- **What nobody sees is not spoken:** a Label that is hidden, or is in something hidden. One that is only scrolled out of view is spoken, as the error at the top of a long form should be.
- **It waits until the text has rested for 0.3 seconds.** A change in that time starts the wait anew. This also lets the screen reader first say where the focus has gone.
- **Several at once become one.** If two Labels are due together, their texts are joined, in the order of the tree. A browser may otherwise speak [only the last one](https://developer.mozilla.org/en-US/docs/Web/API/Element/ariaNotify).
- **The same text is not repeated,** as it has not changed. A program that wants it again empties the Label when the work begins and writes the text when it ends. If both happen in one handler, nothing has changed.
- **Behind another program it waits** (question 6) and is spoken when the user comes back, with the text that the Label then has. For news that cannot wait there will be the notifications of 0.7.0.

**Why no choice of urgency.** Every guideline says "polite, except in an emergency", and the word "urgent" invites to be used. It also means something else everywhere: a browser and macOS would interrupt what is being said, while Orca makes no difference, and neither did NVDA with a plain window. All our announcements are the polite kind.

**Why no function.** `ui.announce(text)` is what the platforms have, and it is shorter at first sight. But then a program has two places that say what happened, the Label and the call, and sooner or later they differ. WCAG, the standard for accessible pages, asks for this for [status messages](https://www.w3.org/WAI/WCAG22/Understanding/status-messages.html), which are texts that appear in the page.

## 3. `describes`: the error at a field

`describes` (a node, or none) works as `names` does, with the same kinds and the same rules: one Label for one node, a second one is an error, and it follows the text. The text of the Label becomes the description of the node. An `accessible_description` of the node wins. While the Label is hidden, there is no description from it.

**A changed description is already spoken.** Orca and NVDA both say the new description of a control while the focus is in it, and say it again with the field when the focus comes back. So an error needs no announcement at all. Plain GTK4 and a plain web page did so in the trial, and our backends use the same calls for `accessible_description`. On Windows we change the description and do not send the event that tells of it. That is the first ticket.

**Both on one Label.** If a program announced the error as well, the user would hear it twice (tried with both). So while the focus is in the control that a Label describes, `announced` does nothing. A form with three errors then does best what the [guide](../guides/form.md) does: it puts the focus into the first wrong field, and the screen reader says that field with its error.

**Why not as ARIA has it.** Web pages have `aria-errormessage` for this. In our trial NVDA with Edge said nothing when it came, but did read `aria-describedby`. That is what we use.

**Not part of this:** a mark that a field is wrong, in red and for screen readers. It belongs to the few meanings of the look, planned for 0.5.0, and can then build on `describes`.

## 4. ProgressBar

It gets nothing new. NVDA beeps by itself while a bar moves, also in our trial. Orca was silent. Its user hears the bar when they go to it, and the end from the Label. If the ProgressBar spoke too, the user of NVDA would hear beeps and numbers over each other.

## 5. What an agent sees

```
$ nativane announcements
1  main/column[0]/label[2]  Copying
2  main/column[0]/label[2]  All files are copied
3  main/column[0]/label[2]  Cancelled  (waiting: the application is not in front)
```

- **It lists the last twenty,** each with a number that goes on, so that a test can tell a new one from an old one with the same text. Joined texts are one entry with several paths.
- **The answer waits** until no text is still resting, for at most one second. So a test presses a button, asks, and needs no pause of its own.
- **On a machine without a screen** an entry may stay `waiting`, as no window is ever in front there. It is listed all the same, so the test works there too.
- **`tree` and `node`** show `announced` and `describes` as properties. A node with a description from a Label has it as the member `description`, like the `name` from `names`.
- **Errors are not in the list,** as the platform speaks them with the field. A test looks at the `description` of the field.

## 6. The platforms

"Tried" means that we have read what the screen reader was about to say, in its own log.

| | What we would use | What was tried | Only read, or open |
|---|---|---|---|
| GTK4, with Orca 48.1 on GNOME 48 | [`gtk_accessible_announce`](https://docs.gtk.org/gtk4/method.Accessible.announce.html) at the window; it is there since GTK 4.14, our oldest version | spoken, also when minimized or behind another program. At a Label it was **silent** until Orca had looked at that Label once. A changed description of the field with the focus is spoken | Orca's source does not look at the priority. Orca with KDE |
| Windows, with NVDA 2026.3.3 on Server 2025 | a "live region": a small invisible window of ours has the text, and the event `EVENT_OBJECT_LIVEREGIONCHANGED` tells of it | spoken from a plain window, from a Label of Nativane and from an invisible window; silent behind another program. A changed description is spoken with `EVENT_OBJECT_DESCRIPTIONCHANGE`, silent without | Narrator, JAWS, Windows 10 and 11 |
| macOS | [`announcementRequested`](https://developer.apple.com/documentation/appkit/nsaccessibility-swift.struct/notification/announcementrequested), for the window in front | **nothing**: VoiceOver could not be tried | whether VoiceOver says a changed description of the field by itself. If not, the backend announces it |
| Web, with NVDA and Edge 159 | [`ariaNotify`](https://developer.mozilla.org/en-US/docs/Web/API/Element/ariaNotify), in Chrome since 141, Firefox 150 and Safari 27; in older ones a hidden element with `role=status` | both spoken. A changed description is spoken | Orca and VoiceOver with a browser; Firefox and Safari; a browser behind another window |

Three ways that look right and are not:

- **`UiaRaiseNotificationEvent` on Windows.** It is the newer call and the one that one finds first. Our plain window raised it 27 times while it was in front. Each time it reported success, and NVDA said nothing. It may work for a program that describes its windows to Windows by itself, which ours mostly do not; we did not try that.
- **A new element with `role=status` in a browser.** NVDA with Edge was silent when the element came together with its text, and when a hidden one got its text and was shown in the same moment. Our Labels do exactly that. An element that got the role and its text together was spoken.
- **Many changes with `role=status`.** Of ten in a second only seven were spoken, and with `ariaNotify` all ten.

Nobody who writes an application should have to find this out.

## 7. What it costs

Each slice fits one worker. **S** is below 1,000 lines written by hand, with tests, **M** up to 2,000.

| # | Slice | After | Size | What could go wrong |
|---|---|---|---|---|
| 1 | Windows: send the event for a changed description | | S | a fault, needs no decision |
| 2 | `announced`: core, headless, GTK4, web; `nativane announcements` | the Timer of [forms.md](forms.md), for its clock | M | what counts as a change: rows, pages, Dialogs |
| 3 | `announced`: Win32, AppKit | 2 | S | macOS: nobody of us has heard VoiceOver say it |
| 4 | `describes`, all platforms | 1 | M | an old description that stays when the Label is gone |
| 5 | The examples `signup` and `progress`, the guides on forms and on long work, the trials with Orca and NVDA again | 3, 4 | S | |

- **The contract** gets the two properties (section 2 of the architecture), an op `Announce`, a report of the backend that the application has come to the front (both section 3), and the method `announcements` (section 7). CONTEXT.md gets **Announcement**, with the words to avoid: notification, live region, alert.
- **The C ABI** gets only generated functions, and so do the bindings.
- **The conformance suite** gets one scenario for each property. It checks what the core hands out. That a platform speaks it, only the trials with Orca and NVDA can show, and they stay a thing to do by hand.
- **If the clock of the Timer comes later,** slice 2 can begin with "once in a turn" in place of the 0.3 seconds. The quick numbers would then all be spoken.

**What a no changes.** To question 2: about 200 lines by hand in the bindings, and the rules on hidden Labels do not hold for the function. To question 3: slice 4 is gone, and the guide keeps its double line. To question 4: an enum, and a sentence that it does nothing with Orca. To questions 5 and 6: slice 2 shrinks, and the platforms differ. To question 7: nobody notices when an announcement breaks.

## 8. Left out

| | Why |
|---|---|
| A ProgressBar that says "halfway" | a Label can |
| The state of a control that changes without the focus, such as a button that becomes enabled | nobody asked for it; a Label says why |
| Text in a Table or in the canvas that announces itself | a Label beside it does |
| A language for the text | the other texts of an application have none either |

## 9. What was tried, and how

On 2027-01-02, with small programs that are not kept. GTK 4.18.6 in Python with Orca in the container of [scripts/desktops](../../scripts/desktops/README.md). On a runner of GitHub, in two rounds of the [trial with NVDA](../../scripts/windows/nvda/README.md): a plain program with the calls of Windows, a program in Nativane that raised the events itself, and a page in Edge. All with a voice that says nothing, so how announcements cut each other off was not heard. Chromium 156 showed the roles and the error message in its accessibility tree in every case, also in those where NVDA then said nothing, so that tree proves little.

The two programs above were checked by mypy without the two new calls. The lines in the other languages have only been read. The sizes are estimates.
