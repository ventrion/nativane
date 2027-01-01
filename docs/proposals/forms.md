# Whole forms

A proposal for version 0.4.0. The owner has said yes to all eight questions on 2027-01-01. Nothing of it is built yet. It is a plan, not a contract: each slice moves its part into [architecture.md](../architecture.md) and `spec/nativane.toml`. Terms are those of [CONTEXT.md](../../CONTEXT.md). Written on 2027-01-01 against the branch `extensions`.

## In short

**What you get.** A field for a password, one for a number, one for a date, suggestions below a text field, tooltips, and timers. All are written like the controls there are, in every language.

**Questions to the owner.** I recommend yes to each.

1. **Is the password field a control of its own, `ui.password_input()`?** The alternative is a switch on the text field. macOS has a separate control for passwords, so a switch would have to exchange the control while somebody types. And a switch can be forgotten, or turned off by mistake, and then everybody reads the password.
2. **May an agent learn of a password only whether the field is empty?** It can enter a password but never read one. A picture shows the dots that a person sees, so their number can be counted there.
3. **Does a number field always have a number?** What is no number goes back to the last one when the user leaves the field. So no program ever gets a wrong number or has to check for one. The price: a number that may be missing, such as "age, if you like", still needs a text field. It can be added later.
4. **Are suggestions a property of the text field, and does the program decide which ones to show?** The user may always type something else. If Nativane chose, a program could not show what its server has found, or "Munich" for "Muinch". The price is one line in the program that looks for the matching ones.
5. **Is a date the text `"2027-01-31"` in every language, and `""` if there is none?** Each language has a type of its own for dates, or none, and some of these also carry a time and a time zone, which move a birthday by a day. The user never sees this text, but the date as it is written in their country.
6. **Do we make the date field ourselves on Linux, Windows and macOS, from a text field and the calendar of the platform?** GTK has no date field. That of Windows stays white in dark mode and needs a check box to be empty. That of macOS cannot be empty. In the browser we take the browser's own. The price: in dark mode the calendar of Windows has an old look.
7. **Do tooltips come with the mouse only?** No platform that we tried shows them when one comes to a control with the keyboard. They do come on controls that are disabled, which is where a user asks "why?". Screen readers hear them as a description. What a user has to know does not belong into a tooltip, and our guide would say so.
8. **Is a timer a part of the window, `ui.timer()`, that nobody sees?** It ends when its window or dialog goes, so none can be forgotten, and an agent can make it tick without waiting. The alternative is a function such as `ui.every(...)`. It would be written by hand for each language, and a program would have to stop it itself.

