# Five words for the API

A proposal to the owner, who has accepted it. Parts 1 and 2 are built ([ADR 0036](../adr/0036-what-a-signal-reads-is-its-input.md)), and so are 4 and 5 ([ADR 0037](../adr/0037-headings-and-names.md)).

## In short

The address book, six guides and [21 applications of language models](../acceptance-m4.md) have shown where the API is awkward. Of 17 findings, **five are worth a change**.

| | Proposal | Met | Break? |
|---|---|---|---|
| 1 | An error for a signal that would go stale | 3 of 21, a guide | yes, small |
| 2 | `selected`: the selected records as a signal | 3 of 21, address book | no |
| 3 | `keep_sorted`: a click on a header sorts | 21 of 21, address book, a guide | no |
| 4 | `style`: headings | one settings window | no |
| 5 | `names`: a Label names a control | 21 of 21, address book, two guides | no |

The task of the 21 asked for a sorted Table and a form, so 3 and 5 had to come up. 1 to 3 need no work on any platform, 4 and 5 some on each.

## What was weighed

**Better solved by the reference, a message or a small repair:**

- **Are there menus and dialogs for files?** Only the browser lacks them, and it has only Rust, where one can ask. The skill wrongly says that one cannot.
- **The focus in a new row** (address book, one guide). The guide shows the five lines. A word would have to say which control.
- **A line below a field that says what is wrong** (one guide). A Label does it. The guide should add an `accessible_description` for screen readers.
- **A handle of C++ without a node** (4 of 7). The reference now names `std::optional`. An empty handle would fail only at run time.
- **A key in C++ that is a number** (2 of 7). One sentence from the compiler instead of a page.
- **A `u32` for a ProgressBar in Rust** (one guide). A missing conversion.
- **Paths in UTF-8 in C++, a thread that ends with the window, two copies from two `get`** (once each). One sentence each.

**Not worth it:**

- **A List inside a record,** as the phone numbers of a person: only the address book has one.
- **Reading by which column a Table is sorted:** met once, and rarer still with proposal 3.
- **Errors and encodings of files:** each language has its own way.

## 1. An error for a signal that would go stale

A computed signal follows only its named inputs. If its function reads another state, it keeps an old value without a word. From the guide on checking an application, shortened:

```python
def pays(amount, people):
    # Read, but no input: a click on "tip"
    # changes nothing.
    tip = 1.1 if has_tip.get() else 1.0
    return f"{number(amount) * tip / number(people):.2f}"

share = amount.combine(people, pays)
```

**The proposal:** `get` in there is reported as an error, with the line of the signal: "this state is read but is no input: name it with `combine`". Right is what exists today:

```rust
let share = amount.combine(&people, each)
    .combine(&has_tip, with_tip);
```

```cpp
auto share = amount.combine(people, each)
                 .combine(has_tip, with_tip);
```

```python
share = amount.combine(people, each).combine(has_tip, with_tip)
```

```go
perHead := nativane.Combine(amount, people, each)
share := nativane.Combine(perHead, hasTip, withTip)
```

- **Stays impossible:** to notice a plain variable, or anything in C.
- **Costs:** the four bindings. **It is a break:** programs that do this would report errors. Reading records counts too, so it needs proposal 2. The guide needs another fault.
- **Elsewhere:** React has [a checker for this mistake](https://react.dev/reference/eslint-plugin-react-hooks/lints/exhaustive-deps). Following every read by itself was [decided against](../adr/0005-signals-order-in-core-values-in-host.md).

**I recommend it,** before a first release.

## 2. The selected records as a signal

A list on the left, details on the right: today that copies all records at each change, as in the address book:

```rust
let all = book.people.map(<[Person]>::to_vec);
let person = all.combine(&book.chosen, |all, chosen| {
    let found = all.iter()
        .find(|person| chosen.first() == Some(&person.key));
    found.cloned().unwrap_or_default()
});
```

**The proposal:** `selected` takes the signal of the chosen keys and gives the records.

```rust
let shown = people.selected(&chosen)
    .map(|found| found.first().cloned().unwrap_or_default());
```

```cpp
auto shown = people.selected(chosen).map(
    [](const std::vector<person>& found) {
        return found.empty() ? person{} : found.front();
    });
```

```python
shown = people.selected(chosen).map(
    lambda found: found[0] if found else None)
```

```go
shown := nativane.Map(people.Selected(chosen),
	func(found []Person) Person {
		if len(found) == 0 {
			return Person{}
		}
		return found[0]
	})
```

It is a list, as a Table can have several selected. A removed record is not in it.

- **Stays impossible:** changing a record through it. That is still `update`.
- **Costs:** one function in each binding. No break.
- **Elsewhere:** AppKit has [`selectedObjects`](https://developer.apple.com/documentation/appkit/nsarraycontroller/selectedobjects).

**I recommend it.**

## 3. A click on a header sorts, and the records stay sorted

All write this by hand, and 4 of the 21 got it wrong: new records at the end, or equal ones turned round. The guide on records does not even reverse the order:

```python
def sort_by(items, column, other, order):
    def sort():
        items.sort(key=order)
        column.sort(SortOrder.ASCENDING)
        other.sort(SortOrder.NONE)

    column.on_click(sort)

sort_by(items, by_name, by_count, lambda item: item.name)
sort_by(items, by_count, by_name, lambda item: item.count)
```

**The proposal,** one line for each column:

```rust
items.keep_sorted(by_name, |a, b| a.name.cmp(&b.name));
```

```cpp
items.keep_sorted(by_name, &item::name);
```

```python
items.keep_sorted(by_name, key=lambda item: item.name)
```

```go
items.KeepSorted(byName, func(a, b Item) int {
	return cmp.Compare(a.Name, b.Name)
})
```

The first column named sorts at the start. A click sorts by another, a second click reverses. The arrow moves along, equal records keep their order, and a new or changed one goes to its place.

- **Platforms:** all four report the click and show the arrow already.
- **Stays impossible:** two columns at once, and a List, which has no headers. `sort` and `insert` are errors for such records.
- **To know:** while somebody types a name in a form, its row moves. It stays selected.
- **Costs:** the four bindings, and the contract, which leaves sorting to the application. No break.
- **Elsewhere:** Qt [keeps rows sorted](https://doc.qt.io/qt-6/qsortfilterproxymodel.html#dynamicSortFilter-prop) in the same way, and so does GTK with [a model for it](https://docs.gtk.org/gtk4/class.ColumnView.html). [AppKit](https://developer.apple.com/documentation/appkit/nstableviewdatasource/tableview(_:sortdescriptorsdidchange:)) and [SwiftUI](https://developer.apple.com/documentation/swiftui/table) leave the sorting to the program.

**I recommend it:** it saves the most code.

## 4. Headings

Met only once, but nothing can stand in for it, neither for the look nor for screen readers. Today:

```rust
ui.label().text("Sound") // looks like any other text
```

**The proposal:** `style` with `body` (as today), `heading` for a section and `title` for a page. It sets the look and the role for screen readers.

```rust
ui.label().text("Sound").style(TextStyle::Heading)
```

```cpp
ui.label().text("Sound").style(nativane::text_style::heading)
```

```python
ui.label().text("Sound").style(TextStyle.HEADING)
```

```go
ui.Label().Text("Sound").Style(nativane.TextStyleHeading)
```

- **GTK4:** the classes [`heading` and `title-2`](https://github.com/GNOME/gtk/blob/4.14.0/gtk/theme/Default/_common.scss) of its theme, and its role for headings.
- **Windows:** Win32 has no such fonts. We take semibold, and for `title` the larger font of our Message, after [Microsoft's list](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography). Screen readers get the [heading level](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-automation-element-propids).
- **macOS:** the [system's fonts](https://developer.apple.com/documentation/appkit/nsfont/preferredfont(fortextstyle:options:)) `headline` and `title2`. The [role](https://developer.apple.com/documentation/appkit/nsaccessibility-swift.struct/role/headingrole) is public since macOS 26; before, only the look is certain.
- **Browser:** the look and the role of `h1` and `h2`.
- **Stays impossible:** fonts, sizes and colours of your own.
- **Costs:** one property, and work in each backend. No break.
- **Elsewhere:** SwiftUI has [a second word](https://developer.apple.com/documentation/swiftui/accessibilitytraits/isheader) for screen readers, easily forgotten. HTML's `h2` is both, as here.

**I recommend it.**

## 5. A Label names the control beside it

Today each field has its name twice. From the address book, shortened:

```rust
let city = ui.text_input().accessible_label("City");
grid.child(ui.label().text("City")).child(city)
```

**The proposal:**

```rust
grid.child(ui.label().text("City").names(city)).child(city)
```

```cpp
grid.child(ui.label().text("City").names(city)).child(city);
```

```python
grid.child(ui.label().text("City").names(city)).child(city)
```

```go
grid.Child(ui.Label().Text("City").Names(city)).Child(city)
```

The name follows the text of the Label. An `accessible_label` still wins.

- **GTK4:** the relation "labelled by", which [`mnemonic-widget`](https://docs.gtk.org/gtk4/property.Label.mnemonic-widget.html) sets too.
- **Windows:** the control gets the text as its name.
- **macOS:** [`setAccessibilityTitleUIElement`](https://developer.apple.com/documentation/appkit/nsaccessibilityprotocol/setaccessibilitytitleuielement(_:)).
- **Browser:** `aria-labelledby`, and [`label for`](https://html.spec.whatwg.org/multipage/forms.html#the-label-element) where it works, so there a click on the Label goes to the field.
- **Stays impossible:** underlined letters for the keyboard, and two Labels for one control.
- **Costs:** the most: core, C ABI, backends, inspection, bindings. No break.
- **Elsewhere:** Qt calls it [`setBuddy`](https://doc.qt.io/qt-6/qlabel.html#setBuddy). Taking the name from the cell before would guess, and may meet a hint.

**I recommend it, last:** it saves little, and none of the 21 forgot a name.

## The order

1. **1 and 2 together, before a first release.** The error is the only break, and needs `selected` as the right way.
2. **3,** in the same files of the bindings.
3. **4 and 5 together.** Both change the Label in every backend and need a screen reader to test. They can wait.

## Not tried

- Whether Windows takes the heading level for a plain text. If not, we answer for it ourselves, as for the Slider.
- Whether VoiceOver knows a heading before macOS 26.
- GTK4 fixes the role once a screen reader has seen it. A Label whose `style` changes then needs a new control.

## Questions to the owner

1. **Shall a computed signal report an error when it reads a state that is not its input, although that is a break?** I recommend yes.
2. **Shall records get `selected`, a signal of the selected ones?** I recommend yes.
3. **Shall records get `keep_sorted`, so that a click on a header sorts and new records go to their place?** I recommend yes.
4. **Shall a Label get `style` with `body`, `heading` and `title`, but no free choice of fonts?** I recommend yes.
5. **Shall a Label name the control beside it with `names`, built last?** I recommend yes.