**How much:** ten tickets ([section 9](#9-what-it-costs)). After the first three there are passwords, tooltips and timers on all platforms.

**Found on the way:** with GTK 4.18, any other program of the same user can read a password field in plain text, through the interface for screen readers. Our field must not allow that ([section 1](#1-password)).

## A whole form

In Python, with everything that is new. It books a table, says why it cannot be sent yet, and gives up after five minutes.

```python
from nativane import Align, App, Ui

CITIES = ["Berlin", "Bern", "Bonn", "Hamburg", "Madrid"]


def build(ui: Ui) -> None:
    city, day, password = ui.state(""), ui.state(""), ui.state("")
    guests = ui.state(2.0)
    left = ui.state(300)

    def matching(typed: str) -> list[str]:
        return [name for name in CITIES if typed.lower() in name.lower()]

    def missing(city: str, day: str) -> str:
        return "" if city and day else "Choose a city and a day first"

    def book() -> None:
        print(f"{city.get()}, {day.get()}, {guests.get():.0f} guests")
        ui.quit()

    def tick() -> None:
        left.update(lambda seconds: seconds - 1)
        if left.get() == 0:
            ui.quit()

    problem = city.combine(day, missing)
    fields = {
        "City": ui.text_input().value(city).on_change(city.set).suggestions(city.map(matching)),
        "Day": ui.date_input().value(day).on_change(day.set).minimum("2027-01-01"),
        "Guests": ui.number_input().value(guests).on_change(guests.set).minimum(1).maximum(12),
        "Password": ui.password_input().value(password).on_change(password.set),
    }
    form = ui.grid().columns(2).gap(12).padding(16).align(Align.CENTER)
    for text, field in fields.items():
        form.child(ui.label().text(text).names(field)).child(field.grow(1))
    form.child(ui.label().text(left.map(lambda seconds: f"{seconds} s left")))
    form.child(
        ui.button().text("Book").primary(True).on_click(book)
        .enabled(problem.map(lambda text: text == "")).tooltip(problem)
    )
    form.child(ui.timer().id("clock").interval_ms(1000).on_tick(tick))
    ui.window().title("Book a table").child(form)


App("org.example.Book").run(build)
```

## The API in each language

Only what is new, each with what one usually gives it. `cities` is a signal that the program computes from `city`.

```rust
let cities = city.map(|typed| matching(typed));
ui.column().gap(12).align(Align::Stretch)
    .child(ui.password_input().value(password).on_change(move |text| password.set(text)))
    .child(ui.number_input().minimum(0).decimals(2)
        .value(price).on_change(move |number| price.set(number)))
    .child(ui.text_input().suggestions(cities)
        .value(city).on_change(move |text| city.set(text)))
    .child(ui.date_input().maximum("2027-12-31")
        .value(day).on_change(move |date| day.set(date)))
    .child(ui.button().text("Save").tooltip("Keeps it on this computer"))
    .child(ui.timer().interval_ms(1000).on_tick(move || left.update(|seconds| *seconds -= 1)))
```

```cpp
auto cities = city.map(matching);
ui.column().gap(12).align(nativane::align::stretch)
    .child(ui.password_input().value(password)
               .on_change([=](const std::string& text) { password.set(text); }))
    .child(ui.number_input().minimum(0).decimals(2)
               .value(price).on_change([=](double number) { price.set(number); }))
    .child(ui.text_input().suggestions(cities)
               .value(city).on_change([=](const std::string& text) { city.set(text); }))
    .child(ui.date_input().maximum("2027-12-31")
               .value(day).on_change([=](const std::string& date) { day.set(date); }))
    .child(ui.button().text("Save").tooltip("Keeps it on this computer"))
    .child(ui.timer().interval_ms(1000)
               .on_tick([=] { left.update([](int& seconds) { --seconds; }); }));
```

```python
cities = city.map(matching)
(
    ui.column().gap(12).align(Align.STRETCH)
    .child(ui.password_input().value(password).on_change(password.set))
    .child(ui.number_input().minimum(0).decimals(2).value(price).on_change(price.set))
    .child(ui.text_input().suggestions(cities).value(city).on_change(city.set))
    .child(ui.date_input().maximum("2027-12-31").value(day).on_change(day.set))
    .child(ui.button().text("Save").tooltip("Keeps it on this computer"))
    .child(ui.timer().interval_ms(1000).on_tick(lambda: left.update(lambda s: s - 1)))
)
```

```go
cities := nativane.Map(city, matching)
ui.Column().Gap(12).Align(nativane.AlignStretch).Children(
	ui.PasswordInput().BindValue(password).OnChange(password.Set),
	ui.NumberInput().Minimum(0).Decimals(2).BindValue(price).OnChange(price.Set),
	ui.TextInput().BindSuggestions(cities).BindValue(city).OnChange(city.Set),
	ui.DateInput().Maximum("2027-12-31").BindValue(day).OnChange(day.Set),
	ui.Button().Text("Save").Tooltip("Keeps it on this computer"),
	ui.Timer().IntervalMs(1000).OnTick(func() { left.Update(func(s int) int { return s - 1 }) }),
)
```

```ts
const cities = city.map(matching);
ui.column().gap(12).align("stretch").children(
  ui.passwordInput().value(password).onChange(text => password.set(text)),
  ui.numberInput().minimum(0).decimals(2).value(price).onChange(number => price.set(number)),
  ui.textInput().suggestions(cities).value(city).onChange(text => city.set(text)),
  ui.dateInput().maximum("2027-12-31").value(day).onChange(date => day.set(date)),
  ui.button().text("Save").tooltip("Keeps it on this computer"),
  ui.timer().intervalMs(1000).onTick(() => left.update(s => s - 1)),
);
```

**One rule to guess the rest:** every field in which one types is called `..._input` and has `value`, `on_change` and `on_submit`, which is Enter as in a TextInput.

| Kind | Properties (default) | Events |
|---|---|---|
| PasswordInput | `value` (""), `placeholder` ("") | `change(value: string)`, `submit` |
| NumberInput | `value` (0), `minimum` and `maximum` (about ±9 × 10^15), `step` (1, above 0), `decimals` (0, up to 15) | `change(value: f64)`, `submit` |
| DateInput | `value` (""), `minimum` (""), `maximum` ("") | `change(value: string)`, `submit` |
| TextInput | as today, and `suggestions` (none) | as today |
| Timer | `interval_ms` (1000, at least 10) | `tick` |
| every kind with a place in a layout | as today, and `tooltip` ("") | |

The three inputs have the groups `common`, `control` and `item`, take the focus, and are as wide as a TextInput. Of a Timer see [section 6](#6-timers).

## 1. Password

| | What it has | Copy and cut | Who else can read it |
|---|---|---|---|
| GTK4 | [`GtkPasswordEntry`](https://docs.gtk.org/gtk4/class.PasswordEntry.html) | do nothing (tried) | **with 4.18 every client of the interface for screen readers, in plain text** (tried) |
| Windows | `EDIT` with [`ES_PASSWORD`](https://learn.microsoft.com/en-us/windows/win32/controls/edit-control-styles) | do nothing (tried) | another process that asks for the text is refused (tried) |
| macOS | [`NSSecureTextField`](https://developer.apple.com/documentation/appkit/nssecuretextfield), a class of its own | not tried | not tried |
| Web | `<input type="password">` | do nothing (tried) | a screen reader gets dots (tried); a script of the page can read it |

**A kind of its own.** Every property can change while the program runs, and the conformance suite insists on it. With `ui.text_input().password(true)`, macOS would need another control at that moment, with the caret and the focus moved over. And the inspection would have to look at a second property before it shows a text. With a kind, the type says that the text is a secret, from the first moment to the last.

**What is never shown.** The value of the spec gets the mark `secret`. In the core it is a type of its own, like the bytes of an Image, that cannot be printed by accident. So the text is in none of these:

| Place | What is there instead |
|---|---|
| `tree`, `node` and the answer to an action | `"value": {"filled": true}`, and the command says `filled` or `empty` |
| messages, debug output, a panic, the log of a program | `(secret)` |
| a picture | the dots of the platform |
| the interface for screen readers | dots, with their number |

- **Dots can be counted.** To hide their number in a picture too, we would have to paint over the field, and then the picture would no longer show what the user sees. In the answers, the number is left out.
- **GTK can show the last character for a moment,** if the user has set `gtk-entry-password-hint-timeout`. In the trial it was in the picture. So the backend switches that off while the inspection is on.
- **An agent enters a password** with `set_value`, as in every field. What it sends is its own, and the answer does not repeat it.
- **The suite proves it:** a scenario enters a password that is found nowhere else, and then looks for it in every answer, every message and all output of the program, on every backend and in every language.

**The hole in GTK.** In the trial, a second program read `geheim` from a `GtkPasswordEntry` of GTK 4.18.6 over the accessibility bus. [The source](https://github.com/GNOME/gtk/blob/4.18.6/gtk/a11y/gtkatspitext.c) says why: it hands out the real text. The [present source](https://github.com/GNOME/gtk/blob/main/gtk/a11y/gtkatspitext.c) has dots in that place. Our backend has to hand out dots with every version from 4.14, with an accessible text of its own, and a test over the bus has to show it. We should also tell GTK, as one of its calls still seems to hand out the real characters there.

**What the user can do.** Paste works everywhere; copy, cut and the menu items with these roles do nothing. Whether the platform warns of Caps Lock is its own affair. A password in GTK ends at 65,534 characters (tried), which the core makes the limit for all.

**What we do not promise.** The program itself has the text, in a state like any other, and can show it in a Label. Nativane does not wipe its memory.

**Left out:** a button that shows the password. GTK has one, the other three do not, and a picture would then have the text. Also a word for the browser on whether the password is new or old; it decides by itself what it offers to save.

## 2. Number

| | What it has | What it does not do |
|---|---|---|
| GTK4 | [`GtkSpinButton`](https://docs.gtk.org/gtk4/class.SpinButton.html) | it makes the lowest allowed number of `abc`, and 12 of `12x`; it takes a `.` for the decimal separator in German too, so `15.500` is not 15500; and it tells of a number only when one leaves the field (tried) |
| Windows | `EDIT` with an [up-down control](https://learn.microsoft.com/en-us/windows/win32/controls/up-down-controls) | the arrows count in whole numbers; but they ask before each step, so the backend can do it (tried) |
| macOS | a text field with [`NSStepper`](https://developer.apple.com/documentation/appkit/nsstepper) beside it | nothing connects the two |
| Web | `<input type="number">` | **an English Chromium turns a typed `1,5` into 15** (tried); the place of the caret [cannot be read](https://html.spec.whatwg.org/multipage/input.html#do-not-apply); the wheel changes the number (tried) |

Left to themselves, the same keys would give another number on each platform. So:

**The platform shows the text, the core reads it.** The backend tells the core what is in the field and which decimal separator the user has. Reading, limits, steps and writing are in the core, once for all. On the web we take `<input type="text" inputmode="decimal" role="spinbutton">` with two small buttons of our own; on GTK the `GtkSpinButton`, with our reading in place of its own. The Slider shares its arithmetic in the same way.

**What counts as a number.** Digits, a sign, and the decimal separator of the user, with spaces around it. Nothing else, so also no mark for thousands: `1.500` is 1500 to a German and 1.5 to an American, and a guess would be wrong by a factor of 1000 for one of them. Nor do we write such marks.

**While one types** (`minimum` 10, `maximum` 1000, `decimals` 2, before it was 20):

| In the field | `value` meanwhile | After Tab or Enter |
|---|---|---|
| `15,5` | 15.5, with `change` | `15,50` |
| `5`, on the way to `50` | stays 20 | `10,00`, the nearest allowed, with `change` |
| `5000` | 500, from the key before | `1000,00`, the nearest allowed, with `change` |
| `abc`, or nothing | stays 20 | `20,00`, without `change` |
| `12x` | 12, from the key before | `12,00`, without another `change` |
| `15,999` | 16, with `change`, as it is rounded to `decimals` | `16,00` |

- **`change` comes as one types,** as in a TextInput, but only with a number that is allowed. So a label with a sum follows at once.
- **The text stays as it is typed.** If the program sets the number that is typed already, the field keeps `15,5` and does not become `15,50` under the user's hands.
- **The field is also finished before anything else happens:** before a click, a shortcut, Enter or the closing of the window reaches a handler. On macOS the field keeps the focus while one clicks a button, so with `5` in the field "Save" would otherwise save 20, which nobody sees any more.
- **Letters can be typed.** To swallow them without a word helps nobody, least of all who cannot see the field.

**Whole numbers and decimals** are one kind. `decimals(0)`, the default, is for whole numbers, and `decimals(2)` for a price, which is then written as `12,50`. The value is an `f64` in both cases, as in a Slider. It holds whole numbers exactly up to 2^53, about 9 × 10^15, and that is why the limits are there by default. 0 to 100, as in a Slider, would be a trap: who types 150 would get 100.

**Steps.** The arrows up and down and the two buttons add `step`, Page Up and Page Down ten of them, and all stop at the limits. So 12.50 goes to 13.50, not to 13. Home and End move the caret. The wheel scrolls what is around the field, as with every control. A field with a `step` takes numbers between the steps too.

**What the program sets** and the field cannot show, such as 3.14159 with two decimals or a number beyond a limit, is no error, as with a Slider. The field shows the nearest one, and the property keeps what was set.

**Always a number.** The alternative is a value that can be missing, as the [NumberBox](https://learn.microsoft.com/en-us/windows/apps/design/controls/number-box) of Windows has it. It would be an `Option<f64>` in Rust, `float | None` in Python and a pointer in Go, in every program, for the few fields that may stay empty. `GtkSpinButton` has none either.

**Inspection.** `value` is the number. While the field shows something else, the node also has `"typed": "1,"`. `set_value` takes a number; one outside of the limits is refused, with the limits in the message.

## 3. Suggestions

| | What it has | For us |
|---|---|---|
| GTK4 | `GtkEntryCompletion`, [deprecated since 4.10](https://docs.gtk.org/gtk4/class.EntryCompletion.html), without anything in its place | a list of ours in a `GtkPopover` below the field. In the trial one could go on typing, and the keys below worked |
| Windows | a combo box, and automatic completion for an `EDIT` | a list of ours in a window below the field |
| macOS | [`suggestionsDelegate`](https://developer.apple.com/documentation/appkit/nstextfield/suggestionsdelegate) of the text field, since macOS 15 | that, if it keeps the rules below; otherwise a list of ours |
| Web | `<datalist>` | a list of ours. The browser [may choose by itself](https://html.spec.whatwg.org/multipage/input.html#attr-input-list) what it shows of a `<datalist>`, and [some screen readers do not read it](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/datalist) |

**Which control for what:**

| The user may enter | Control |
|---|---|
| one of a few texts, and no other | Select or RadioGroup, as today |
| any text, with help | TextInput with `suggestions` |
| one of thousands, and no other | not yet: a Select that one can search is left out |

**The rules,** which are those of a [combobox with manual selection](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/):

- **The list opens when the user types** and there are suggestions, or with the arrow down. It does not open when the field gets the focus, nor when the program sets the value.
- **Nothing is chosen for the user.** No entry is marked at first, and nothing is added to what was typed. Enter then takes the text as it is, and does what Enter does in every TextInput.
- **To choose:** the arrows and Enter, or a click. The text takes the place of what was typed, `change` comes as if it had been typed, and the list closes until the user types again. Escape closes the list, and only the next one the Dialog.
- **All suggestions are shown, in the order of the program.** Nativane leaves none out and sorts nothing. Eight are in view, and one scrolls to the others.
- **The focus stays in the field.** An input method in the middle of a word keeps its keys.

**They may come later.** The handler of `change` asks a server, and the answer sets the state that `suggestions` follows. A list that is open changes, and one that is not opens if the field still has the focus and the user has not chosen since. A Timer waits until the user rests for a moment, see [section 6](#6-timers).

**Inspection.** `suggestions` is a property like `options`: the command shows the first twelve. `set_value` takes any text. An agent sees what would be suggested in the answer and sends that. The open list is not in a picture, as with a Select.

## 4. Date

| | Its own field | Can be empty | Dark | Calendar |
|---|---|---|---|---|
| GTK4 | none | | | [`GtkCalendar`](https://docs.gtk.org/gtk4/class.Calendar.html), which knows no limits |
| Windows | date and time picker | only with [a check box in the field](https://learn.microsoft.com/en-us/windows/win32/controls/date-and-time-picker-control-styles) | stays white (tried with three themes) | month calendar; dark only in its old look (tried) |
| macOS | [`NSDatePicker`](https://developer.apple.com/documentation/appkit/nsdatepicker) | no: [its date](https://developer.apple.com/documentation/appkit/nsdatepicker/datevalue) is never missing | not tried | `NSDatePicker` in its graphical style |
| Web | `<input type="date">` | yes (tried) | yes | that of the browser |

That of Windows also took no pasted date, and without the check box Delete did not empty it (tried).

**So on Linux, Windows and macOS it is a text field with a button** that opens the calendar of the platform below it. One can type, paste, and delete what is there, and all three do the same. The browser's own field has all that we need. What the core reads of a number, it also reads of a date, by the same rules: `change` comes when the text is a date that is allowed, and what is none goes back when one leaves the field.

- **How a date is written and read** is up to the country of the user: `31.01.2027` or `1/31/2027`. The backend tells the core the order and the mark between the parts. A year has four digits. `2027-01-31` is always read, so that one can paste it.
- **The names of months and days, and the first day of the week,** come from the platform. In the trial, GTK and Windows began with Monday and wrote "Januar" in German, and GTK with Sunday in American English. The browser does it in its own language, which need not be that of the page (tried).
- **The calendar** opens with the button, or with Alt and the arrow down. A day that is chosen closes it, and the focus is in the field again. `GtkCalendar` lets one choose a day outside of the limits; the field then takes the nearest allowed. It also begins with the arrow keys at its first day and not at the chosen one (tried), which the backend has to mend.
- **The earliest date is 1753-01-01,** the latest 9999-12-31. Windows [counts the days right](https://learn.microsoft.com/en-us/windows/win32/controls/month-calendar-controls) only from 1753 on. It also keeps out the years that a browser reports while one types 1984: 0001, 0019 and 0198 (tried).

**A text in each language,** and how to get at the type for dates, without a new dependency:

| | From the text | Why not that type itself |
|---|---|---|
| Rust | with the crate that the program has | the standard library has none |
| C++ | the three numbers into `std::chrono::year_month_day` | not every library [reads dates](https://libcxx.llvm.org/Status/Cxx20.html) yet |
| Python | `date.fromisoformat(text)` | would fit, with `None` |
| Go | `time.Parse(time.DateOnly, text)` | a moment with a time zone |
| TypeScript | `Temporal.PlainDate.from(text)` | only [from Node 26 on](https://nodejs.org/en/blog/release/v26.0.0), not in 24; `Date` is a moment with a time zone |

- **The core checks the text,** as it checks a `shortcut`. `"2027-02-30"` and `"31.1.2027"` are errors with the line of the call. `""` is no date.
- **Texts in this form sort as the dates do,** and the inspection, JSON and databases have the same.
- **Five types would mean** a new kind of value in every generator, and a word for "none" in each language.

**Inspection.** `value` is the text, `set_value` takes one, and `""` empties the field. `typed` is there as for a number. The calendar is not in a picture.

**Left out:** a time, a date with a time, a span of two dates, other calendars than the Gregorian. Each can be a kind or a property later.

## 5. Tooltips

`tooltip` is a text on every kind that has a place in a layout: on controls, but also on a Label, an Image or a Row. TableColumn, Tab, Menu and MenuItem do not have it.

| | What it has | Disabled control | Focus with the keyboard |
|---|---|---|---|
| GTK4 | [`set_tooltip_text`](https://docs.gtk.org/gtk4/method.Widget.set_tooltip_text.html) | shows it (tried) | shows none (tried) |
| Windows | [tooltip control](https://learn.microsoft.com/en-us/windows/win32/controls/tooltip-controls) | shows none, but does if the place in the window around it has the tooltip (tried) | shows none (tried) |
| macOS | [`toolTip`](https://developer.apple.com/documentation/appkit/nsview/tooltip) | not tried | not tried |
| Web | [`title`](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Global_attributes/title) | not tried | MDN warns that it does not reach users of a keyboard |

- **When it comes and goes,** and where, is up to the platform.
- **On a disabled control it comes too,** on all platforms. That answers the most frequent question about a form: why can I not press this? `tooltip` can follow a signal, as in the example above.
- **With the keyboard there is none.** To show it at every stop of Tab would cover the next field. So it holds only what one can do without. What everybody has to know goes into a Label below the field.
- **Screen readers** hear it as the `accessible_description`, unless there is one. GTK does the same by itself (tried). It is no name: a control without one still has the issue `missing_accessible_name`.
- **Around a control:** the tooltip of a Row also comes over what is in it and has none of its own. GTK does so (tried), and a browser too.
- **Several lines** are allowed. A long text is broken by the backend.
- **Inspection:** it is a property like any other. Whether it is on the screen cannot be seen there, and it is not in a picture.

## 6. Timers

```rust
ui.timer().interval_ms(1000).on_tick(move || now.set(clock()))
```

**A Timer is a node that nobody sees.** It can be put into a Window, a Dialog, a Column, a Row or a Grid, next to what is there, and takes no place: no cell and no `gap`. A Window already takes Menus beside its one child in this way. It has the groups `common` and `control`, so an `id` and `enabled`; `visible` changes nothing.

| | `ui.timer()` as a node | `ui.every(1000, tick)` as a function |
|---|---|---|
| Who owns it | its container, as with every node | the application, until somebody stops it |
| When it ends | with its window, Dialog or row | when `stop` is called. Who forgets it in a Dialog has a timer without a window |
| To pause it | `enabled(is_running)`, with a state | keep what `every` returns, and stop it. In Rust a timer cannot easily stop itself, as its handler is made before it |
| To write in each language | nothing but `restart()`; the rest is generated | all, by hand, in six bindings |
| For an agent | it is in the tree and can be made to tick | it has to be given a name and a way in |

**When it ticks.** While it is in a window that is open and is `enabled`, itself and what is around it. It does so also if that window is hidden, or behind a Dialog, or if it is on a page of Tabs that is not shown. A Timer that is in no window does nothing. When it starts, or starts again, the first tick comes after one interval.

- **Once instead of again and again:** the handler turns it off, with the state that `enabled` follows.
- **`restart()`** begins the interval anew. This is for "when the user has rested for a moment":

```python
rested = ui.timer().interval_ms(300).enabled(is_typing).on_tick(look_up)

def typed(text: str) -> None:
    city.set(text)
    is_typing.set(True)
    rested.restart()
```

`look_up` then sets `is_typing` to `False` and asks the server.

**All Timers go by one clock.** The core looks at the clock once in a turn, and every Timer that is due by then ticks in that turn, in the order in which they were made.

- **No drift:** the next tick is due at the start and a whole number of intervals, not an interval after the handler has ended.
- **Ticks that were missed count as one,** because a handler took long, the computer slept, or a browser [slows down a tab](https://developer.mozilla.org/en-US/docs/Web/API/Window/setTimeout) in the background. So no flood follows. A stopwatch therefore reads the clock and does not count ticks.
- **Input comes first,** then ticks, then posted work. A tick is a handler like any other.
- **The unit is in the name.** `interval(1)` would be a second to some and a thousandth to others. Less than 10 ms [Windows cannot do](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-settimer), and it may come some milliseconds late there. For pictures that move, the canvas has its own way.

**How it is made.** The backends never hear of a Timer. They get one new function, `wake_at`, with the time of the next tick or none: a source of GLib, `SetTimer`, a timer of the run loop, `setTimeout`. That wakes the loop, and a turn runs.

- **In steps** ([ADR 0038](../adr/0038-an-application-in-steps.md)) nothing is new: the timer of the platform ends the wait of a step, the turn ticks, and the step returns. A program in C with a loop of its own needs to know nothing of it.
- **In Node** ([ADR 0039](../adr/0039-the-loop-of-node.md)) this holds as well, so a Timer costs nothing between two ticks. It is a timer of the platform, so it also ticks while a menu is open. `setInterval` still works; a Timer ends with its Dialog, and an agent can make it tick.
- **Settled** (section 7 of the architecture) an application also is with a Timer that runs, as with a ProgressBar that moves.

**Tests without waiting.** There are two ways:

1. **The action `tick`** of the inspection makes a Timer tick at once, through the same handler. With a number it ticks as often, each time in a turn of its own: `nativane tick clock 300` ends the example above. A Timer that is not `enabled` refuses with `disabled`.
2. **The headless backend has a clock that a test can set,** in Rust: `advance(ms)` goes on by this much, and all that is due ticks, in order. This is for the tests of Nativane itself: drift, missed ticks, two Timers at one time.

## 7. Inspection

| | `value` | `set_value` takes | New |
|---|---|---|---|
| PasswordInput | `{"filled": true}` or `{"filled": false}` | a text | |
| NumberInput | a number | a number within the limits | `typed` |
| DateInput | a text | a date within the limits, or `""` | `typed` |
| TextInput | as today | as today | `suggestions` among the properties |
| Timer | | | the action `tick`; its `frame` is `null` |

`missing_accessible_name`, `text_clipped` and `zero_size` hold for the three inputs as for a TextInput. All of this is added, and nothing that is there changes. The schema and the snapshots get new entries.

## 8. C ABI

No new type of argument and no new kind of callback: a password and a date are strings, a number a `double`, suggestions a list of strings. All of these exist, so the bindings in six languages, with C# among them, come from their generators.

```c
nva_node field = nva_date_input_new(app);
nva_date_input_set_value(field, "2027-01-31", NVA_STRLEN);
nva_date_input_on_change(field, changed, NULL, NULL);

nva_node clock = nva_timer_new(app);
nva_timer_set_interval_ms(clock, 1000);
nva_timer_on_tick(clock, tick, NULL, NULL);
nva_timer_restart(clock);              /* the only function that is not generated from the spec */
```

That is about 180 functions next to about 930, most of them for the properties that every control has. The library for tests gets `tick` and a clock that one can set. It is a minor version.

## 9. What it costs

**The contract.** Each change needs a decision record in its slice.

| Section | Change | Slice |
|---|---|---|
| 2 | the mark `secret`; the type `date`, a text that the core checks; a largest value for `decimals` | 2, 4, 6 |
| 2 | a kind without a control and without a place | 3 |
| 3 | the core reads what is typed; the backend tells the separator and the order of a date; the field is finished before other input | 4, 6 |
| 3 | `wake_at`, the clock of a turn, the place of ticks in it | 3 |
| 7 | `filled`, `typed`, the action `tick` | 2, 3, 4 |
| 10 | `restart` | 3 |
| CONTEXT.md | PasswordInput, NumberInput, DateInput, Suggestion, Tooltip, Timer, with the words to avoid: SpinBox, DatePicker, ComboBox, hint, interval | each |

**The conformance suite.** One scenario for each new kind, one for `suggestions` and one for `tooltip`, and the search for the password everywhere. Whether a tooltip or a list is on the screen does not show in the inspection, so each backend tests that by itself, with a real mouse and real keys. The suite for bindings covers the new kinds by itself, except for `restart`.

**The site and the skill.** An example file and a picture from each platform for the four kinds; a guide "Build a form" with the example above and how to say what is wrong with a field; [state.md](../state.md). The pages of the skill are generated.

**Slices.** Each fits one worker. The sizes count what is written by hand, with tests: **S** below 1,000 lines, **M** up to 2,000, **L** up to 3,000. For comparison: Slider and ProgressBar together took between 370 and 750 lines in each backend.

| # | Slice | After | Size | Kind |
|---|---|---|---|---|
| 1 | Tooltips, all platforms | | M | pattern; disabled controls on Windows |
| 2 | PasswordInput, all platforms; `secret` | | M | **careful:** nothing may leak; the hole in GTK |
| 3 | Timer, all platforms; `tick`, `restart`, the clock for tests | | M | new, in the core |
| 4 | NumberInput: core, headless, GTK, web | | L | **risky:** the core reads what is typed |
| 5 | NumberInput: Win32, AppKit | 4 | M | pattern |
| 6 | DateInput: core, headless, GTK, web | 4 | L | the calendar below the field |
| 7 | DateInput: Win32, AppKit | 5, 6 | L | the calendar in dark mode |
| 8 | Suggestions: core, headless, GTK, web | | M | the list and the focus |
| 9 | Suggestions: Win32, AppKit | 8 | L | the list and input methods |
| 10 | Example, guide, site, acceptance | all | M | |

Three can work next to each other: one on 1, 2 and 3, one on 4 to 7, one on 8 and 9. All change `spec/nativane.toml` and the generated files, so they land one after the other. Between 4 and 5, 6 and 7, and 8 and 9 the kind is `unfinished`; for a property there is no such list yet, so 8 and 9 land together.

**What a no changes:** to question 3, slices 4 and 5 grow by the word for "none" in each language. To question 5, slice 6 grows by a type of value in six languages. To question 6, slice 7 shrinks to about half, and a DateInput cannot be empty on macOS. To question 8, slice 3 grows from M to L. The others change little in the size.

## 10. Left out

| | Why |
|---|---|
| A number that may be missing | question 3; can be added |
| A Select that one can search | a choice and not a text; the list of slice 8 could serve it later |
| A mark on a field that is wrong, with its message | a Label does it today; belongs to the few meanings of the look in 0.5.0 |
| Time, date with time, a span of dates | rarer; each on its own |
| A button to show the password | a picture would have the text |
| A search field with a button to empty it | a look of its own on macOS alone |
| Thousands marks, currencies, units | a Label beside the field; reading them means guessing |
| Digits other than 0 to 9 | would need a table for each script |

## 11. What was tried, and how

With small programs that are not kept. GTK 4.18.6 in Python in the container of the checks, with real keys and a real pointer on a virtual screen, in German and American English. Chromium 156 without a screen, in English and German, with real keys. Windows Server 2025 in German, on a runner of GitHub, in C with version 6 of the Common Controls. Everything marked as tried is from these. What has a link is from the documentation or the source.

## 12. What is not verified

- **macOS:** nothing was tried. Open are: copy and cut in `NSSecureTextField`; whether the suggestions of `NSTextField` leave the first entry unmarked and show all that we give; `toolTip` on a disabled control; the look of a text field with a button and an `NSDatePicker` below it; that a click on a button leaves the focus in the field is from what the backend does today.
- **GTK 4.14,** the oldest version that we promise: only 4.18 was tried. In the source of 4.14 the password is handed out as well. That an accessible text of our own closes the hole was not tried.
- **Windows:** the list of suggestions below a field, and whether the completion that Windows has could take its place; the month calendar in a window of its own; Windows 10 and 11, as only the Server was there. What UI Automation tells of the password field stayed open, as the trial did not reach that far.
- **Web:** Firefox and Safari were not tried, and their date fields look different. Chromium sends no event when the last part of a date is deleted (tried), so the backend has to look after each key. Whether a browser shows `title` on a disabled button cannot be seen without a screen.
- **Screen readers:** none was tried, as before. What GTK and Chromium hand to them was read, not what they say.
- **Input methods:** not with an open list of suggestions.
- **Wayland:** the popovers were tried on X11 only.
- **Code:** the example and the lines in the five languages were checked for their syntax where a tool was at hand, but there is nothing yet that they could run with.
- **Sizes of the slices** are estimates.
