# Architecture

This document is the contract between the core, the backends, the bindings and the tools. If code and this document disagree, one of them is a bug: fix it, do not work around it. Terms are defined in [CONTEXT.md](../CONTEXT.md); the reasons behind the decisions are in [adr/](adr/).

## 1. Shape

```
application (Rust, Python, Go, C++, C#, TypeScript)
      │  generated binding
      ▼
  C ABI / wasm interface
      ▼
  nativane-core      tree · properties · turn loop · signals · layout · issues
      │  Backend trait: ops down, input events up
      ▼
  headless │ GTK4 │ web │ AppKit │ Win32
```

The objective is the same behaviour on every platform, not the same pixels.

| Crate | Holds | May depend on |
|---|---|---|
| `nativane-bindgen` | API spec model, validation, code generators | nothing of ours |
| `nativane-core` | everything portable, and the `Backend` trait | no OS, GUI or browser crate |
| `nativane-headless` | deterministic reference backend | core |
| `nativane-gtk`, `nativane-web`, `nativane-win32`, `nativane-appkit` | one platform each | core, that platform's crates |
| `nativane-inspect` | protocol types, request handling, transports, client | core (the client part: nothing of ours) |
| `nativane` | the Rust binding, picks the backend for the target | core, backends, inspect |
| `nativane-ffi` | the C ABI for all other languages (section 8), picks the backend for the target | core, backends |
| `nativane-conformance` | scenarios, run against each backend | `nativane`, inspect |
| `nativane-cli` | the `nativane` command | inspect (protocol client) |

`nativane-core` and `nativane-inspect` must build for `wasm32-unknown-unknown`.

## 2. API spec

`spec/nativane.toml` defines widget kinds, properties (type, default, doc), events (payload, doc), enums and capabilities. `cargo xtask gen` turns it into code. The generated enums are exhaustive on purpose, so that a new kind fails to compile in every backend until it is handled. Generated files are committed, carry a header naming the generator, and are never edited by hand. `cargo xtask gen --check` fails when they are out of date.

Value types: `bool`, `f64`, `string` (UTF-8), `strings` (a list of texts, [ADR 0021](adr/0021-lists-of-texts.md)), `bytes` (the content of a file, which no message, debug output or inspection shows, only its length), `shortcut` (a `string` that the core checks and stores in one form, see [Menus](#menus)), `node` (another node of the same application, or none; the property lists the `kinds` that it can be of, [ADR 0037](adr/0037-headings-and-names.md)), `length` (`auto` or a finite number of logical pixels, not negative), `insets` (four finite `f64`: top, right, bottom, left), and spec-defined enums. There are no string-typed enums and no free-form attributes. All numbers are finite, an `f64` or `insets` property may set a smallest value (`min`), one of `strings` may demand that its texts are all different and none is empty (`distinct`), an event that reports a user edit names the property it updates, whose new value it carries, and any other event may have a `payload`: a value with a name and a type that is no property, such as the `paths` of an OpenDialog.

Capabilities: `multiple_windows`, `screenshot`, `native_host`, `menus`, `file_dialogs`. What a program describes for one that the backend lacks is no error, so the same program runs on every platform, unless it needs a second window or a widget of the platform: a Menu is not shown, and a dialog for files counts as cancelled ([Menus](#menus), [Dialogs for files](#dialogs-for-files)). An application that has another way for its user asks first: `ui.application()` and then `backend_info().capabilities` in Rust, `nva_app_has` in C.

A capability and a value of an enum have a `code`, their number in the C ABI (section 8), which never changes once it was released.

A kind is marked `focusable` if its control can take the keyboard focus: Button, TextInput, TextArea, Checkbox, Toggle, Slider, Select, RadioGroup, Tabs, Table, List and NativeHost. A NativeHost passes it on to the widget it contains (section 6).

A kind with `only_in` can be only in the kinds that it names, and is never a root: a TableColumn in a Table, a Tab in Tabs, a Menu in a Window or a Menu, a MenuItem in a Menu. A kind with `takes` has no other children than those: a Table has TableColumns, Tabs have only Tab nodes, a Menu has MenuItems, Menus and Separators. Anything else is an error of the insertion.

A property is defined once, under one name, and the kinds that have it refer to it. So `width` and `height` are the same properties on a Window and on every other kind. A property or kind whose name a binding could not use for a method, because it is a keyword (`type`) or one of its fixed methods (`focus`, section 10), is refused.

A property may be `spelled` differently in the API than it is named in the spec ([ADR 0020](adr/0020-properties-spelled-differently.md)): the number of a Slider is named `number` and spelled `value`, next to the `value` of a TextInput, which is a string. Everything that an application or a client of the inspection sees says `value`, with the type of the kind; only the spec and the identifiers of the core say `number`. No kind has two properties with one spelling.

While a milestone is built, a kind may name the backends that do not have it yet: `unfinished = ["win32"]`. Such a backend leaves the place of the node empty, with the size that the layout gives it, and shows nothing of what is in it. The suites of section 9 leave the kind out there. The table `[context_menu]` names those that open no context menus yet in the same way. `cargo xtask finished` fails as long as there is one, and `scripts/check.sh core` runs it for `main`. On other branches that part only prints the kinds.

### First widget set

Every kind has the properties `id` ("", meaning none), `visible` (true), `accessible_label` (""), `accessible_description` (""). Every kind except Window, Dialog, Message, OpenDialog, SaveDialog and TableColumn also has `enabled` (true), and all of these but Tab, Menu and MenuItem the item properties of section 5.

| Kind | Children | Properties (default) | Events |
|---|---|---|---|
| Window | exactly one, and any number of Menus | `title` (""), `width`, `height` (initial content size, auto) | `close_requested`, `closed` |
| Dialog | exactly one | as Window | as Window |
| Message | none | `title` (""), `text` (""), `confirm` ("OK"), `reject` (""), `cancel` ("") | `confirm`, `reject`, `cancel` |
| OpenDialog | none | `title` (""), `extensions` (none: all files), `multiple` (false), `folder` (false) | `confirm` (payload `paths`, strings), `cancel` |
| SaveDialog | none | `title` (""), `extensions` (none: any), `file_name` ("") | `confirm` (payload `path`, string), `cancel` |
| Column, Row | any | `gap` (0), `padding` (0), `align` (start), `justify` (start) | |
| Grid | any | `columns` (1), `gap` (0), `padding` (0), `align` (start) | |
| ScrollView | one | `axis` (vertical; or horizontal) | |
| Tabs | Tab only | `value` ("") | `change(value: string)` |
| Tab | one | `text` (""), `key` ("") | |
| Label | none | `text` (""), `wrap` (true), `style` (body; or heading, title), `names` (none; or a node) | |
| Button | none | `text` (""), `primary` (false) | `click` |
| TextInput | none | `value` (""), `placeholder` ("") | `change(value: string)`, `submit` |
| TextArea | none | `value` (""), `wrap` (true) | `change(value: string)` |
| Checkbox | none | `text` (""), `checked` (false) | `change(checked: bool)` |
| Toggle | none | `text` (""), `checked` (false) | `change(checked: bool)` |
| Slider | none | `value` (0), `minimum` (0), `maximum` (100), `step` (1, at least 0) | `change(value: f64)` |
| ProgressBar | none | `value` (0), `maximum` (100), `indeterminate` (false) | |
| Image | none | `data` (none), `fit` (contain; or cover, fill) | |
| Select | none | `options` (none), `value` ("") | `change(value: string)` |
| RadioGroup | none | `options` (none), `value` ("") | `change(value: string)` |
| Table | TableColumn only | `selection` (none), `multiple` (false) | `change(selection: strings)`, `submit` |
| List | none of its own: the core puts the rows in | `row_height` (auto) | |
| TableColumn | none | `text` (""), `width` (auto), `grow` (0), `text_align` (start; or center, end), `sort` (none; or ascending, descending) | `click` |
| Separator | none | | |
| Menu | MenuItem, Menu, Separator | `text` ("") | |
| MenuItem | none | `text` (""), `checked` (false), `shortcut` (none), `role` (none; or about, settings, quit, undo, redo, cut, copy, paste, select_all) | `click` |
| NativeHost | none (hosts one platform widget) | | |

A Label is a text to read. Two of its properties say what it is for ([ADR 0037](adr/0037-headings-and-names.md)).

- **`style`** is `body`, `heading` for the heading of a section, or `title` for that of a page. It is the look and the role for screen readers in one: a title is a heading of level 1, a heading one of level 2. Each is measured with its own font.

  | | `heading` | `title` | Screen readers |
  |---|---|---|---|
  | GTK4 | the class `heading` of the theme | `title-2` | the role heading with its level |
  | Windows | the font for messages, semibold | the same, a third larger, as in a Message | a text with the heading level |
  | macOS | the text style `headline` of the system | `title2` | the role `AXHeading`, with the level as its value, as in a web page. AppKit has a constant for it since macOS 26; the role itself is older |
  | Web | bold, 1.5 times as large, as an `h2` | bold, twice as large, as an `h1` | the role heading with its level |

- **`names`** is the control beside the Label, or a container whose group it names: the text of the Label is then the name of that node for screen readers and for the inspection, and follows the text. If the Label has an `accessible_label`, that is the name, as it is what screen readers say of the Label. While the Label has neither, the node has the name that it would have without the Label.
  - **An `accessible_label` of the node wins,** and the name of the Label is back when that is empty again. A name from either wins over a `text` of the node itself.
  - **One Label names one node, and a node is named by one Label.** A second Label for it is an error, as is a node that has no place in a layout, a Label or a Separator. To name another node, set `names` again, or destroy the Label.
  - **It holds as long as both are alive,** wherever they are: also if the Label is hidden, detached or in another window of the application. When one is destroyed, the name is gone.
  - **It follows no signal,** as a node is no value that a signal could hold.
  - **A click on the Label** does what the platform does by itself, also when the control has an `accessible_label`: nothing with GTK4, on Windows and on macOS. In a browser it goes to a TextInput, TextArea, Select or Slider, and switches a Checkbox or Toggle, as `label for` does on every page. It does not press a Button there.

A TextArea is a text field with several lines, which scrolls by itself ([ADR 0027](adr/0027-text-with-several-lines.md)). What section 3 says of a TextInput in the rules 3 to 5 holds for it as well.

- **Line breaks.** `value` has `\n` alone between its lines. The core turns CR LF and CR into it, whoever writes them: the application, a paste, an input method or an action. A backend whose control wants others makes them itself.
- **Each `change` carries the whole text.** That is right for notes and letters. From about one megabyte on a key takes longer than a picture in a browser and on macOS, and with GTK4 and on Windows from about five; the editor for a large file belongs into a NativeHost.
- **Its size** by nature is as wide as a TextInput and as high as four lines with what the platform puts around them, whatever is in it. It does not grow with its content, and the layout makes it no smaller than that by itself, only `width`, `height` and the limits do. So it usually gets `grow` or a `height`. In a smaller frame the text is cut off at the edge and lies over nothing, in a browser down to the border and padding of the control (section 5); nothing of it is `text_clipped`, as the user can scroll.
- **`wrap`** breaks the lines at the width, and a word that is longer than that within. Without it each line stays one, and the text scrolls sideways. On Windows a change of it takes the undo away, as the control is made anew.
- **Keys.** Enter starts a new line and presses no primary button, also in a Dialog; Escape is for the Dialog. An Enter that is held down makes more lines, like any key that types. Tab and Shift+Tab leave the TextArea, so nobody can type a tab character, but a value may have some. All that move the caret or delete are the text's, also Page Up and Page Down at the ends of the text. On macOS these two, Home and End move no caret but scroll the text, as everywhere there. A browser on macOS then goes on with what is around the text.
- **The wheel** scrolls the text, and at its end it stays there. Where all of the text is in view, it scrolls what is around the TextArea.
- **When the application writes another value,** the text stays scrolled where it was, as far down as it still goes, and the caret follows rule 5. Where only lines above the view come or go, GTK4, Windows and macOS keep the lines that are in view, and a browser the distance from the top. The user can undo only what came after that value, as in a TextInput.
- **Disabled** it cannot be edited and takes no focus. Whether it can be scrolled and its text selected is up to the platform: a browser and macOS let the wheel scroll it, and GTK4 and Windows pass it over, so that the wheel is for the view around it. A text that is only to be read belongs into a Label in a ScrollView.
- **Screen readers** hear a field with several lines, its `accessible_label` and its text. It has no `placeholder`, as only one platform could show it. The menu of the platform for a text, with cut, copy and paste, is there as in a TextInput.

A Toggle is a switch that is on or off, for a setting that holds at once. Its text is at the left and the switch at the right end of its frame, as settings look everywhere, whatever the platform does; `natural` is what both need next to each other. The two are one node, with one frame, one focus and one name for a screen reader, and a click on the text switches too. In a frame that is too narrow for both, the switch keeps its place and the text is cut off before it, the way the platform cuts one: with an ellipsis on GTK4, at the edge elsewhere. The inspection then reports `text_clipped`.

A Select shows one of its `options` and lets the user choose another from a list ([ADR 0021](adr/0021-lists-of-texts.md)).

- **`value` is the text of the chosen option,** and `""` means that none is. Two equal options, or an empty one, are an error of `options`. An option is one line, like a value.
- **What the application sets, stays.** A value that is none of the options shows nothing, stays in the tree and causes no `change`; when the options have it again, it is shown again. So `options` and `value` may change in either order.
- **`change` comes once, when the user has chosen.** While the list is open, passing over options with the arrow keys or the pointer changes nothing. On GTK, Windows and macOS neither does leaving the list without a choice, with Escape for example. On the web the browser decides what is a choice, and each `change` event of the `<select>` is one, at once: Chromium on Linux and Windows takes the option passed last also when the list is left without a choice, or the control is disabled while it is open, as on every page. While the list is closed, the keys do what the platform does: where they choose the next option at once, that is a choice. Taking the option that is chosen already is no `change`.
- **If the application changes the options while the list is open,** or hides, disables or destroys the node, or moves it to another window, the list may close. The user chooses from what the list shows, and that choice stands, also if other options arrive before the application hears of it (section 3, "Fast typing").
- **`natural` is as wide as the longest option,** chosen or not, so that a choice does not move what is next to it, and one line high. The list is not part of the size. A Select that is narrower cuts the text off, and the inspection reports `text_clipped` if the longest option does not fit.

A RadioGroup shows all of its `options` one below the other, each with a radio button, and lets the user choose one of them. What a Select says of `value`, of the options and of what the application sets holds for it word for word.

- **`change` comes once for each choice of the user:** a click on an option or its text, Space on the one with the focus, or an arrow key that goes to another one. Choosing what is chosen already is none. A value that is none of the options, `""` also, shows none chosen.
- **The focus.** Tab goes to the chosen option, or to the first one if none is chosen, also from behind, and goes on out of the group, whichever option has the focus. The arrow keys choose the option that they go to. At the ends they do what the platform does: GTK4 stays there, Windows and a browser go around to the other end. macOS does nothing with the arrows in a group, so the AppKit backend moves the focus itself, around at the ends; as with a Checkbox, Tab reaches the buttons of macOS only with the setting "Keyboard navigation". `focus` gives the option that Tab goes to. While the focus is in the group, it follows what the application chooses. Where the application changes the options, it stays there, on the chosen one, or on the first; without options it is lost, a group without options takes none, and a Dialog passes over it when it gives its first focus. Enter presses the primary button.
- **Its size** by nature is as wide as the widest option and as high as all of them, with the distance between them that the platform has between radio buttons; without options it is nothing. In a frame that is wider or higher, the options stay at the top and each takes the whole width. In one that is narrower or lower, an option does what a Checkbox of the platform does: GTK4 keeps the size, so that the group sticks out, the web shows what does not fit beyond the frame, and Windows and macOS cut it off. The inspection reports `text_clipped`.
- **Two groups know nothing of each other,** also in one window.
- **Screen readers** hear the group with `accessible_label` as its name, and of each option its text, its place among them and whether it is chosen.
- **Inspection.** The options are no nodes. `set_value` chooses one through its button.

Tabs show one of several pages, each a Tab with one child, and a row of tabs with which the user chooses another ([ADR 0029](adr/0029-hidden-pages-of-tabs-are-laid-out.md)).

- **`value` names the page that is shown:** its `key`, or its `text` if it has none. Both are compared without line breaks. With an empty `value`, or one that no visible Tab has, the first visible page is shown and the value stays, and a Tab without a name, which has neither, can be shown only like this and not be chosen; when a Tab has that name again, it is shown again. So the Tabs and `value` may change in any order. A `key` is needed where the text changes, as in "Inbox (3)": without one, the page that is shown has another name then. Of several with one name only the first is ever shown.
- **`change` comes when the user has chosen another page,** with its name. What is shown already can be chosen without a `change`. The application may show a page that is disabled, the user cannot choose it, and nothing on it can be used.
- **All pages keep their nodes and their state:** texts, what is scrolled, and a caret as rule 5 of section 3 says it for a control without the focus. What is on a page that is not shown counts as hidden: it has no frame for the application and the inspection, no issue and no action, takes no focus and is not read aloud, and a primary button on it is not pressed. The Tab itself counts as visible, as its tab is there. A composition that runs ends as when the focus goes.
- **The focus** of a page that goes, because the user or the application has chosen another, is that of the Tabs from then on, also while a context menu has the keyboard. The Tabs keep it as long as they can take it, whichever page is shown, moves or goes, and it is at the tab of the page that is shown. A page that moves and is still shown keeps it. If the application hides, disables or destroys the Tab, or what has the focus, the focus is lost as everywhere (section 3). On GTK4 and the web a click on a tab gives it to the Tabs as well, wherever it was. Tab goes to the row of tabs, on to what is on the page that is shown, and then out; on macOS it stops at the row only with the setting "Keyboard navigation", as at a Button. Tabs without a visible page take no focus, and lose the one that they have.
- **Keys.** With the focus in the row of tabs, the left and the right arrow show the page beside, on GTK4 and the web around at the ends. Home and End show the first and the last page there. On GTK4 and Windows Ctrl with Page Up or Page Down shows the one beside, also from a control on the page and around at the ends, and on Windows Ctrl with Tab does the same, with Shift the other way. macOS has no key for that: Ctrl with Tab moves the focus there. No key and no click shows the user a page that is disabled; the arrows skip its tab. A control on the page keeps its keys, and a shortcut of the application comes before the keys that change the page from inside it. The wheel over the row of tabs changes no page.
- **Its size** is that of the largest page with the row of tabs, whichever is shown, so that nothing moves with a choice. By nature it is at least as wide as all tabs. Where it is narrower, no tab lies over a neighbour, and the platform decides what the user sees of them: GTK4 scrolls them with a button at each end, Windows with two at the right end, the web with the wheel or a finger, and macOS shortens their texts, down to about 24 points for each tab. Where even that has no room, macOS cuts the row off and shifts it: the wheel or a swipe over the row shifts it as in a browser, so the mouse reaches every tab, as do the arrows. The tab of the page that is shown is in view after a choice and after each change of the tabs or the size; until then the user may scroll it away.
- **A Table or a List** on a page that was never shown asks for no records and builds no row.
- **Screen readers** hear a list of tabs with the `accessible_label` of the Tabs as its name, and of each tab its name, its place among those that are visible and their number, and which one is chosen. The name is the `accessible_label` of the Tab, or its `text`, and the page has the same one.
- **Inspection.** `set_value` with the name of a page that the user could choose. Only the Tab that is shown has a frame, the area of its page. A Tab without a name for screen readers is reported, whichever page is shown, as its tab is on the screen.

A Table shows the texts of many records as rows, below the headers of its columns, which are its TableColumns. The records stay with the application ([ADR 0022](adr/0022-records-change-in-place.md), section 4), whose function makes the texts of one: the n-th text is that of the n-th column, also of one that is not visible; there is one for each. In Rust one that is missing at the end is empty, and one too many is left out; in the other languages, as in the C ABI, another number is an error of that function, and the rows stay empty. A text is on one line, with a space for each line break, and is cut off where its column ends, with an ellipsis on GTK4, macOS and the web. The web shows only the first 2,000 characters of a text, also of the text of a header. All rows are equally high, whatever their texts are.

- **The selection is a list of keys,** also without `multiple`, where it has one or none. It stays when records are sorted or changed. A key that no record has shows nothing and stays in the value, and the record is shown as selected again when it comes back. Without `multiple` only the first of the selected records, in the order of the rows, is shown, and the value stays. What the application sets causes no `change`.
- **`change` comes when the user has selected other rows,** with the keys of all that are selected now, in the order of the rows; a key that no record had goes with that. What the user selected is read as the user saw it, so a click that waits while the records change means the record that was there. As after any edit, what the application does not take over into a bound signal is undone.
- **`submit`** is Enter, or a double click on a row, which is selected first if it was not. With nothing selected there is none. Enter that is held is one `submit`.
- **The pointer and the other keys** do what they do in the lists of the platform. On GTK4 the arrows and Page Up and Down select the row that they go to, Tab leaves the Table, and the wheel over a Table that can scroll never scrolls the ScrollView around it, also not at the end of the rows. The same holds on macOS, but there Page Up and Down, Home and End scroll and select nothing. On the web the keys and the pointer do the same as on GTK4: Shift extends the selection from where it began, Ctrl or Cmd adds a row or takes it out, and with an arrow goes to a row without selecting it, which Space then does. The first arrow selects the row that the focus came to. Shift begins at the first selected row where the user has chosen none, or where the record at which it began may be elsewhere now, and the keys go after a selected record that has moved. The focus is that of the Table, and `aria-activedescendant` names the row; the headers are for the pointer and screen readers alone.
- **What sorting means is the application's,** which alone knows that 9 kB is less than 10 MB. A header reacts to the user if its `click` is heard, any other does not, and `sort` only shows the arrow. No property says by which column the rows are sorted. Either the application sorts its records in that handler, or it gives them an order with which the binding does it ([Sorted records](#sorted-records)).
- **Columns** are side by side in their order, each 120 pixels wide where `width` says nothing else; what is left of the width of the Table is shared by `grow`. They do not give way: the columns of a Table that is too narrow are reached by scrolling sideways. `text_align` says where the texts of a column are. The user may drag the width of a column, and the application does not learn of that. On GTK4, macOS and the web the edge that is dragged is the right one, which every column has, on GTK4 not the last. The columns before it keep the width that they have then, and those after it share what is left. A double click on the edge, or another `width` or `grow` from the application, gives the column its own width back.
- **Its size** by nature is ten rows and the header high and as wide as its visible columns, and a bar that takes room comes on top on GTK4, on Windows and macOS with more than ten records, and on the web where there is one. On Windows, rows that lie further down than 2,147,483,647 physical pixels cannot be reached: at a scale of 200% those after about 60 million, at 100% none. On macOS the last of 100,000,000 records, which is what a Table takes, can be scrolled to and selected with the mouse and the keys; how the screen draws rows that far down has not been seen. It can be made smaller in both directions, and then scrolls.
- **The position** is kept by number when the records change: with a record that comes in above the view, the one before the first row in view takes its place. `scroll_to` brings the row of a key into view, no further than needed.
- **On the web** only the rows in view and some around them are elements. A browser limits how high an element can be, so with more than about 285,000 records the scroll bar stands for a place among all rows, while the wheel, a finger and the keys still move by as much as with few. All 100,000,000 can be reached.

A List shows many records as rows of controls, each a node that a function of the application builds for one record ([ADR 0025](adr/0025-rows-of-nodes-are-built-in-a-turn.md), and section 3, "Rows"). It scrolls like a vertical ScrollView, and all rows are equally high. Nothing in it can be selected; a row has buttons instead.

- **The List itself takes the focus,** also when all rows are in view, and comes before what is in its rows in the order of Tab. While it has the focus, the arrows up and down, Page Up and Down, Home and End scroll it, by the steps that the platform has for a ScrollView, and Home and End go to the first and the last of all rows. In a control in a row, the keys are those of the control.
- **Tab passes only through the rows in view,** also those of which only a part is, and then leaves the List: nobody has to pass 100,000 rows, and what the core has built around the view or kept is no place to go to. Shift+Tab from behind enters at the last control in view, and from the first control in view it goes to the List itself. If the row with the focus is out of view, Tab goes on in this row, which so comes back into view, and from its last control to the next one in view, or out. Reaching a control brings it into view, like everywhere, but no more of it than its row shows: what is cut off stays so, or the next row would come into view with it, and Tab would go on through all rows. In a browser the rows out of view are `inert`, but for the one with the focus. So a screen reader, too, finds those in view, each with its place among all.
- **For screen readers** it is a list, and each row an item of it that says its place and the number of all rows, "500 of 100,000", counted from 1, on each platform as far as that can say it. In a row are the controls with their own roles. With the web these are `role="list"`, and around each row an element with `role="listitem"`, `aria-posinset` and `aria-setsize`; GTK4 has the same roles and relations, and on Windows the window around a row says the same to UI Automation. On macOS it is a table that calls itself a list, as only the rows of a table say their place there. That element belongs to the backend: neither the tree nor the inspection has it.
- **The position** is kept by number when the records change, as in a Table, and `scroll_to` brings the row of a key into view, no further than needed.

A Separator is a line across its container, between what comes before it and after it: upright in a Row and lying elsewhere. It has no property for its direction and takes no focus. Its thickness is that of the platform, and so is its natural size in both directions; `align_self` `auto` means `stretch` for it (section 5), or the line would have no length. A frame that is thicker than the line, such as that of one with a `width` in a Row, has one line of that thickness in its middle, which runs as its container says.

A Slider is a handle on a line, which the user moves to choose a number. `change` comes for each move while the user drags, not only when they let go. The application may correct the value during a drag. A drag ends when the Slider is disabled, hidden or destroyed, and the value stays as it was then.

- **Which numbers it allows.** `minimum + k × step` for whole `k` up to `maximum`, and `maximum` itself. A number that is made from a step is rounded to as many decimal places as `minimum` and `step` have, written as short as can be, so the third step of 0.1 is 0.3 and not 0.30000000000000004, on every platform. With `step` 0 it allows every number between the limits. With a `step` above the range only the limits are left, and with a `maximum` that is not above `minimum` only `minimum`. Limits that are further apart than the largest number are allowed, too.
- **What it shows** is the allowed number that is nearest to `value`, the higher one of two that are equally near. A `value` that is not allowed is no error: the tree keeps it, and no `change` is sent, also when `value`, a limit or `step` changes. `change` is sent when the user moves what is shown.
- **Keys,** on all platforms: an arrow moves to the next allowed number (up and right go up), Page Up and Page Down by a tenth of the range and at least one step, Home and End to the limits. With `step` 0 an arrow moves by a hundredth of the range. Where the steps are finer than the numbers of an `f64` are there, it moves to the next of those.

A ProgressBar shows how far something is: the part `value` / `maximum` of its bar is filled, at most all of it and at least none, and none with a `maximum` of 0 or less. With `indeterminate` it shows that something goes on, in the way of the platform, and ignores `value`. It takes no focus, and `enabled` need not change how it looks. An indeterminate bar that moves does not keep the application from being settled (section 7). What moves it stops when the bar is hidden or gone, and when the application ends.

An Image shows the picture in a file whose bytes the application gives as `data`, PNG or JPEG ([ADR 0030](adr/0030-pictures-from-files.md)). It takes no focus, and `enabled` need not change how it looks.

- **The bytes are copied once,** before the call returns. The tree, the batch and the backend share that copy.
- **Its size** by nature is that of the picture: one pixel of the file is one logical pixel, whatever resolution the file names. With another width, from `width`, `grow`, `stretch` or a limit, the height follows from the proportions. With only a `height` the width stays, as no width depends on a height. For a screen with scale 2, an application gives a file with twice the pixels and the `width` that it shall have. The core knows the size from the header of the file, before anything is decoded. The smallest width `auto` is that of the picture as well, so a large one gives way to its window only with a `width`, such as 0 with `grow` in a Row.
- **`fit`** says how the picture lies in a frame of other proportions: `contain` shows all of it, `cover` fills the frame and cuts off what sticks out, both in the middle, and `fill` stretches it. Nothing is drawn beside the frame, and what the picture leaves free or transparent shows what is behind.
- **The orientation** in the EXIF data of a JPEG counts, for the size too. That of a PNG is not looked at. In damaged data only the field itself has to be good, as for a browser. Colour profiles and animations are up to the platform; Windows ignores the profile.
- **What is no picture** shows nothing and has no size by nature, so it takes what `width` and `height` give. That is every file that is neither PNG nor JPEG, one with a damaged header, one that claims more than 32,767 pixels on a side or 100,000,000 in all, one that the platform cannot decode, and one for whose picture there is no memory. The inspection reports `broken_image`; the call cannot fail. Its message says if memory was missing, where the platform tells it: Windows, macOS and GTK4 do as far as they know it, a browser does not. Such a file is tried again when an Image gets it after none has had it. A file that is cut off or damaged after its header may show the part that is there or nothing, as the platform does it, and only the latter is `broken_image`. An Image without `data` is nothing too, and no issue.
- **Decoding** happens in the turn up to 300,000 pixels, and beside the thread of the interface above that; a browser does it when it likes to. Until then the Image has its size and shows nothing, not the picture before either, and its root is not current. Windows and macOS decode two such pictures at a time, GTK4 several on its pool of threads. All three leave out one that no Image shows any more when its turn comes, such as that of a row of a List that was scrolled past.
- **Memory.** One decoded picture stays, with at most four bytes for each pixel, so 400 MB at most; 16 bits a channel become 8. Decoding takes more for a moment: macOS needs eight bytes a pixel for every picture, so 800 MB, and GTK4 and Windows as much at most to turn one; one with 16 bits a channel takes up to twelve bytes a pixel, so 1.2 GB. A browser decides this itself. The limit holds for each picture: nothing limits how many there are at once. Images with the same bytes share them, and they are given back with the last one. What is drawn on the screen has its own memory.
- **Drawing** happens on the thread of the interface. On Windows a picture of 48,000,000 pixels is scaled for its frame in 25 to 80 ms, and what comes of that is kept, so only a new size costs it again. That does not hold where more than 9,437,184 pixels of the scaled picture lie in the frame, more than a screen of 4096 by 2304 has: then nothing is kept, and each drawing scales what it has to draw again, unless the picture is as large as in its file. On macOS the first drawing of a picture holds up the interface for about 40 ms with 12,000,000 pixels and 150 to 175 ms with 48,000,000; drawing it again at that size takes less than a millisecond. GTK gives the picture to the graphics card when it is drawn first. Without one it copies the whole of it each time that a part of the Image is drawn, which takes 200 to 500 ms for 64,000,000 pixels: an application that shows such photos gives smaller ones.
- **Screen readers** hear a picture with its `accessible_label`. Without one it is decoration, which they pass over; that is no issue.

A Slider and a ProgressBar are 160 pixels wide where nothing else says so, and as high as the platform makes them. In a frame that is higher, the control is in its middle.

The wheel never changes the value of a control, of any kind, also not of one that has the focus. Over a control it scrolls the ScrollView around it, and without one it does nothing. Only what scrolls itself gets it first: a TextArea, a Table and a List. Else the user would change a setting by scrolling past it. Only what an application puts into a NativeHost gets the wheel first (section 6).

A Dialog is a small window over another one, its owner, which the user cannot operate meanwhile. The method `open(window)` shows it; section 3, "Windows with an owner", says what holds. On macOS and the web it has no title bar: its `title` is a line above its child, which is no part of its size, its frame or its picture.

**A Message** is a question over a window, or something to tell, in the form that the platform has for it, with up to three buttons and an event for each. `open(window)` shows it, and what holds for an open Dialog holds for it; section 3, "Windows with an owner", says where it differs.

- `reject` and `cancel` are there if they have a text. The button that confirms always is, and an empty text for it is "OK": a question without a button could not be answered, and the platforms would add one of their own. A button has one line, so CR and LF go from its text.
- **It is answered once.** The handler of the first answer runs, and then the Message is destroyed, with or without a handler. Every later click or key does nothing. The handler may open the next one over the same window, close that, or quit.
- **Enter confirms,** and presses another button that has the focus. **Escape,** and a close button if the platform gives it one, cancels if there is `cancel`; it does the same as the only button, and nothing with `confirm` and `reject` alone, as the user has to choose. The core decides this, so the backend only reports the keys.
- An Enter, a Space or an Escape that was held down before counts as nothing: see "A key that is held down counts once".
- Which button has the focus at first, their order and their look are the platform's. On the web, which has none, the one that confirms is the last, has the colour and gets the focus.
- Texts are shown as they are, with the line breaks of `text`, and nothing in them is markup or the letter of a shortcut. A property that changes shows at once.
- There is no call that waits for the answer: it would stop the interface, and a browser has none.

See also [Dialogs for files](#dialogs-for-files).

**The primary button.** `primary` marks the Button that Enter presses in its Window or Dialog, and gives it the colour that the platform has for such a button; macOS shows that only in the window that has the keyboard. The rule is the same on all platforms, also where the platform's own differs:

- The control with the focus comes first. A Button with the focus presses itself, primary or not. A TextInput with a handler for `submit` calls that, and nothing else. So does a Table, while something is selected in it. A TextArea starts a new line. An input method, a list that is open and the widget in a NativeHost keep the key.
- In every other case Enter presses the primary button: with the focus on a TextInput without that handler, on a Table without it or with nothing selected, on a Checkbox, Toggle, Slider or RadioGroup, on a Select whose list is closed, or on nothing.
- Of several, it is the first in the order of the tree that is not hidden. If that one is disabled, nothing happens, and no other is pressed instead. One that is scrolled out of view is pressed where it is. All of them have the colour.
- **A key that is held down counts once.** An Enter or a Space that repeats never presses a Button, neither the one with the focus nor, for Enter, the primary one, and an Enter that repeats submits no TextInput and no Table, also where it was pressed before that had the focus. So Enter on "Delete…" does not also press "Delete" in the Dialog that it opens, which gets the focus while the key is still down, and neither does a Space.
- **A double click stays in its window.** Its second click, or a later one, presses no Button and answers no Message in another Window, Dialog or Message than the one that the first fell in. The first may have opened that, or answered a Message and uncovered it, so the user has not seen what is under the pointer. A pointer that has moved on in between, and a key, make the next click a first one.
- A double click on a row is no Enter: without a handler for `submit` it does nothing more than select.
- A button in another window is never meant, also not in the owner of a Dialog.
- Where a Dialog comes up, the first focus does not defeat the primary button: see "Focus" in section 3.

The core finds the button. The backend reports `Submit` for a TextInput, as always, and `Enter` for the root where no control takes the key. With the focus in a Table it reports `Enter` for that, whatever is selected and whoever listens, as the core knows both, and `Submit` only for a double click. It does not use the default button of the platform.

Window behaviour, which also holds for a Dialog: with no `close_requested` handler the window closes. With one it stays open, and the handler decides by calling close. Events never carry a return value. The application ends when its last window closes.

### Menus

The Menus of a Window are its menu bar, in their order among its children ([ADR 0026](adr/0026-menus-belong-to-a-window.md)). They can be added before or after the content, which is still at most one child. A Menu in a Menu opens beside its entry. A Menu, also what is in it, has no frame and takes no part in the layout.

- **The bar belongs to the window, not to the content.** `width` and `height` of the Window, its smallest size, the frames and `resize` are about the content without the bar. When a bar comes or goes while the window is open, or gets another height, as with another font of the desktop, the content keeps its size and the window changes, as far as the platform lets it. There is a bar while a Menu of the Window is visible. A platform may keep the window at least as wide as its bar. On macOS the bar is that of the screen, and shows the Menus of the Window in front.
- **The focus stays with the content.** What had it before a menu was opened has it again when the menu closes, and the editing roles act on it meanwhile. It counts as the control with the focus all the time, for `observe` too, so its row in a List stays. A pointer that only crosses the bar takes nothing from it: GTK 4.14 to 4.16 would give the bar the focus by themselves.
- **An item is chosen** with the pointer, the keys of the platform or its shortcut, and `click` comes once. An item without a handler does nothing. What is disabled, itself or with a Menu around it, hidden, or in a window behind a Dialog or a Message, does nothing either. On macOS, where the bar stays when a Dialog is in front, its editing roles go on for the text field in the Dialog.
- **Texts are shown as they are:** no letter is underlined, a `_` or `&` is itself, and a line break is a space.
- **`checked`** shows a mark while it is true. Only the application sets it: `click` tells that the item was chosen, and changes nothing by itself. It has no effect together with a `role`.
- **A Separator** in a Menu divides its items. One that has nothing before or after it, or follows another one, looks as the platform has it: GTK4 shows none there. One that is left at an edge, or behind another one, because macOS has moved an item with a role elsewhere is not shown. Its item properties and `enabled` have no effect in a Menu.
- **Changes show at once,** also in a Menu that is open. The platform may close it then.

**Roles.** An item with a `role` has the text and the shortcut that the platform has for it, and one that the application sets takes their place.

- `about` and `settings` are for the application to handle, like any item. On macOS they have their place in the menu of the application, and so has `quit`. If several items have one of these three, the first in the order of the tree is there.
- `quit` asks each Window of the application to close, in the order of their creation, as its close button does: with `close_requested` the handler decides. So the application goes on if one stays.
- `undo`, `redo`, `cut`, `copy`, `paste` and `select_all` do that in the control with the focus, and are disabled where the platform knows that they can do nothing. What they change comes as `change` of that control. `redo` is always disabled on Windows, whose text field takes back one edit and repeats none.
- `quit` and these six do their work and nothing else: a handler for `click` is not called.

**The editing keys always work** in the text field with the focus, such as Ctrl+C and Ctrl+Z (Command on macOS), whatever the bar has: also if there is no item for them, or it is disabled or hidden, and in a Dialog. The platforms do that by themselves except macOS, where these keys work through the menu alone. The backend sends them to the field there when no item takes them.

**A shortcut** is a text: `Ctrl`, `Alt` and `Shift` and then a key, with `+` in between. `Ctrl` is Command on macOS, and `Alt` is Option; the Control key of a Mac cannot be used. The key is a letter from A to Z, a digit, `Plus`, `Minus`, `F1` to `F12`, `Delete` (on macOS both keys of that name), `Enter`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PageUp` or `PageDown`. The case, and the order of the modifiers, do not matter; the node has it in one form, `Ctrl+Alt+Shift+S`. `""` is none. These are errors of the value:

- an unknown name, a modifier twice, none or two keys, a space;
- a letter, a digit, `Plus` or `Minus` without `Ctrl`; `Enter`, an arrow, `Home`, `End`, `PageUp` or `PageDown` without `Ctrl` or `Alt`. These keys belong to typing and to the controls;
- `Plus` or `Minus` with `Shift`, which only some keyboards need for them;
- what a role or a text field has: `Ctrl` with A, C, V, X, Y, Z, Q or a comma, and `Ctrl+Shift` with A or Z;
- what platforms have for menus and windows: `F10`, `Shift+F10`, `Alt+F4`.

**When it works.** In the window with the keyboard, whatever has the focus in it, and whether its Menu is open or not:

- **The control with the focus comes first,** with the same keys on all platforms and whatever else is held with them: a TextInput keeps `Delete`, the arrows, `Home` and `End`, and a TextArea `PageUp` and `PageDown` too. A Table, a List, a ScrollView, a Slider and a Select keep the arrows, `Home`, `End`, `PageUp` and `PageDown` unless `Alt` is held, a List and a ScrollView only where they have the focus themselves and not a control in them, and a Select also keeps `Alt` with `Up` and `Down`, which open its list on Windows. A RadioGroup keeps the arrows unless `Alt` is held. A NativeHost keeps all of these and `Enter`, and its widget gets every other key first where the platform allows that. So `Delete` deletes a character while the user types in a TextInput or a TextArea, and a record while a Table has the focus.
- An input method that composes keeps its keys. On macOS a shortcut with Command does nothing meanwhile, as an input method can take the letter for a part of what is composed. What types a character in a TextInput or a TextArea does that, such as AltGr and a letter on Windows, which is `Ctrl` and `Alt` there.
- **A key that is held down counts once.** That holds for a shortcut, and for an Enter or a Space on an entry of an open menu: it chooses no second time, and nothing in the menu that it has opened.
- **The letter counts, not the place of the key,** as the platform finds it for the layout of the keyboard: `Ctrl+W` is the key with the W, also on a French one. Where a digit needs Shift, so does the shortcut, as it does elsewhere on that platform. `Plus` never asks for it: `Ctrl+Plus` is also chosen with the key that types `=` without Shift on a US keyboard. The number pad counts like the other keys.
- Of several items with the same one, the first in the order of the tree that can be operated is chosen. The inspection reports `duplicate_shortcut`.
- What the system takes for itself never arrives.

**Context menus.** `context_menu(menu)` gives a node a Menu that opens at the node itself. Every kind that takes part in a layout has it, a container too; a Window, a Dialog, a Message, a TableColumn, a Tab, a Menu and a MenuItem have none, so a menu for a whole window belongs to its content.

- **Belonging.** The Menu is no child of the node: it is not among its children, has no `parent` and takes no place. It is destroyed with the node, and when another one takes its place; `remove_context_menu` destroys it too, and `detach` of the Menu keeps it. A Menu that has a parent or belongs to another node is refused, and so is the context menu of a node as a child. It needs no `text`.
- **Opening.** The user asks for it with the right button, with Ctrl and a click on macOS, with the menu key or `Shift+F10` for the control with the focus on Windows and Linux, and with a long press where the platform has that. The Menu of the innermost node there opens. A node that is disabled, itself or by what is around it, is passed over, and so is a Menu that is hidden, disabled or without a visible entry: then that of the node around it opens, or none.
- **In a Table** a right click on a row that is not selected selects it alone, and the menu opens after the `change` and what its handler does. One on a selected row keeps the selection, and so does one beside the rows or on a header. On a scroll bar it does what it does elsewhere on the platform. Where no menu opens, the click does what the platform does with it. A List selects nothing: its rows are nodes, whose own menus open before that of the List.
- **A TextInput or a TextArea** has the menu of the platform for its text. With a context menu of its own it shows that instead, and gets the focus first, so that the editing roles act on it. The menu of a node around it does not open there, also not at its edge or on its scroll bars. On Windows no menu at all opens at its edge. A right click gives the focus to no other control but a Table.
- **The widget in a NativeHost** gets the click and the key first. The menu opens if it does nothing with them.
- **What the bar and its items do** holds here too: the focus, held keys, roles, disabled and hidden items, changes while it is open. `about`, `settings` and `quit` stay in it on macOS. It closes when its node is destroyed, hidden or taken away.
- **A shortcut** in it is shown and chooses nothing, whether the menu is open or closed. An item of the bar with the same one does that.

**Without the capability `menus`,** as on the web, all of it can be described and is not shown: there is no error, no shortcut works, and an action on an item is `unsupported`. An application that needs another way for its user asks for the capability: `ui.application()` and then `backend_info().capabilities` in Rust, `nva_app_has` in C.

### Dialogs for files

An OpenDialog lets the user choose files or folders that there are, and a SaveDialog a place and a name for a file ([ADR 0028](adr/0028-dialogs-for-files.md)). They give paths and touch no file. `open(window)` shows them, and what holds for a Message holds for them, except where this says otherwise. **The dialogs are those of the platform:** how they look, what the keys do in them and what a double click does is the platform's, not what this document says of windows and Messages.

- **Answered once.** `confirm` carries the full paths of what was chosen, at least one, and for a SaveDialog the one path. `cancel` comes for everything else that ends the dialog on the user's side. The node is destroyed after the handler. The application takes it back with `destroy`; there is no `close`.
- **`title`** says what the file is for. Without one the platform has its own words. The panels of macOS have no title bar, so it is a line in them.
- **`extensions`** says which files are offered: what comes after the last dot of a name, without the dot, in either case of the letters. The core refuses an empty text and signs that mean something in a filter or a path, such as `.`, `*`, `;` and `/`. Without any extension all files are offered. With some, there is no entry "All files" on any platform, as an application that takes all files names none.
- **`folder` and `multiple`** can be combined on every platform. With `folder` only folders can be chosen, and `extensions` has no meaning.
- **`file_name`** is a name alone: the core refuses `/` and `\`, and takes line breaks out. The folder in which a dialog begins is the platform's decision, which remembers the last one.
- **A SaveDialog asks before it replaces a file,** as each platform does by itself, so the application does not ask again. Whether the file can be written shows only when that is done. If the user types a name without an extension, Windows and macOS add the first of `extensions`, and then ask. GTK does not, and the backend does not either: the platform has asked about the name that was typed, and another one may exist already. An extension that the user types stays, also if it is none of `extensions`. Windows takes only one for it that some program has registered, so there `v1.2` becomes `v1.2.txt`.
- **A path is a text.** A name on Linux that is no UTF-8, one on Windows that is no UTF-16, and a place without a path, such as a phone or a server that a desktop shows, cannot be returned, and one of several is enough for that. The dialog of Windows does not take a place without a path, and stays open. Otherwise a Message over the owner names what cannot be used, the dialog counts as cancelled, and the handler for errors hears of it. The Message is one of the library, in English, and comes after the handler of `cancel`. Shares of a network on Windows are paths (`\\server\share\file`), and so are those that Linux and macOS have mounted. A path on Windows has the long names of its folders and file. One of 260 units of UTF-16 or more, which does not fit into `MAX_PATH` with its zero, comes with `\\?\` before it (`\\?\UNC\server\share\…` for a share), a shorter one without: a program opens such a path without the prefix only if its manifest says that it is aware of long paths and the registry has `LongPathsEnabled`, which Windows does not set by itself, so that `open` of Python or `std::ofstream` would fail for the file that the user has just chosen. The dialog of Windows itself gives short names there, such as `NATIVA~1`, in every form that it has for a name, so the backend asks Windows for the long ones. Where Windows does not tell them, as it may not in a folder that the user may not read, the path stays as the dialog has given it.
- **If the platform cannot show its dialog,** it counts as cancelled, and the handler for errors hears why, where the platform tells it: a portal on Linux that fails looks to GTK like a user who cancels.
- **What changes while it is open** has no effect: the dialog has the properties with which it came up. `visible` and hiding the owner do: the dialog goes from the screen without an answer, and comes up anew when it is shown again. With something in front of its window by then, it comes up behind that, or once that is gone. On macOS it also comes up anew when a Dialog behind it goes, as a panel cannot get another place.
- **An answer always counts,** also if something was opened in front of the dialog meanwhile, as the platform has closed it by then. Only one for a window that is closing comes too late.
- **Everything goes on** while it is open: turns, posted work, other Windows and the dialogs over them, each of which can be answered first. Only its owner is blocked, by the backend itself where the platform does not see to it. On Windows, the other windows get their input late while the dialog does not answer, for example as it waits for a server. `quit`, a window that closes and `destroy` take it away without an answer.

**Without the capability `file_dialogs`,** as on the web, where a page never learns a path, `open` is no error: `cancel` runs in the same or the next turn, and nothing was shown.

### The clipboard

An application copies a text with `ui.copy_text(text)`, for a button "Copy link", and reads the one that is there with `ui.paste_text(handler)` ([ADR 0031](adr/0031-clipboard-for-texts.md)). Text controls copy and paste by themselves, and the items of a Menu with an editing role do it for them; none of that goes through these two.

- **When.** Both may be called wherever a state may be set: while the interface is built, in a handler and in posted work. The platform gets the call in the current or next turn. What only computes is refused, as with a state (section 4).
- **`paste_text` answers once and later:** the handler runs exactly once, in a later turn, and never inside the call, also on a platform that answers at once. It has 8 ms with the posted work (section 3). An answer may take as long as the user needs to say whether the application may read. If the application ends before it, the handler is dropped without having run.
- **An empty text** is the answer if there is no text on the clipboard, if it has something else, if the user or the platform refuses, or if another program keeps the clipboard or does not give its text. If the platform says that it has failed and why, the turn has an error as well, so the handler for errors hears of it. So it does if a text could not be copied, as nothing else tells that. No error, message or log has anything of what is on the clipboard.
- **Order.** A `paste_text` gets what a `copy_text` before it has put there. A `copy_text` that follows it may be carried out before the answer or have to wait for it, as the platform is, so that may be the text from before or after it.
- **What a text is.** Line breaks are `\n` for the application, whatever another program has put there; what it copies may have others, which become `\n`. Other programs find those of the platform, CR LF on Windows. A NUL is left out both ways, and on Windows a text ends there, as for every program. Half a pair of UTF-16, which is no character, is U+FFFD. An empty text takes the place of what was there. There is no limit of the size but memory, except on X11: GDK hands other programs no text of more than about 16 MB.
- **What GTK copies itself on X11.** GTK 4.18 hangs as another program reads 256 KB or more of what it has copied itself. A TextArea and a TextInput therefore offer their text as `copy_text` does, for Ctrl+C, Ctrl+X and the items Copy and Cut, and a TextArea also for the middle button. Still GTK's, and with this fault: selected text that is dragged out of one of them, what is only selected in a TextInput, which the middle button pastes and for which GTK has no way in, and what a widget in a NativeHost or a dialog for files copies.
- **On Wayland** a compositor takes a copy only shortly after input in a window of the application, ignoring it silently otherwise, and shows the clipboard only to the client with the keyboard focus, so that a paste without the focus gets an empty text.
- **On the web** a page has a clipboard only if it comes from `https` or `localhost`, and only for a moment after a click or a key. The browser may ask, or show a button "Paste". Otherwise it refuses, with an error that names the reason.
- **After the end** a text stays on Windows, on macOS and on the web, also if it was copied right before that. On Linux the program that has copied it gives it to others, so it is gone, unless the desktop has a clipboard manager, which most have.
- **The inspection** neither shows nor sets the clipboard, as it may hold a password that has nothing to do with the application. An agent sees what the application makes of a text that it pastes.

## 3. Core and backend

The core owns the tree and every property value. A backend is a mirror: it never decides state, and nothing reads state back from a platform control except through an input event. `observe` and `capture` look at the control for inspection and platform layout only.

```rust
pub trait Backend {
    fn info(&self) -> BackendInfo;                 // name, capabilities, layout mode
    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync>;
    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError>;
    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size;
    fn insets(&self, node: NodeId) -> Insets;      // what a container keeps for itself, section 5
    fn observe(&self, node: NodeId) -> Option<Observed>;
    fn has_focus(&self, node: NodeId) -> bool;     // the same as `observe` says, unless the backend is quicker
    fn is_current(&self, root: NodeId) -> bool;    // whether the platform shows the last batch
    fn decode_error(&self, node: NodeId) -> Option<ImageFileError>;  // of an Image: why there is no picture although the header is fine
    fn request_drawing(&mut self, root: NodeId);   // calls InputSink::drawn when it does
    fn content_type(&self, node: NodeId) -> Option<String>; // of a NativeHost, section 6
    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError>;
    fn copy_text(&mut self, request: CopyRequest); // its text; `fail` says why the platform refuses
    fn paste_text(&mut self, request: PasteRequest); // `answer` or `fail`, on any thread and at any time
    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError>;
}

pub enum Op {
    Create { node: NodeId, kind: WidgetKind },
    Set { node: NodeId, property: PropertyId, value: Value },
    Insert { parent: NodeId, child: NodeId, index: usize },
    Open { node: NodeId, owner: NodeId },          // a Dialog, a Message or a dialog for files
    Remove { parent: NodeId, child: NodeId },
    Destroy { node: NodeId },
    SetFrame { node: NodeId, frame: Rect },
    SetMinSize { node: NodeId, size: Size },       // roots only
    SetRows { node: NodeId, rows: TableRows },     // of a Table: all that it is to show
    SetListRows { node: NodeId, rows: ListRows },  // of a List: number, height, place of each child
    ShowPage { node: NodeId, page: Option<NodeId> }, // of Tabs, whose `value` is not sent
    SetClickable { node: NodeId, is_clickable: bool }, // whether the header reacts
    SetContextMenu { node: NodeId, menu: Option<NodeId> }, // None before another one, and before a Destroy of either
    SetNamedBy { node: NodeId, label: Option<NodeId>, gives_name: bool }, // in the same way: the Label whose `names` it is
}

pub enum InputEvent {
    Edit { node: NodeId, value: Value },           // the property is the one in EventSignature
    SelectRows { node: NodeId, rows: Arc<[Range<usize>]> }, // of a Table
    ShowPage { node: NodeId, page: NodeId },       // of Tabs: the Tab that the user has chosen
    Click { node: NodeId },                        // of a MenuItem not for the editing roles, which the backend carries out
    Submit { node: NodeId },                       // of a Table: a double click
    Enter { node: NodeId },                        // in a root where no control takes the key, or in a Table
    CloseRequested { node: NodeId },               // for a Message Escape; the core knows what that answers
    Answer { node: NodeId, answer: Answer },       // a button of a Message: Confirm, Reject or Cancel
    Files { node: NodeId, files: Files },          // what came of a dialog for files, which is closed
}
```

`Application::new` builds the backend and gives it an `InputSink` with these functions: `push(InputEvent)`, `run_turn()`, `is_finished()`, for core layout `resize(root, size)`, `invalidate_measurements()` and `invalidate_measurement(node)` (section 5), for native hosting `check_host(node)` and `belongs_to(application)`, for an embedded Window `measure_root(root, width)` and `close(root)` (section 6), `drawn()` for a platform that draws later, `rows_in_view(table, rows)` (see [Rows](#rows)), and `shortcuts(root, of_role)`: the items of a window that can be operated now, with their shortcuts, for a key that was pressed, and `context_menu_at(node)`: which context menu opens at a node, and whose it is (see [Menus](#menus)). The documentation of these types in `nativane-core` is part of the contract and has the details.

1. **Order.** A node is created before it is used, children are destroyed before their parent, and ops in a batch apply in order. After `Create`, the backend assumes the spec defaults; only differing values are sent.
2. **Input goes through a queue.** Platform callbacks push an `InputEvent` into the sink the backend received at construction, which requests a turn. They never call into application code directly.
3. **User edits.** For a value the user changed, the core stores the value from the input event, does not send it back as an op, and then emits `change`. So a backend that keeps a copy of the value takes the edit over itself, or it would write the older value the next time it writes the control for another reason. A TextInput holds a value of any length: the buffer of GTK for it ends at 65,535 bytes, so the GTK4 backend brings one of its own, and the Win32 backend raises the limit that its control has. A TextInput has one line, and so has an option of a Select or a RadioGroup, so the core removes line breaks (CR and LF) from `value`, `placeholder` and `options`, whether the application, the user or an action sets them. If an edit held some, the core does send the value without them back, the control applies it by rule 5, and `change` carries it, if it differs from what the core had. A browser turns a pasted inner line break into a space before the core sees it, while GTK gives the break to the core, which removes it. The text field of macOS makes spaces of those that are pasted, like the browser. The control of Windows would drop everything after the first one, so the Win32 backend removes them as it pastes. In the `value` of a TextArea the core turns CR LF and CR into `\n` instead, by the same rule: an edit with others is sent back with `\n`, and one that differs in nothing else is no `change`.
4. **No echo.** Setting a property from the application never emits `change`. Backends must block or filter the platform signal their own `apply` causes.
5. **Text editing.** The backend applies `value` to a text control only when it differs from the control's content, and keeps the caret and an ongoing input-method composition intact when it does not. When it writes a different value, a caret that was at the end of the old content goes to the end of the new one. Any other caret stays as many characters (code points) from the start as it was, or goes to the end of a new content that is shorter than that. CR and LF before the caret do not count, as the core has removed them from what it writes; in a TextArea a CR LF counts as one character. A selection collapses to the caret. A TextArea stays scrolled as it was, as far as the new text allows. This holds for the control that has the focus. Without the focus the caret may go to the end, because in some browsers setting a selection takes the focus.
6. **Errors, not panics.** A stale handle, wrong kind, invalid parent or owner, second child of a Window that is no Menu, a cycle or a tree that gets too deep returns an error and changes nothing.
7. **One UI thread.** Everything runs on the thread that created the application. Another thread may only end it with `quit`, or hand it work: `post(callback)` runs the callback in the next turn, or in a later one if there is much to do (see [Turn](#turn)), and `post_after_turn(callback)`, for tools such as the inspection, right after a turn, so that it may run turns itself. `follow_turns(callback)` does the same after every turn until the callback says that it is done, for a tool that has to wait without holding up the platform's loop; those posted after it wait for that, so their order stays. While such a callback runs or waits for the next turn, the others do not request a turn, so that it can tell whether the application has settled. A request that was already on its way may still arrive and costs one more turn.

### What a backend does

It must:

- own the platform's loop, or connect to it: run one turn for each request, handle the error the turn returns, and leave the loop when `is_finished()` is true after a turn, even if another one is requested. Requests may follow each other without end, for example while clients of the inspection keep asking or other threads keep posting; that is no error. The core never owns a loop;
- give the platform a chance between two turns, however fast they follow each other: it handles its events and draws. With GTK, turns therefore come after input and drawing in the order of the loop (as idle sources), and in a browser a turn that a turn has asked for is a task of its own. Windows would hand out a posted message before both, so there the message only wakes the loop, which runs the turn once nothing else waits; while Windows runs a loop of its own, as when the user drags a border, the turn comes with a timer. The loop of macOS tells its observers before it falls asleep, after input and drawing, and that is where a turn runs, also while AppKit follows the mouse; a loop of the program itself that polls never falls asleep, so there a turn also runs when a run of the loop ends;
- return from the function of `turn_requester` without running the turn, and never lose a request. The core calls it from any thread, and not again before the requested turn has started;
- write every spec default explicitly at `Create` where the platform's own differs;
- for a Table, show what the last `SetRows` says: that many rows, the texts of those that it holds, the others empty, and those selected that it names, which the control takes over like any value. It reports the rows in view with `rows_in_view`, and pushes `SelectRows` with all rows that are selected when the user has changed that ([Rows](#rows));
- show of Tabs the page of the last `ShowPage`, or the one that the user has chosen since, whatever else changes in them, and give the Tabs the focus that was on the page that goes. A platform that shows another page by itself, as when the page moves, is set back without an event. The wheel over the row of tabs changes no page;
- take Menus among the children of a Window: `Insert` counts all children, also in a Window, and in any order with the content. A backend without `menus` keeps their place and shows nothing;
- take the name of a node from its `accessible_label` alone: the core sends that of a Label as if the application had set it there. `SetNamedBy` says besides which Label has the node as its `names`, for a platform that can tell a screen reader that the text belongs to the control, or passes a click on. `gives_name` is false while the name does not come from there, because the node has an `accessible_label` or the Label says nothing: then no screen reader may be sent to the Label. The op comes again when that changes, and may be ignored. `names` itself is not sent;
- take a node that still has a parent away from it at `Destroy`; there is no `Remove` for it;
- keep the control and its state, with the whole subtree, between `Remove` and `Insert`: that is how a node moves;
- leave the window open when the user asks to close it, and push `CloseRequested`;
- compare the text of a text control before it applies one (rule 5);
- know whether the platform shows a root as the backend has left it. A platform may lay out and draw with its next picture, so after `apply`. `is_current(root)` is false from the change until then, and true for a root of which nothing is shown. After `request_drawing(root)` the backend has the platform draw the root, also if it sees no reason to, and calls `InputSink::drawn()` once the root is current. What it cannot know, such as a change that the widget in a NativeHost makes by itself, it settles by one more picture. It does not wait for the picture, and does not ask the platform again and again. A platform may settle the size of a window with this picture and report it, as the headless one does with the minimum height of a window that was widened. A root with an Image whose picture is still being decoded is not current either. On a platform that lays out when it is asked for a frame, such as a browser, a root is current in every other case;
- with `file_dialogs`, show the platform's dialog for an OpenDialog or a SaveDialog that is open and shown, with the properties of that moment; push `Files` once when the user has ended it, with the paths, or the names of what has no path; and close it without a push when it is hidden or destroyed. The core answers for `observe`, `is_current` and `perform`, so no action of the inspection reaches the backend. A platform whose call returns only when its dialog is closed makes that call on a thread of its own, one for each dialog, and has the answer brought to the UI thread. On that thread, the call for a second dialog would run inside that for the first, whose answer would have to wait until the user has ended the second as well;
- put a text of `copy_text` on the clipboard, with the line breaks of the platform, and answer a `paste_text` with the text that is there, without waiting in either: for the user, for another program that uses the clipboard, or for one that has only promised its text. What may take a while is done on a thread of its own, one request after the other, or later. A `paste_text` comes after each `copy_text` before it. A request that is dropped has the answer that there is no text. What was copied before the last turn is on the clipboard when the application has ended;
- for the action `resize`, do what dragging the border of a Window does: ask the platform for that size of the content area, no smaller than the minimum, leave a maximized window as it is (on macOS a zoomed window is resized, as it still has its borders, [ADR 0018](adr/0018-appkit-backend.md)), and report what the platform gives with `resize`, as any size. A node that is no Window, and a platform on which something else decides the size, is `Unsupported`. The core refuses a number that is not finite and above 0 before it asks the backend;
- hold real input that arrives during one of its methods, except `perform`, and push it after the method has returned. An input method may commit its text because `apply` hides or removes the control, or the platform may run a nested loop. For an edit, it pushes the content the control has by then.

It must not:

- run a turn or call application code from a platform callback or from its own methods, or run the platform's loop in them to wait for something;
- push input that the user did not cause. The core refuses all input pushed during any method except `perform`, because it cannot tell real input from an echo there, and it cannot recognize an echo that the platform delivers later;
- push an input event of its own from `perform`, if the control stays silent;
- panic, or return an error from `apply` for something it can recover from.

An input event whose value the property does not allow, or that does not fit the node's kind, is a bug in the backend. It changes nothing, and the turn returns an error.

### Tree

A Window is a root from its creation, a Dialog from `open`, and neither is ever a child. A backend without the capability `multiple_windows` holds at most one: creating a second one while the first exists is an error. Any other node without a parent becomes a root through `add_root`, for tools and tests; no platform shows such a root, and what is embedded in a foreign application is a Window (section 6). A node that is neither a root nor below one is detached: it is alive and the backend has its control, but it is not shown.

A tree has at most 128 levels, the topmost node included (`MAX_DEPTH` in `nativane-core`), of which a Grid counts as five (`GRID_DEPTH`), as its layout needs that much more stack; an insertion that would exceed them returns an error, because layout and platforms work through a tree recursively.

Inserting a node that has a parent moves it. Destroying a node destroys its subtree and emits nothing. A node has at most one handler per event.

Hiding or disabling a node covers its subtree. The core drops clicks and submits that were already queued for a node that is no longer shown or enabled, but still stores a user edit, because the control shows it.

A handle consists of a slot and its generation, of 22 bits each. A slot whose generations have run out is not used again, so an old handle never becomes valid.

**Windows with an owner** ([ADR 0024](adr/0024-windows-with-an-owner.md)). `open(dialog, owner)` shows a Dialog over a Window or another Dialog. It is a root from then on, comes on the screen after the turn, and nothing waits for it.

- **A Message** is opened like a Dialog and has its place in the same order, but nothing can be opened over it. It has neither `close_requested` nor `closed`, and `close` refuses it: an answer ends it, or `destroy`, with which the application takes it back. When a window closes, a Message over it goes without an answer, so no event comes. The core does not lay it out and sends no frame: its size is the platform's. It is shown as soon as its owner is. All this holds for an OpenDialog and a SaveDialog, too.
- **Before,** a Dialog is a detached node: alive, not shown, in no list of roots, and it does not keep the application running. One that is never opened stays so until it is closed or destroyed or the application ends; `quit` does not run its `closed`. It is never a child, and `add_root` and `detach` refuse it.
- **Refused,** with no change: to open another kind; to open one that is open, over whatever window; an owner that is neither a Window nor a Dialog, or a Dialog that is not open, also the Dialog itself; a Dialog that is closing; a window of another application on the same thread.
- **Operating.** Of a Window and all Dialogs over it, directly or over each other, the user can operate only the last one opened that is shown. So a message that comes up while a Dialog is open is in front, whichever of the two it was opened over, and stays when that Dialog is closed. For the others the core refuses actions (`Covered`, with the one in front) and drops clicks, submits and requests to close that were queued: the second click of a double click does not open a second Dialog. An edit is stored, as always, and so are the rows that the user has selected. `scroll_into_view` works, and so does scrolling a Table to a record; `focus` does nothing. Turns, posted work, changes of the tree and other Windows with their Dialogs go on.
- **Asked to close** by the platform while a Dialog over it is shown, a window does nothing: it stays, and neither its `close_requested` runs nor that of the Dialog. So it is with what a window manager or the taskbar sends with GTK4 and on Windows. On macOS Quit (Command and Q) does nothing while a sheet is open, for no Window of the application: AppKit refuses it.
- **Shown** is a Dialog while it is visible and so is every window that it is over. An owner that is not shown yet comes up first, and the Dialog over it. One that is hidden with `visible` is in nobody's way, stays open, and keeps its place in the order.
- **Closing.** `close`, the button of the window and Escape do what they do for a Window: with `close_requested` the handler decides, then `closed` runs and the Dialog is destroyed. Escape asks only if no control takes the key, such as an open list or an input method, and it never closes a Window. A Dialog that was closed cannot be opened again; the application makes a new one.
- **With its owner.** When a window closes, also by `quit`, the Dialogs over it close before it, the last one opened first, each with its `closed` and without `close_requested`, all in one piece of work. One that is opened over a window that is closing goes with it, unseen. Its `closed` runs, unless it was opened while the windows were closing already, by a handler of one of their `closed`. `destroy` on the owner destroys them without an event. A Table in a window that closes asks for no rows any more once its `closed` has run. So a Dialog never outlives its Window, and the application ends with its last Window.
- **Focus.** When a Dialog comes up, the first control in it that takes the focus gets it, in the order of Tab, also a Table, unless the turn gives it to another one with `focus`. A NativeHost whose widget takes no focus is passed over. Where that control is a Button and the primary button can be pressed, the primary button gets the focus instead: a Button with the focus presses itself, so Enter would do something else than what has the colour. On macOS Tab, and so this first focus, reaches a Button only with the setting "Keyboard navigation"; without it nothing may have the focus, and Enter presses the primary button. Only the Dialog in front takes the focus. One that comes up behind it, shown again with `visible`, gets the focus when the one in front goes. When a Dialog goes, the control that had the focus before gets it back, if it still can. If another Dialog came up in between, that one keeps the focus, and passes it on to there later.
- **Minimized.** What the platform does with a window that is minimized holds for its Dialogs, too: on Windows they go and come back with it, and one that is opened then comes up alone; on macOS it brings its window back.
- **On the web** a Dialog is modal as a browser has it: while one is open, the whole page is inert, also what is around the application and other applications in it. An application in a part of a page with other things in it takes all of it for as long. While the page shows an application nowhere, with `display: none` or by taking it out of the document, its Dialogs take no key and the page is not inert; they are back with the application.

**Focus.** `focus(node)` gives a node the keyboard focus as the last step of the current or next turn, when its control shows every change, through the same `perform` that inspection uses. The last call before that counts. A kind that is not `focusable` is an error; a node that is gone, not shown or not enabled by then is not, and nothing happens. Nor is it one if the platform refuses the focus.

**Into view.** `scroll_into_view(node)` scrolls the ScrollViews around a node, from the inner to the outer ones, no further than needed to show it: as a step after the focus, with the same rules. In each ScrollView the last call before that counts. What the change of focus causes comes before it: if a handler changes something or calls `focus` again, or the control that had the focus reports an edit, the turn settles that first. A node that is in none, or not shown by then, is no error, and nothing happens; one that is disabled can be shown. Only a Window, which is never in one, is refused. The application can neither read nor set the position otherwise. `focus` shows its node too, and so does the user who reaches a control with Tab, but not the focus that a node keeps when it moves.

A node that moves within its window keeps the focus. One that is destroyed, detached, hidden or disabled, itself or with a node around it, loses it, and nobody inherits it, except where Tabs show another page (section 2): no other control may get what the user types next. An application that knows a better place calls `focus`. A platform may remember the focus of a window that is hidden as a whole.

**Closing.** `close` lets the `closed` handler run in the same or the next turn, and then destroys the window with its subtree. Closing a window again before that does nothing. What the user does to a window that is closing, or to a Dialog over it, comes too late: clicks, submits, Enter and requests to close are dropped, so the second click of a double click on "OK" does not do its work twice. An edit is stored, as always, with its `change`, also the selection of a Table. The application is finished when the last root is gone; one that never had a root is not.

**Quitting.** `quit` ends the application in the same or the next turn, for a "Quit" in a menu or Ctrl-C. It may be called on every thread. It takes effect when the handler or callback that is running has returned and the input that waits then has been handled, with its handlers: the handler of `closed` is where an application saves, so it finds what the user has typed. Input is limited by the user, so this does not hold `quit` up; what arises while it is handled is not waited for. Posted callbacks are overtaken: those that have not run do not run any more, and are released with the application, on its thread. Who wants something done before the end posts a callback that does it and then quits: that one comes after those posted before it. `quit` closes every window, one after the other in the order of their creation, the Dialogs over each before it, in one piece of work. `closed` runs for each, and nobody is asked with `close_requested`: an application that wants to ask does so before it calls `quit`. A handler finds its own window and those that come after it. Then the application is finished, whatever the handlers do. A window that one of them opens, or an effect after them, is not shown and does not keep the application running; it is destroyed in the same turn, without a `closed` of its own. It is no error either, because the same handler opens the next window for good reason when the user has closed one. Once the windows are closed, the backend gets no `Create` any more. Before the start, `quit` closes the windows in the first turn, and none is shown.

### Turn

A turn runs these steps until nothing is pending:

1. Take one piece of work, and handle it: `quit`, an input event (update the core's value, call its handler), a window to close, or a posted callback.
2. Settle signals (section 4). Then the backend gets the calls of `copy_text` and `paste_text`.
3. Send the collected ops as one batch. The texts of the rows that a Table in it lacks are asked for first ([Rows](#rows)).
4. If layout is stale and the backend uses core layout: compute it and send the changed frames and minimum sizes as a batch of their own (section 5).

Then it gives the focus, if `focus` was called. Input and changes that this causes are handled in the same turn. When nothing is pending again, it scrolls, if `scroll_into_view` was called. A call of either during these steps is carried out in the same turn too, so handlers that ask again each time are work without an end (see Limit).

Posted callbacks that run one after the other share steps 3 and 4. Signals settle after each of them, but the ops are sent and the layout is computed only after several, once a certain number of nodes has changed (`SHARED_BATCH` in `nativane-core`) or no further one runs in the turn. This happens before anything else: before other work and its handlers, before the focus is given and before the turn ends. So a text that many of them change is measured once, and the backend learns only the last one, while a batch that many of them fill with new nodes stays small enough for the application to react.

A batch holds the difference between the tree and what was sent before, not the history of calls. A node that came and went, or a value that was changed back, does not show up in it, and a batch is never empty.

No internal borrow is held while application code runs, so a handler may call any API, including destroying its own node. An event for a node destroyed earlier in the turn is dropped. A turn inside a turn, a recomputation (section 4) or a method of the backend is refused with an error; if the platform's loop asked for it, the core requests it again afterwards.

**Requests.** Every change outside a turn, every input event and every posted callback requests a turn. A callback posted during a turn runs in the next one at the earliest.

**Posted work.** Threads can post faster than the application works that off. So that it still reacts and is drawn, the posted callbacks of one turn have 8 ms, about half the time of a picture (`POST_BUDGET` in `nativane-core`). The core looks at the clock between two callbacks and never interrupts one, and at least one runs in every turn. The batches and layouts between them count in this time. The last ones of the turn may exceed it, and like a single callback with much to do nothing interrupts them. What is left has the next turn, before what was posted later: the order of the calls to `post` always stays. There is no limit for how much is posted, and nothing tells a thread that the application is behind; section 10 says what a program does that reports much. A page has no other threads that could post, so there is no budget on the web.

A posted callback finds the tree and the signals as the one before it has left them, but the controls possibly not yet, as the two may share a batch; whether they do depends on the time and on how much has changed. `observe`, `computed_frame` and `capture` then tell of what was sent, `perform` is refused as after a change by the callback itself, and a loop of the platform that the callback runs, as for a dialog, does not show what the one before has changed. A tool that needs the controls up to date uses `post_after_turn`. If a callback or a signal that it has changed panics, what was not sent has another turn, which settles and sends it before its other work. Should that panic again, there is no further turn for it alone, as a signal may always panic; the next one that something else asks for goes on with the waiting work.

**Order.** The budget is for posted callbacks alone. Input events and windows to close are always handled in the turn, those of one kind in their order. What waits when the turn begins goes before the posted callbacks. What arises in the turn, as when a callback closes a window, comes after those that still have time in it, and before those that are left for the next. So a callback that was posted after one that closes a window may find the window closed or not.

**Fast typing.** While an edit waits in the queue, the control shows it already. The core therefore holds back a change of the same property until it has handled the edit, instead of overwriting what the user typed. So an edit wins over a value that the application set before the edit was handled; the application learns of it through `change`. Changes of other properties are sent. Those of the `options` of a Select or a RadioGroup concern its value: what the user has chosen counts as the value that the control looks up when the options change, also before the core has handled the edit. If the chosen option is gone by then, the edit still wins in the core and the control shows nothing.

**Limit.** A turn that does not settle within 100 rounds stops and reports an error instead of hanging. One round handles one piece of work, and what was already waiting when the turn began does not count, nor do posted callbacks and what effects need for the batches between them, nor what waits when `quit` takes effect.

### Rows

The records of a Table stay with the application. The core knows their number, and asks for the keys and texts of the rows in view and some around them, in the turn and never while the backend is busy ([ADR 0023](adr/0023-rows-are-fetched-in-a-turn.md)). So no application code runs while the platform draws.

- **The backend reports the rows in view** with `rows_in_view`, whenever they have changed: after `apply`, after a new size, as the user scrolls. It is no input event, so unlike input it may come out of a call to the backend; only the last report counts, and it requests a turn if texts are missing. Rows are counted from 0.
- **When the report comes** is the platform's affair: in the turn that changes what is in view, or with its next picture at the latest. So after `scroll_to` or another number of records, what is in view may be known only then, and a program that looks for it waits for it. A backend reports at once where it can: after `scroll_to`, the headless backend does, and GTK does for a Table that it has given a size.
- **The margin** is as many rows as are in view, above and below them, and at least 20. In the direction in which the view has moved last it is three times as large, for a user who scrolls fast; a view that jumps to rows which have nothing in common with those before has moved in none. It is filled up when less than half of it is left, so most steps of scrolling ask for nothing. Before the first report the first 40 rows count, so that a window opens filled.
- **Which texts are held:** those that are fetched, and as long as they are no further from the view than three times the margin, on both sides. So a view that moves back and forth, by a row or by a page, asks once in each direction and then no more, and one that turns back after scrolling finds its rows.
- **`SetRows` carries all that the backend is to show:** the number of rows, the known ones without a gap, and the places of the selected ones. A row that has not changed is the same `Arc` as in the batch before. A row that is not known is drawn empty, and comes with a later batch. The backend asks for nothing.
- **A report that is past the end,** as after records have gone, means the last rows, where a platform goes then.
- **A backend must not report other rows after each picture.** Texts never change which rows are in view, as all rows are equally high. A report that comes out of a call of the core is answered at most 8 times for one input or callback, so that an application still settles; one that comes with a picture cannot be told from scrolling, and each would have a turn of its own without end. The scenario `table_rest` of the conformance suite holds each backend to this.
- **What the user selects** the backend pushes as `SelectRows`, by the places of the last `SetRows`; a selection that `apply` sets is no input. The core looks the keys of the rows up as they were in that batch.

**The rows of a List** are nodes, its children ([ADR 0025](adr/0025-rows-of-nodes-are-built-in-a-turn.md)). The core asks for the focus with `has_focus`, which a backend may answer without all that `observe` measures. The backend reports the rows in view in the same way, and the core answers a call of its own as often: at most 8 times for one input or callback, however many turns go on with the rows.

- **In the turn** the core destroys the rows that are further from the view than twice the margin, with all that belongs to them, and has those built that are missing, the ones in view first. The margin is as many rows as are in view, at least three, on both sides, and is filled up when less than half of it is left. After 64 nodes the next turn goes on, so that the platform can draw in between; until the first report, 40 rows are built at once. For the application a row that goes is gone at once. Its controls leave the List with a `Remove` in the next batch, and their `Destroy` comes in pieces, about 64 with each turn, until nothing is left; those of a row with a NativeHost, of a List that is destroyed, and at the end of the application come at once.
- **A row belongs to one record.** When the order changes it moves, and keeps its controls and the focus. With its record it goes, and with the List.
- **What keeps a row that is far away:** the focus; input for a node in it that is not handled yet; and a call of `focus` or `scroll_into_view` for one, until the end of the turn. Behind another window no control has the focus on most platforms, so while one is in front, the row counts that had it before. In a window that is only not the active one, `observe` still says which control has it, as everywhere. Nothing else does: a drag in a row that goes ends, as in every control that is destroyed.
- **`SetListRows`** says how many rows there are, how high each is, and the place of each child. It comes whenever the children, their order or their places have changed, so a backend can place its rows and say "500 of 100,000" by it alone. A List scrolls like a vertical ScrollView over a content that is as high as **all** rows, `count` times the height, not as high as its children are. **There may be gaps between these**, around a row that is kept. With core layout the frame of a row has its place in that content.
- **While the height is `None` or 0** the backend reports no rows. With core layout it hears the height in the next round of the same turn.
- **The focus is back when `apply` returns** after a Dialog has gone, as the core then asks for it again to know which row to keep. A backend whose platform gives it back later reports the focus as it will be.
- **All rows have one height:** `row_height`, or else that of the first row that is ever made, at the width that the List has then. A row that is not shown or 0 high does not decide. With platform layout the backend gives the rows the height that they need until then, and the core observes them after the batch; where the platform lays out later, after the next picture, which it asks for with `request_drawing`, and after each turn. A page that shows the application nowhere yet has no heights; they are looked for when it does. Together the rows are no higher than 33,554,432 pixels, and more records are refused. If the height turns out only later, the List shows as many rows as it can, tells the application once, and goes on to follow its records.
- **The function that builds a row** may make nodes and derived signals and bind properties. To make a source is refused, as is any change of one, and so is a List in the row, but not in a Dialog that is made with it. The signal of the row belongs to the core, which alone changes and releases it.
- **What is computed from the signal of a row ends with the row,** also where it goes on to be shown, as in a Dialog that is open: what has this signal among its dependencies keeps its last value and never runs again, whatever else it depends on, as the record may be gone. A property that is bound to the signal itself follows nothing from then on, so an edit of the user stays. That is so in the C ABI. The function of Rust does not have this signal but `task`, which is computed from it: what is bound to `task`, or to a `map` of it, is bound to a signal that no longer changes, as to any other one, and an edit of the user is taken back to its value. What depends on such a value and on others still follows the others. In the turn that takes a record away, its row ends before anything is computed.

**Errors.** An error ends the turn. The tree stays valid and complete, and what was not handled stays queued.

| Error | State afterwards |
|---|---|
| Invalid input | The input was dropped. Another turn is requested if work is left. |
| Invalid size | A measurement that is NaN, infinite or negative counts as zero; the frames are still sent. Another turn is requested if work is left. |
| `apply` failed | The core counts the batch as sent and never repeats it, as it cannot know what was applied. The mirror may be wrong from now on, so the application should normally end. Another turn is requested if work is left. |
| Not settled | The mirror is up to date, except for a change that is held back because an edit of the same property is still queued. The next turn continues, but is not requested, because it would only repeat the error. |

## 4. Signals

The core orders updates, the host language holds the values (ADR 0005).

The core knows **sources**, **derived signals** and **effects**, each with its dependencies named at creation. A dependency exists before what depends on it, so there are no cycles. Signals and effects have handles like nodes: a stale one is an error.

| `Application` | |
|---|---|
| `create_source()` | The host stores the value. |
| `source_changed(source)` | The value changes. The host calls this first and stores the value only if it succeeds; no application code runs inside the call. |
| `create_derived(deps, recompute)` | `recompute` returns whether the value changed. It runs at once, and again when a dependency has changed. |
| `create_effect(node, deps, run)` | `run` runs in the next settle step, and in each one after a dependency has changed. It ends with the node, or by `release_effect`. |
| `bind(node, property, deps, value)` | The property follows signals: `value` returns its value, at once and in each settle step after a dependency has changed. |
| `refresh(signal)` | Brings a derived signal up to date before the host reads it. |
| `release_signal(signal)` | Gives the handle up. The signal lives on while a derived signal or an effect depends on it. |

A **settle step** (step 2 of a turn) recomputes the affected derived signals in dependency order, once for each change, then runs the affected effects, in the order of their creation. "Unchanged" stops the propagation. A signal that `refresh` has brought up to date is not computed again.

**Recomputations only compute.** While one runs, `source_changed`, `copy_text` and `paste_text` are refused. Side effects belong in effects. Everything else a handler may do, a recomputation may do too.

**Effects** may do whatever a handler may, and change sources. A round is one settle step: the derived signals and effects affected when it starts. What an effect changes is recomputed before the next effect reads it, in the same step if that one is waiting there, so none sees old and new state at once; effects affected only by the change run in the next round. A chain of effects that each change the source of the next takes at most a round per link, and an endless one ends with the turn's error. An effect created while settling runs in the next round, and no ops are sent until then, except in the last round of a turn that does not settle. A batch of posted callbacks, for which other work has to wait (section 3), does not wait for an endless chain of such effects either: after 50 rounds it is sent as it is.

**Bound properties.** After a turn that settles, a bound property has the value that its `value` returns, less the line breaks that a TextInput does not take, and with those that a TextArea has (section 3); the signal keeps its own. So `value` also runs after the user has edited the property: an edit that the application takes over into the signal stays, any other is undone, and a handler can correct what was entered. `value` may return nothing, which leaves the property as it is. The host checks the values and reports invalid ones, because the core has nobody to tell in a turn. A property follows what the last `bind` gave it, until `set` or the end of the node.

**Panics.** A recomputation that panics leaves its signal stale, to be computed again. An effect that panics is not repeated until a dependency changes, and neither is the `value` of a bound property. If it ran because of an edit, that edit stands until it runs again.

A change outside a turn requests one if anything depends on it, and `perform` is refused until it has run.

**Records** are what a Table shows: a list whose items have a key, too large to be copied and compared as a whole ([ADR 0022](adr/0022-records-change-in-place.md)). The host language keeps them, changes them in place without a comparison, and finds one by its key. For the core a Table has a `RecordSource`, three functions that give the texts of a range of records, the keys of a range, and the places of some keys.

| `Application` | |
|---|---|
| `set_records(table, count, source)` | The records of a Table, in place of those that it has; selection and position stay. |
| `set_list_records(list, count, source)` | The same for a List, whose `source` builds a row for a record and gets a signal that changes with it. |
| `reset_records(table, count)` | Of a Table or a List: there are other records, or they have another order. The texts in view are asked for again, and the selected records looked up. |
| `update_record(table, index)` | This record has another content and the same key. It costs nothing if the Table or the List does not hold it. |
| `scroll_to_record(table, key)` | Brings the row of the key into view, as the last step of the current or next turn, like `scroll_into_view`. A key that no record has is no error. |
| `compute(function)` | Runs something of a binding that only computes, such as the comparison for sorting. |

A key is a text, not empty, and no two records of a list have the same. A Table takes at most 100,000,000 records. A List takes as many as there is room for, see [Rows](#rows). The functions of a source only compute, like a recomputation: while one runs, `source_changed`, `reset_records`, `update_record`, `copy_text` and `paste_text` are refused. A function that fails, or panics, leaves what it was asked for empty, and it is not asked again before something changes.

**Rust.** `nativane` adds `State<T>`, which can be set, and the read-only `Signal<T>`, with `T: PartialEq`: `get`, `set`, `update`, `map`, `combine`. Setting an equal value does nothing, and `get` is always current. The methods of a property bind it (section 10). A `State` is `Copy` and never freed (ADR 0010); a derived signal lives as long as a handle or anything that depends on it. No handle keeps the application alive. The one method for an effect is `follow` of a NativeHost (section 10); `signal_id` gives the core's handle, with which tools and tests create others.

`Records<T>`, made by `ui.records(items, key)`, is `Copy` and never freed either, but its records are dropped as soon as they are replaced or removed. It has `get`, `all`, which returns a copy of all of them in their order and derives no signal, `map`, `selected`, `put`, `insert`, `update`, `remove`, `sort_by`, `keep_sorted` and `set`; `update` and `remove` say whether there was a record with the key. A Table takes them with `records(records, cells)`, where `cells` makes the texts of one record, and `scroll_to(key)` shows one. Two equal keys, an empty one, a changed key, a place past the end, and an `update` whose record was replaced while its function ran are errors, which change nothing.

#### Sorted records

`keep_sorted(column, order)` has a click on the header of a TableColumn sort records, and keeps them sorted. It is done by the binding, over what the core has already: the click, the `sort` of the column, and `reset_records` and `update_record`.

- **Which order.** The records have one. The first column named sorts at the start, ascending. A click on the column that gave the order reverses it; a click on another one sorts by that, ascending. Only the column that gave the order has an arrow. Naming a column does not change the order, unless it is the first or gave the present one; then the new function sorts, in the same direction.
- **The application's `click`** of the column runs after the records are sorted, whether it was set before `keep_sorted` or after.
- **Equal records keep their order,** also when the order is reversed. `set` sorts what it is given, in which equal ones keep their order.
- **One record** that `put` or `update` adds or changes goes to its place. A new one goes after those equal to it. A changed one stays if it is in order with its neighbours, at the cost of two comparisons. Else it is found its place with a binary search and moves no further than it has to: before those equal to it when it moves down, after them when it moves up. Those between move by one. Nothing is sorted as a whole. A record that was changed in place, as an object can be, is to be put before the next one is changed.
- **The selection and `scroll_to`** go by keys, so they stay with their records.
- **`sort_by` and `insert` are errors** for such records, which change nothing. There is no way back to records in no order.
- **A column** may be of any Table, of one that does not show these records, or of none yet. Two Tables of the same records each name their columns, and both show the one order. A List shows it too. A column sorts one set of records, those that named it last; the order of the others stays. Without its column, as after `destroy`, an order stays. To name a destroyed column is an error.
- **The function of an order only computes.** One that fails leaves records, order and arrows as they were. One that contradicts itself, as a comparison with a NaN does, gives some order, and loses no record.

`selected(keys)` takes a signal of keys, as a Table gives and takes them for its selection, and derives a signal of the records with these keys: in the order of the records, each once, without a key that no record has. It follows the keys and the records, and copies only the records that it gives. It counts as changed with every change of either, as records are not compared, unless it had no record before and has none now.

In the other languages records have the same methods and the same errors. In Go the functions with type parameters are `nativane.NewRecords(ui, items, key)`, `nativane.MapRecords`, `nativane.TableRecords(table, records, row)` and `nativane.ListRecords(list, records, row)`, and the method that sorts is `SortFunc`, `all` is `All` and `selected` is `Selected`. They live as long as a handle, a signal, a Table or a List needs them. The functions that make a key or an order change nothing either: the binding refuses a change of a state or of records while one runs, as the library knows of its own callbacks only.

A List takes them with a function that builds the row of one record. As in Rust, it gets a signal of that record and nothing else, and returns one node; the binding derives the signal from that of the library, and it counts as changed whenever the record is put again, as an object may have been changed in place. An exception, a panic, no node or a node of another application goes where the errors of handlers go, and the row stays empty.

## 5. Layout

Layout follows CSS flexbox with `box-sizing: border-box` (ADR 0003). Backends state their mode:

- **Core layout** (headless, GTK4, AppKit, Win32): the core computes frames with Taffy and asks the backend to `measure` leaf nodes.
- **Platform layout** (web): the browser lays out the equivalent CSS, and the backend reports frames through `observe`.

### Properties

Item properties: `width`, `height`, `min_width`, `min_height`, `max_width`, `max_height` (auto), `grow` (0), `shrink` (1), `align_self` (auto), `column_span` (1, which counts only in a Grid).
`align`: start, center, end, stretch. `align_self`: auto (follow the container's `align`) or one of those. `justify`: start, center, end, space_between.

Defaults are Nativane's, not the platform's: `align` is `start`, so a button keeps its natural size. Each backend writes every default explicitly. An invisible node takes no space, and no gap. Units are logical pixels, one CSS pixel each. Backends convert to physical pixels. Frames are not rounded by the core.

A **Grid** places its children in rows and columns, which they fill row by row. It has `columns` columns, of which the whole part counts, up to 1,000. An invisible child takes no cell. The core finds the cell of each child and what each column is, for both kinds of layout.

- **A column is as wide as the widest of its children,** unless one of them has `grow` greater than 0: then it takes a share of the rest of the width, in proportion to the largest `grow` in the column (the `fr` of CSS; one share is at most 1,000,000 times another).
- **A child takes `column_span` columns** of its row, the whole part of it, and all of them if the Grid has fewer. If it does not fit into the row, it begins the next one, and no later child goes back to fill the place. A child that spans is as wide as its columns with the gaps between them, but counts for none of them: it makes no column wider, and its `grow` gives no column a share. So what is wider than a form, such as a line of buttons, goes into a Column with the Grid rather than across it.
- **A row is as high as its highest child** and neither grows nor shrinks, so a Grid does not get lower than its rows, and a vertical ScrollView in one scrolls only with a `height` or `max_height` of its own. There are at most 10,000 rows; further children lie in the last one.
- **In its cell** a child is like one in a Column, but `grow` decides across: with it the child fills the width of the cell, else it has its natural width, at the start. Its `align_self`, or the `align` of the Grid if that is `auto`, places it in the height of the row, and with `stretch` and no `height` it fills it. `shrink` has no effect. A Separator lies flat, and needs `grow` to be a line across its cell.
- **Where the Grid is narrower than its content,** the shares give way first, down to the `min-content` width of what is in them, then the other columns, where a Label wraps. After that the content sticks out, as from a Row.

A **ScrollView** shows one child, which may be larger than the view on its `axis` ([ADR 0019](adr/0019-containers-that-scroll.md)):

- Across the axis the child fills the view, like the child of a Window. Along it, it has its natural size, but at least that of the view, so `grow` inside works. Its own `grow`, `shrink` and `align_self` have no effect; its size and limits apply.
- **A ScrollView that fills its container along its own axis is not measured by its content.** Its natural size there is 100 pixels, which the container shares out or stretches like any other. Whether it fills it, the direction of the container decides:
  - along the main axis, for a vertical one in a Column and a horizontal one in a Row: `grow` greater than 0;
  - across it, for a vertical one in a Row and a horizontal one in a Column: `stretch`, from its `align_self` or the `align` of the container. `grow` has nothing to say there, as it is about the other axis.

  A size or limits that the application sets hold as for any node. So two views with `grow` 1 in a Column are equally high whatever is in them, and the containers around them need the height of everything else and 100 for each view. **In nested containers a ScrollView should fill its own, and these theirs.** The child of a Window or of another ScrollView is not meant: it fills that anyway, and is measured by its content.
- Any other ScrollView without a size is as large as its content. The smallest size `auto` is 0 along the axis, as for what scrolls in CSS, and that of its content across it.
- **The containers around a vertical one that is measured by its content give way with it:** every node that has one in it, at any depth, has the smallest height 0 as well where `min_height` is `auto`. In CSS alone, a Column in a Column would keep the height of all that scrolls, and nothing would scroll. But such a container may get lower than what else is in it, which then sticks out over its neighbours: `shrink` shares what is missing by the size of the content. That happens where several of them share a height. A Grid itself does not get lower, but what is around it does. A view that fills its container on its axis makes nothing give way, neither by itself nor by what is in it. For a horizontal one that needs no rule, as its `min-content` width is 0.
- In a Row with `align` start, a ScrollView has the height of its content, like any child there. It scrolls with `stretch`, or with a height of its own.
- **The room of the bar** is always kept where bars take room, also while there is nothing to scroll. Otherwise the bar would change the width, the width the height, and the height whether there is a bar. Bars that lie over the content take none.
- **A List** follows these rules like a vertical ScrollView, but for the layout around it it is a leaf: 240 pixels wide by nature, and as high as its rows, but no more than ten of them. Its smallest width `auto` is 0. Each row is laid out by itself. Its frame is exactly as wide as the List without its bar and as high as every row: its own size, limits, `grow`, `shrink` and `align_self` have no effect, only that `height` and the limits count while it decides the height of all. The backend cuts off what sticks out of that frame, also where the row is a Row or a Column, which elsewhere show it, so that nothing reaches over the next row.
- What sticks out of the view is cut off. Across the axis nothing scrolls, so it cannot be reached there.
- **Keys.** Tab and `scroll_into_view` bring a node into view. A List takes the focus whatever is in it (section 2). A ScrollView with something to scroll in which nothing takes the focus can be reached and scrolled with the keyboard, on macOS with the setting "Keyboard navigation", as a Button is. A control that uses a key keeps it. Which keys scroll a view is up to the platform. A ScrollView that has the focus itself counts as focused, for the application and the inspection; with the focus in a control in it, only that control does.
- The position stays when the content changes, as far as it still exists, and when the ScrollView is hidden or moved.

**Tabs** put all their pages into the same place, what the row of tabs and a frame around the pages leave ([ADR 0029](adr/0029-hidden-pages-of-tabs-are-laid-out.md)):

- They are as wide as the widest and as high as the highest of the pages whose Tab is visible, also of those that are not shown, all at the width that they share. This is the exception to the rule that nothing invisible is measured. Every page has the whole place.
- By nature they are at least as wide as the row of tabs. For the smallest width that does not count.
- The child of a Tab fills it like the child of a Window. What sticks out of a page is cut off.
- A page with a vertical ScrollView, a Table or a List in it makes the Tabs give way like any container, and the other pages with them.
- A List that was never shown and has no `row_height` counts with no rows until then.

A length above 33,554,432 counts as this number, so that a frame is always finite. Browsers have such a limit too, but not the same one.

**A List places its rows relative to the view,** not in a control that is as high as all of them: that may be 33,554,432 pixels, more than GTK4, Windows and browsers give a control or a place in one. On macOS, which counts in `f64`, it is such a control. So what follows limits only a single row, and what is in it. The rows of a List can all be reached on every platform.

**The largest size of GTK4.** The GTK4 backend gives GTK no width or height above 8,192 logical pixels, neither as the size or the minimum size of a window nor to a control. The frames of the core stay as they are: a control with a larger frame keeps its left and top edge and is cut off where the limit ends, and a window asked to be larger reports the size it gets. GTK does not check what X11 can take, and an X11 error ends the process: a window addresses at most 65,535 device pixels, cairo 32,767, and the pixels of a window that is large in both directions need more memory than the server gives. In a ScrollView, a Column or Row may be 16,777,216 pixels wide and high, up to where GTK's positions have whole pixels, and a Label 1,048,576: GTK draws only what is in view, and the X server and cairo never see the size of the content. The rows of a Table may be 2,147,483,647 pixels high together, as GTK counts them in 32 bits: that is about 63 million rows with the usual font, and those after them are not shown. A control that draws itself, such as a Button, Tabs or a NativeHost, has the limit there too. 8,192 is wider than an 8K screen, and a window of that size in both directions can still be drawn at scale 2.

**The largest size of Win32.** The Win32 backend gives Windows no width or height above 16,384 physical pixels, the largest picture that most graphics cards take, and Windows places no control further than 32,768 physical pixels from the corner of its window. As with GTK4, the frames of the core stay as they are, and a window reports the size it gets. What a ScrollView scrolls may be 16,777,216 logical pixels long, as what is out of view is put just outside of it. A single control in it, also a Label, still ends at 16,384. The rows of a List can all be reached at every scale that Windows has, up to 500 percent.

**The largest size of AppKit.** The AppKit backend gives AppKit no width or height above 10,000 points, the limit that it has for a window, and leaves the frames of the core as they are, like the others. What a ScrollView scrolls may be 16,777,216 long, but a single control in it, also a Label, not longer than that. The rows of a List are 33,554,432 points high at most, as everywhere. macOS also lets no window open larger than the screen.

### As CSS

| Nativane | CSS |
|---|---|
| every node | `box-sizing: border-box; margin: 0; border: 0; overflow: visible; position: static` |
| Column, Row | `display: flex; flex-direction: column` or `row; flex-wrap: nowrap` |
| Grid | `display: grid; grid-auto-rows: max-content; justify-content: start; align-content: start`, with `grid-template-columns` of `auto` and `fr` |
| a child of a Grid | in an element of its own, its cell, which has `grid-row`, `grid-column` and `display: flex; flex-direction: column`, with `justify-content` for where the child is in the row. The child is in it as in a Column, stretched across with `grow`. A cell of several columns has `width: 0; min-width: 100%` |
| `gap`, `padding` | `gap`, `padding`, in px |
| `align` | `align-items: flex-start \| center \| flex-end \| stretch` |
| `justify` | `justify-content: flex-start \| center \| flex-end \| space-between` |
| `align_self` | `align-self: auto \| flex-start \| center \| flex-end \| stretch`; `stretch` for a Separator with `auto` |
| `grow`, `shrink` | `flex-grow`, `flex-shrink`; `flex-basis: auto` |
| `width`, `height`, `min_*`, `max_*` | the property of the same name; `auto` is `auto`, and `none` for `max_*` |
| `visible` false | `display: none` |
| vertical ScrollView | `min-height: 0` where `auto`; in it an element with `flex: 1 1 auto; overflow: hidden auto; scrollbar-gutter: stable`, with a column whose one item has `flex: 1 0 auto` |
| the same if it fills its container on its axis | that element has `flex: 1 1 100px`. A `height` would do the same, but switch off `stretch` |
| what has a vertical ScrollView in it that is measured by its content | `min-height: 0` where `auto`, except in a view of the row above |
| Tabs | `display: flex; flex-direction: column; overflow: clip`; in it the row of tabs, which has no `min-content` width, as a horizontal ScrollView, and an element with `flex: 1 1 auto; min-height: 0; display: grid; grid-template: minmax(0, 1fr) / 100%`. A Tab in it is `grid-area: 1 / 1; display: flex; flex-direction: column; min-height: 0; overflow: clip`, with `visibility: hidden` where it is not shown, and `display: none` if its `visible` is false |
| Table | `display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); min-width: 0; min-height: 0`; in it what scrolls, with `contain: size` and its natural size as `contain-intrinsic-size`. What has a Table in it gives way as it does for a vertical ScrollView |
| List | to what is around it as a Table, with 240 pixels and the height of up to ten rows as its natural size. What scrolls in it has one box, `position: relative` and as high as all rows; each row is in an element with `position: absolute; left: 0; right: 0; overflow: hidden`, of the height of a row and at its place, and fills it. While the height is not known the first row that is shown is laid out by its nature, and the box is as high as that. Where the box would be higher than a browser allows, the scroll bar stands for a place among all rows, as in a Table, and the rows are placed relative to the view |
| horizontal ScrollView | `display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); min-width: 0`, which has no `min-content` width; in it `overflow: scroll hidden`, with a row whose one item has `flex: 1 0 auto` |
| the same if it fills its container on its axis | `display: flex; flex-direction: row; min-width: 0`; that element has `contain: inline-size; contain-intrinsic-width: 100px` as well, because no content width follows from `flex-basis` |
| Image | `position: relative; overflow: clip`; in it an element with the `width` of the picture and no height, one with `width: 100%` and its `aspect-ratio`, and over them the `<img>`, `position: absolute` and as large as the element, with `object-fit` for `fit` |
| `wrap` of a Label | `white-space: pre-wrap`, or `pre` if it is false; `overflow-wrap: normal` |
| `style` of a Label | `font-size: 1.5em; line-height: 1.25; font-weight: bold` for `heading`, `2em` for `title` |

**Direction.** The locale and the page mirror nothing. Rows run from left to right, a text starts at the left edge, a Checkbox has its box left of its text and a Toggle its switch right of its text, and the base direction of every paragraph is left to right, as with `direction: ltr` in CSS. Right-to-left words are still shaped and ordered as such. The web backend sets this on its host element, the GTK4 backend on each of its widgets; a window's title bar belongs to the platform and follows the locale. The controls of Win32 run from left to right by themselves, and the AppKit backend sets it on each control. Two controls of GTK differ: a TextInput whose content begins with a right-to-left letter is ordered with a right-to-left base direction, and so is each such line of a TextArea; an empty TextInput that has the focus puts its caret at the right while a right-to-left keyboard layout is active.

The minimum size `auto` is that of CSS: in the direction of the main axis a node does not shrink below its content, or below its `width` or `height` or `max_*` if that is smaller.

`border: 0` does not apply to the decoration of a leaf control, such as the border of a button. The control keeps what its platform gives it, as a part of its natural size, which shrinks and grows like the rest of it. CSS shares the space of a line by the size of the content box, so on the web the item of the layout for a Button, TextInput or TextArea is an element without border and padding that the control fills. Where this is smaller than the border and padding of the control, the control is as large as these and sticks out of it.

**Automatic width.** Where neither `width`, `stretch` nor `grow` and `shrink` decide the width of a node, it is that of CSS `fit-content`: `max(min-content, min(available, max-content))`. So a Row or Column ends at the space it has, and its content shrinks or wraps. A text that has to wrap is as wide as that space, not as its longest line. The automatic height is what the content needs at the final width; the available space does not limit it.

**Text of a Label.**

- Every space counts, also several in a row and those at the beginning.
- A line break `\n` starts a new line, also at the end of the text and with `wrap` false.
- With `wrap`, a line may also end where the Unicode line breaking rules allow it, for example after a space; the headless backend knows only spaces. Spaces that do not fit at the end of a line take no space there and do not move to the next.
- A word that is too long for the line is not broken but overflows. The longest word is the `min-content` width.
- An empty Label is one line high and has no width. A browser gives no height to an empty text, nor to the last line of a text that ends in `\n`, so the web backend adds a zero-width space (U+200B) in both cases.

**Clipping.** A ScrollView cuts off what is in it at its edge. `overflow: visible` holds for the containers of every backend: what sticks out of a Row or Column is shown. A control of Win32 is cut off at its own frame, also a Label, whose text the other backends show beyond it; the inspection reports `text_clipped` in all of them. In a Label of AppKit that is narrower than its longest word, the other lines may be as wide as that word, too.

**Rounding.** The core computes in `f32`, a browser in steps of about 1/64 px, so their frames agree to within a tenth of a pixel, not to the bit. Only where a size lies within a few such steps of a threshold may the two come down on different sides of it and differ by more:

- A text that is about as wide as its Label wraps in one and not in the other.
- With `grow` or `shrink` factors below 1, a share that ends exactly on a `min_*` or `max_*` size, or on zero, may count as beyond it. Where the factors of the other items add up to less than 1, this changes how the rest of the line is divided.
- With such factors, limits that fill a line exactly may not all hold. At the smallest width of a Row, where this is the normal case, the core sees to it that they do.

For that it lays out such a Row, one at its smallest width with a `shrink` between 0 and 1, 1/1024 px narrower, and a Row inside it may be narrowed once more. A frame in them can therefore be off by up to 0.002 px: 23.999 where CSS has 24. A backend that measures a text at such a width must give it the height it has at the whole width, or it wraps; the headless and GTK4 backends allow 0.01 px.

A test compares random trees in both and shows each case (`crates/nativane-web/tests/browser/compare.spec.js`).

### Roots

A root is a Window, or a node made one with `add_root`. It has a content area: a `display: flex; flex-direction: column; align-items: stretch; justify-content: flex-start` box without padding. The child of a Window that is no Menu, or a root that is no Window, is the only item in it and fills it: its `grow`, `shrink` and `align_self` have no effect, and it is laid out with `align-self: auto` and `flex-grow` and `flex-shrink` 1 if its `height` is auto and 0 if not. Its `width`, `height` and limits apply, so it may be smaller than the area, at the top left, or overflow it.

The `width` and `height` of a Window are the initial content size; `auto` means the natural size of the content, the height at the chosen width. The first frame settles the size, so it stays open while the Window is invisible, and a size the backend reports for a Window before it has no effect. From then on the platform decides the size. Changing `width` or `height` later requests that size again (`auto`: the natural one). A root that is no Window opens with the size the backend has reported for it, also if that was before `add_root`, or else with its natural size.

All this holds for a Dialog as well, whose size does not depend on that of its owner: it may be larger. The platform keeps it on the screen as it does a Window.

On the web an application is an element in the page, and that element decides the size: the backend ignores `width` and `height` of a Window. That holds for an embedded Window on every platform, but for its natural size (section 6).

A page switches an application off with `inert` on a container of it; the user can then not operate it, and `perform` refuses as for a node that is not shown. The `disabled` attribute of a `<fieldset>` around it does nothing, as the browser does not carry it into the backend's shadow root.

### Core layout

- The core lays out what has been sent to the backend, after the ops of the round, because `measure` asks the real control. Leaves (kinds without children) are measured, containers never, except for the row of tabs of Tabs, whose width by nature the backend is asked for. Nothing invisible is measured but the pages of Tabs that are not shown, and an invisible root is not laid out at all. The backend answers three questions: the `min-content` width, the `max-content` width, and the height at a given width. It does not limit an answer to the available space; the core applies the rules above. Answers are kept until a property changes that the spec marks `affects_size` (`text`, `wrap`, `style`, `options`, `data`), until `invalidate_measurement(node)` says that one is out of date, as the content of a NativeHost has changed, or until `invalidate_measurements()` says so of all, after a change of fonts or scale.
- **What a container keeps for itself** at each edge, such as the room of a scroll bar, the backend says with `insets(node)`. The children get what is left, and it counts in the size of the container, but not in that from which `shrink` counts, as with the border of a control. A frame stays relative to the outer edge of the parent. The answer depends neither on the size nor on the content of the node. It is kept like a measurement, until the property `axis` changes. Asked are only ScrollViews, Lists and Tabs. Those of Tabs depend on their children, so a Tab that comes, goes, is hidden or has another `text` clears them too.
- The frames follow from the tree and the sizes of the roots alone, not from what was shown before. A test resizes random trees there and back.
- `SetFrame` is sent only for a frame that changed. A node keeps its frame until the next one; an invisible node gets none, but what is on a page of Tabs that is not shown does, so that the platform can show it at once. A frame is relative to the parent. A root's frame is the size of its content area at the origin (for a root that is no Window, its own size in that area): the first says which size to open with. Every root gets this first frame, even if the backend has reported the same size before.
- `SetMinSize` gives for each visible root the `min-content` width of CSS, and the height the content needs at the current width, so that the backend can limit resizing. For that height, what scrolls vertically and is measured by its content needs no more than its `min_height`, if it and all around it can get lower. One that fills its container on its axis counts with its 100 pixels. Content that refuses to shrink, with `shrink` 0 for example, may still overflow at this width. The height holds for the width it was computed at: where the platform resizes to a greater width in one step, the backend does not apply it there and, if the root ends up lower than the height of the last `SetMinSize` after the layout at that width, changed or not, asks the platform for that height once. It is sent only when it changes, and is zero until then.
- The backend reports every size the platform gives a root with `resize(root, size)`, also a refusal of a requested size. That size is not sent back, except as the first frame. A root that is no Window and is not as large as its area gets its own frame again after such a report, also if the size is the one it had. Outside a turn and a backend call, `resize` computes the layout and applies the frames before it returns, for platforms that allocate synchronously. Inside, it only records the size, and the turn lays out.

## 6. Native hosting

A NativeHost is a leaf in the layout and contains at most one platform widget. Attaching is backend-specific API (`nativane-gtk` takes a `gtk::Widget`, `nativane-web` a DOM `Element`, `nativane-win32` an `HWND`, `nativane-appkit` an `NSView`), so the core never sees a platform type.

- **Attaching** works from the moment the node exists, also before the turn that creates its control, and at any time after that: in a handler, or in an event of the widget itself. Each backend has two functions, `attach(application, node, widget)` and `detach(application, node)`, which returns the widget. Whether there is one is the capability `native_host`. Without it, and for an application of another backend, they are an error.
- **Ownership:** the host holds one strong reference from attach until detach or destruction; the backend has no other. The application may keep one too. Destroying the node, or the end of the application, leaves the widget without a parent, as it came. What was destroyed before a turn is released with the next one. A window of Win32 has no references: it belongs to the application, which destroys it, and one without a parent is a child of `HWND_MESSAGE`.
- **When:** what the content of a host is changes at once, everywhere. The widgets of the platform may follow a little later. With GTK they always do, with the next iteration of the main loop, because GTK does not bear it inside some of its signals that a widget gets or loses its parent: a widget that `detach` returns, or that the end of the application releases, still has its parent until then. It can already be attached to another host, and an application that needs it free at once can take it out of its parent itself. After `attach`, an `unparent` by the application before that iteration does nothing and the widget still goes in; `detach` takes it back. An application that ends after the loop of the last `run` releases its widgets at once. The web, Win32 and AppKit backends do everything at once; only the reference to a view of AppKit is dropped a little later, once AppKit is done with the event that it is in.
- **Replacing:** attaching while occupied detaches the previous widget first. Attaching the widget that is there already does nothing. If code that runs because a widget comes or goes attaches another one, that one stays.
- **Refused**, with an error and no change: a widget that already has a parent and one that the host is inside of; with GTK also a window, a popover and the control of a node, on the web an element of another document, with AppKit the control of a node, with Win32 that too, a window that is not a child (`WS_CHILD`), and one of another thread.
- **Taken away:** an application that takes the widget out of the host with the means of the platform (`unparent`, `remove()`, `SetParent`, `removeFromSuperview`) has detached it. So has one that destroys a window of Win32.
- **Size:** the widget's own natural size, unless item properties say otherwise. It is measured like every other leaf: the `min-content` width, the `max-content` width, and the height at a width. A widget whose width depends on its height is not supported. It receives its frame like any other node. An empty host has the size zero.
- **Changes of the size:** when the widget asks for another size, the layout follows without the application. GTK tells the backend, which asks for a turn; a browser lays out by itself. The AppKit backend asks the view whenever the loop is about to sleep, and gives it what it wants with the next turn: AppKit tells nobody. The natural size, also the least one, is that of its constraints or its `intrinsicContentSize`, and in a direction in which a view knows none the size that it had when it was attached. A window of Win32 cannot say what size it needs. Its natural size, also the least one, is the size that it has when it is attached, and from then on each that anybody but the backend gives it (`SetWindowPos`): it does not get that size, the layout does.
- **Limits:** the largest size of GTK4 (section 5) limits the control of the host, not what the widget does inside it. GTK gives no widget less than its minimum size, so a widget in a smaller frame sticks out of it. So does a view of AppKit whose constraints need more, and what a view draws beyond its frame, such as the ring around a text field with the focus, is seen.
- **In a ScrollView** the host moves with the content and is cut off at the edge. The wheel goes to the widget first, and to the ScrollView if the widget does nothing with it. Tab scrolls to what gets the focus in the widget, not only to the host.
- **Direction:** the widget has the direction of the platform or the page, not the left-to-right rule of section 5.
- **Styles:** on the web the element stays in the document of the page and is shown through a slot, so the page's style sheets apply to it. What it inherits, such as the font, comes from Nativane. With Win32 a control without a font of its own gets that of Nativane's controls for as long as it is attached, and a control that asks for the colours of a text gets those of the window. A height in a style sheet, or that of its content, is its natural height and gives way to the frame, unless it is a `min-height` or a `max-height`; a width in a style sheet is its natural width, and stays. An absolute position is one in the frame.
- **Hidden, disabled, moved:** the host keeps its widget. With `enabled` false, on the host or above it, the user cannot reach the widget with the pointer or the keyboard: GTK makes it insensitive, which also changes how its controls look, and the web makes it `inert`, which does not. Neither does Win32, where the window around it is disabled, nor AppKit, which has no disabled views: there mouse and keyboard do not reach the view. Moving does not take the widget out of the host, so a page in it stays; a browser loads an `<iframe>` anew when it is detached and attached again.
- **Focus:** the host takes part in tab order at its tree position; focus can enter and leave in both directions. The order inside is the widget's. A widget with nothing to focus is passed over. The host counts as focused while the focus is inside it. A widget that goes with the focus leaves it to nobody, and so does one whose host is hidden, disabled or out of the tree (section 3); a browser does not do that for an `<iframe>`, so the web backend does. An `<iframe>` takes the focus itself, so it is not passed over. With Win32 the rules are those of a dialog: Tab stops at what has the style `WS_TABSTOP`, and goes into a window with others in it if that has `WS_EX_CONTROLPARENT`. With AppKit, Tab goes through what takes the focus from it, which without the setting "Keyboard navigation" of macOS is text and lists alone, in the order of the views or in the one that the application has set with `nextKeyView`. Letting the focus out again is up to the widget: a WebKitGTK `WebView` needs the application's help ([acceptance-m1.md](acceptance-m1.md)).
- **Giving the focus:** `focus` and the action `focus` give it to the widget, or, if that takes none, to the first thing in it that does. If the focus is inside the host already, it stays where it is. An empty host and one with nothing to focus cannot take it, nor can one that is hidden or disabled: for the application that is no error and nothing happens, the inspection refuses and says why.
  - With GTK the order is that of the widget tree. What is hidden, insensitive or `can-focus` false is passed over with all that is in it. A widget goes into the host from the main loop, so a focus given before that, as in the turn that attaches it, follows once GTK has it, also while the interface is built. A `focus` on another node in between wins, and so does the user: in a window that has been shown, nothing happens if the focus has gone to another widget meanwhile.
  - On the web each element is asked in the order in which it is shown, open shadow roots and slots included, until one takes the focus, also one that Tab does not reach (`tabindex="-1"`). A custom element with `delegatesFocus` passes it on itself, and an `<iframe>` takes it. Not found is what is in a closed shadow root without `delegatesFocus`, and what an element makes only later, such as a custom element that is not defined yet.
  - With AppKit it goes to the first view that accepts it, in the order of Tab, also one that Tab does not reach without that setting. What is hidden is passed over with all that is in it.
  - With Win32 it goes to the first window with the style `WS_TABSTOP`, in the order of Tab. What is hidden or disabled is passed over with all that is in it. In a Window that is not in front, it has the focus once the user turns to that.
- **Values:** what the widget shows is up to the application. `follow` of a binding has it follow a signal (section 10).
- **Events:** events inside the hosted widget belong to the application, not to Nativane. A control of Win32 tells most of them to its parent, which is a window of the backend. That sends these messages back to the control, with `OCM__BASE` added to their number, as the containers of ActiveX controls do. Some controls, such as text fields and most of the common controls, tell the window that they were made in, not the one that they are in. `nativane_win32::control` makes them in one that passes this on. What such a control tells that the application has made with `HWND_MESSAGE` for its parent reaches nobody, and one made in a window of the application tells that window.
- **Threads and scale:** UI thread only; the backend converts frames to the widget's units.
- **Inspection:** the host appears in the tree with the platform type name of its content, which is the name of the class for a window of Win32 and a view of AppKit. What the application tells of the widget is shown too, next.
- **What the application tells of the widget,** for an agent, as nobody else knows it. All of it is optional, and the user sees none of it:
  - `kind_name`, what kind of control it is, such as "Rating", and `value`, what it shows, as a text. Both are properties, so they take a signal. The backend is not told of them.
  - `parts`, a function that returns the places in the widget that have a name, such as the bars of a chart: each with the name, a text for people and a frame in the host, in logical pixels. It is asked for a request of the inspection that tells of the node (`tree` and `issues` tell of every host) and to find the part that is clicked, and never else, so nothing has to be said when the parts change, and they cost nothing while nobody looks. It only computes, like the functions of records (section 4). A part without a name, one with the name of another or with a frame that is none is left out and is an issue.
  - the events `set_value`, with a text, and `click_part`, with the name of a part that there is. Only an agent causes them, and the application does what it does when the user chooses that value or clicks there. The core stores no value: the application sets its own, which `value` follows.

The headless backend has no widgets. A test can give a host a stand-in with a type name, a minimum width, a natural size and whether it takes the focus; it does not report `native_host`.

### The other direction

An application that exists already, with windows and a loop of its own, can take a part of its interface from Nativane ([ADR 0034](adr/0034-embedded-windows.md)). What it shows there is an **embedded Window**: a Window like any other, whose content is in a widget that the application puts into its own window. An application of the web in an element of a page has always been one, and `mount` takes that element. With GTK4 the application gets a `gtk::Widget`, with Win32 an `HWND`, with AppKit an `NSView`. What follows holds for all three, but for what is said of Windows and macOS below.

- **Starting:** `start` builds the interface as `run` does, with the same errors, starts the inspection, runs the first turn, so that the widgets know their sizes, and returns. The loop of the application around it runs the turns, so posted work, Senders and `follow` go on as always; Nativane never runs a loop there. The end of the last root, or `quit`, ends the Nativane application alone. Rust, C++, Python and Go have it, and C (section 8).
- **The widget:** `nativane_gtk::widget(application, window)` makes the Window an embedded one and returns its widget, the same one each time. It has to be called before the turn that would show the Window, so while the interface is built, or in the handler that makes the Window. Later it is an error, as is any other kind, and a Window whose widget is gone. One application can have several embedded Windows, and Windows of its own next to them; and a process several applications.
- **Ownership:** the widget belongs to the application around it, which puts it where it likes, moves it to another window, hides it and lets it go. The backend holds no reference to it. What is in it belongs to Nativane. Over the C ABI, where the caller gets a bare pointer, the widget keeps itself until it has a parent for the first time, or until the Window has gone (`widget_to_place` of the backends for GTK4 and AppKit).
- **The end, from either side:** when nobody holds the widget any more, as after the end of the window that it is in, the Window closes in the next turn: `closed` runs, `close_requested` does not. When the Window goes first, or the application, the widget stays where it is, empty and with the size zero, from the next iteration of the main loop on. The handle that `start` returns has `quit`, which also runs the turn, so the handlers of `closed` have run when it returns, unless it is called inside a turn. An application that ends its loop calls it before that.
- **Size:** the application around it decides. The widget asks for the least and the natural size of its content, as a control does, for any width, and asks again when the content changes, in both directions. `width` and `height` of the Window replace the natural size, so they are what it opens with where there is room. In less than the least size the content overflows (section 5) and is cut off at the edge of the widget.
- **Focus:** Tab goes from the window around it into the tree at the place of the widget, through it in the order of the tree, and out again, in both directions. A Window that is embedded does not take the focus when it is shown. `focus` works, and takes it from a control outside.
- **Keys** go to the tree while the focus is in it. Enter does there what it does in a Window: it presses the primary button, and never the default button of the window around. Escape that no control takes, and every shortcut of the window around, get there, but for Enter alone, which with GTK4 ends in the tree if no widget takes it; with a modifier it goes on to the window around, where it presses no button and may be a shortcut.
- **Look:** the background is that of the window around it. Fonts, colours, dark and scale are those that the widget has at its place, and the tree is measured again when they change or the widget moves.
- **Dialogs** and Messages opened over an embedded Window, and dialogs for files, are over the window that its widget is in, and block all of it and no other: while something is over it, a window without a `gtk::WindowGroup` has one of its own. A dialog for files that a portal shows is different: GTK blocks with it the windows that have no group, the one around among them ([ADR 0028](adr/0028-dialogs-for-files.md)). While the widget is in no window, or on a page that is not shown, neither are Dialogs and Messages, and `perform` refuses in them as for `Hidden`; they come back with it. With GTK4, Dialogs over two embedded Windows in one window are modal in one group, so the user can operate only the one that has come last. `perform` refuses in the other one, and in the other embedded Windows of that window, with the reason `covered` by that Dialog, and in another application as for a node that is `Disabled`.
- **A modal window of the program,** with GTK4, keeps the user from the window around if it is in the same `gtk::WindowGroup` as that, or both are in none: while it is shown, `perform` refuses what is in an embedded Window and over it as `Disabled`. One of another group does not count, nor does one that the window around is transient for, directly or not, as GTK lets the user in there. If the window around is modal itself, only a modal window that is transient for it counts, as GTK does not tell which of two has the grab. A Dialog is kept from by a modal window of its group that is shown after it, though not by one that was there before and is hidden and shown again, or that is transient for it. A dialog for files that is behind a later Dialog or modal window is not refused, as the core answers it without the backend.
- **Menus** of an embedded Window are not shown and their shortcuts do nothing, as without the capability `menus`: the menu bar belongs to the window around it. Context menus work.
- **`enabled` and visibility of what is around it:** in a widget that the application has disabled, the user can operate nothing, and `perform` refuses as for a node that is `Disabled`. Where it is not shown, `observe` gives nothing, and `perform` refuses as for a node that is `Hidden`. No property changes. `visible` of the Window hides its content, and the widget then asks for no room.
- **Closing:** nobody can ask an embedded Window to close but the application itself, with `close`. `title` names it for screen readers, if it has no `accessible_label`.
- **Inspection:** it is a root like others, with its frames relative to itself. The rest of the window around it is not in the tree, nor in a picture, which has no background. `resize` and `close` are `unsupported`: the application around it does both.

**On Windows** this is different, as a window of Win32 is not a widget of GTK:

- **Starting:** any loop runs the turns that gets and dispatches the messages of the whole thread, a loop of Windows too, such as that of a message box. A hook of the thread (`WH_GETMESSAGE`) finds the keys of the tree and of the Dialogs over it, about which such a loop knows nothing. The windows have the awareness of the scale that the thread has when `start` is called, and Windows lets them only into one that was made with the same.
- **The widget:** `nativane_win32::widget(application, window)` returns a child window whose parent is `HWND_MESSAGE`, with the natural size of the content after the first turn. The application moves it with `SetParent`.
- **Ownership and the end:** a window has no references. It ends with the window that it is in, or with `DestroyWindow`, and then the Window closes. When the Window goes first, the application destroys what is left; until then it keeps its place and shows the background around it. A loop that `PostQuitMessage` ends still runs the turn with `closed`, if the window was destroyed before.
- **Size:** Windows asks no window what size it needs. `nativane_win32::sizes(widget, width)` answers the application, in physical pixels, and when an answer has changed, the window around gets a `WM_NOTIFY` with the code `SIZE_CHANGED`. The content has its new frames before the call returns that gives the widget another size.
- **Focus:** Tab is what the loop makes of it. If it calls `IsDialogMessage` for the window around, Tab goes into the tree and out again, at the place of the widget in the Z order; `SetParent` puts it in front of all others. In a loop that does not, no Tab leads from one control of the application to the next either, and in the tree it goes around. A window that Tab is to pass on its way in needs `WS_EX_CONTROLPARENT`.
- **Keys:** the arrows stay in the tree, too. Enter with Ctrl or Alt goes on to the application, which may have a shortcut for it; only Ctrl+Enter on a Button that has the focus presses that, as in a Window of its own.
- **Look:** the background is one colour: the one that the window around has at the corner of the widget when it is asked to erase its background (`WM_ERASEBKGND`, `WM_PRINTCLIENT`). The Windows of an application are dark where that is dark, as the window around the one that was embedded first has it, whatever the user has chosen: the application around decides what it is. A contrast theme has its own colours. A window passes on no font, so that is the one of the user, as in a Window of its own.
- **Dialogs** are owned by the window around and disable it. Windows destroys what a window owns with it. Dialogs over two embedded Windows in one window can both be operated, and it is free once both are gone. The other embedded Windows in a window with such a Dialog are behind it: `perform` refuses there with the reason `covered`, and in one of another application as for a node that is `Disabled`. If the application moves what an embedded Window is in to another window and destroys the old one before its loop has run, Windows destroys its Dialogs and Messages with that one, and they close.
- **`enabled` around it:** Windows keeps the input from what is in a disabled window, and the controls do not look disabled.
- **Inspection:** a picture has the background, as every control draws it with itself.

**On macOS** this is different:

- **Starting:** the run loop of the main thread runs the turns in all its common modes, so also in those of a modal window, an open menu and a border that is dragged. `NSApplication` keeps its delegate, its activation policy and its menu. The keys and clicks for the tree are found with a local monitor of `NSEvent`, so they have to come through `sendEvent:` of `NSApplication`, as in every usual loop; a Dialog needs nothing.
- **The widget:** `nativane_appkit::widget(application, window)` returns an `NSView`. While it is in no other view, it has the natural size of the content as its frame. A view that is only in an `NSTabViewItem` that has never been selected is in none: over the C ABI the library keeps it until then, so the end of the window around does not close the Window, and the program calls `quit`. In Rust, `Window::widget` returns `None` with an error that it reports, such as on another thread than the main one, which alone has views.
- **The end:** a window that the program closes and still holds keeps its views, so the page stays too, and is `Hidden`. When `NSApplication` ends the process (`terminate`), the application ends before, as with `quit`: `closed` runs, unless a handler of the application itself has called `terminate`, as nothing runs after that. A program that ends its loop with `stop` calls `quit` before. While a Dialog is open, `terminate` does nothing, as AppKit refuses it for a sheet; with a dialog for files it ends the process.
- **Size:** Auto Layout asks for it. The natural size is the `intrinsicContentSize` of the view, at the priority 250, below that with which a window keeps its size; for the least one there are constraints at 750, as for a control. Auto Layout cannot ask for the height at a width: the view says the one for the width that it has, and has AppKit ask again when it gets another one. A view that the program places with frames tells nobody that its content needs another size, as no control of AppKit does; the program asks `intrinsicContentSize`.
- **Focus:** Tab follows `nextKeyView` of the program: what is linked to the widget leads into the tree, and what the widget is linked to comes after it. In a window that finds its order itself (`autorecalculatesKeyViewLoop`), the widget has its place in that, and in it the order is that of the tree. With nothing after the widget, Tab goes around in it. As everywhere on macOS, Tab stops at Buttons only with the setting "Keyboard navigation".
- **Keys:** Enter with a key that is held goes on to the application.
- **Look:** a primary Button has the accent colour. The default button of the window around stays the one of the program.
- **Dialogs** are sheets, and AppKit shows one sheet of a window at a time. A Dialog over an embedded Window waits while another sheet of the window around is there, of the program or over another embedded Window; until then it is not shown, and `perform` refuses as for `Hidden`. A sheet keeps the user from all of the window: what is embedded there refuses as `Covered` by the Dialog, also if that was opened over another embedded Window of the same application, and as `Disabled` behind a sheet of the program or of another application. When the program takes its window off the screen, the Dialogs go, and come back with it.
- **A modal window of the program,** as that of `runModal` of an alert or a panel, keeps the user from the window around, unless that has `worksWhenModal`: meanwhile `perform` refuses what is in an embedded Window and over it as `Disabled`, and no key or click there is for the tree. AppKit keeps the mouse from such a window before a monitor of `NSEvent` sees it.
- **`enabled` around it:** AppKit has no disabled views, so there is nothing to follow.

The headless backend has no widgets, and embeds nothing.

## 7. Inspection

Inspection is part of the core, not an add-on. The protocol is JSON-RPC 2.0, one message per line, without batches and notifications: every request has an `id` and gets one response. A request has the members `jsonrpc`, `id`, `method` and `params` and no others, and `params` may be left out if the method needs none. An `id` is a string or a whole number of up to 64 bits, written without fraction or exponent; with any other the request is refused with -32600 and `id` null. A number that no 64-bit float holds, such as `1e999`, is meant to make the whole message unreadable: -32700 and `id` null. The JSON Schema of all messages is [inspection.schema.json](inspection.schema.json); it is generated from `nativane_inspect::protocol`, and a test keeps it up to date.

| Method | Result |
|---|---|
| `tree` | all roots with their nodes, the backend with its capabilities, and the program's name |
| `node {target, rows?}` | one node with its subtree; `rows` asks for other rows of a Table than those in view |
| `issues` | all issues in the application, each with the `id`, `path` and `kind` of its node |
| `action {target, action, value?}` | performs the action; `node` as it is afterwards, `null` if it is gone |
| `screenshot {target?}` | `png` in Base64, if the backend has the capability; without a target the only root |

```json
{
  "id": "submit", "path": "main/column[0]/button[1]", "kind": "Button",
  "visible": true, "enabled": true, "focused": false,
  "frame": [20, 180, 120, 32], "window_frame": [20, 180, 120, 32],
  "properties": { "text": "Submit application" },
  "issues": [
    { "type": "text_clipped", "required_width": 142, "required_height": 32,
      "actual_width": 120, "actual_height": 32, "message": "The text needs ..." }
  ],
  "children": []
}
```

In a ScrollView, `frame` does not change by scrolling, and `window_frame` is where the node really is, so it may lie outside the window. A Dialog that is open is one of the `roots`, after its owner, with the member `owner`: the path of that. A node of which nothing is in view has the member `out_of_view`: `true`; its `visible` stays `true`.

A NativeHost with a widget also has `content`, the platform's name of its type, such as `GtkDrawingArea` or `my-element`. If the application tells its parts (section 6), it has `parts`, each with `name`, `text`, `frame`, which is relative to the host, and `window_frame`; at most 1000, and `more_parts` is the number of the others. A part is no node and no target.

A node that a Label names has the member `name`, the name that the Label gives it. It is left out if the node has an `accessible_label`, which is among its `properties`. The Label has the path of the node as its property `names`, unless that is in no window.

`visible` and `enabled` include the ancestors. `properties` has the node's own values that differ from the default, and always the one the user edits. Of `bytes` they have only the number, as `{"bytes": 5120}`. Frames are those the platform really shows (`observe`), not those the core asked for, rounded to hundredths, and `null` for a node that is not shown, and for a Menu and what is in it.

**Drawing.** An answer tells of what the platform shows after the last turn. A Table that still lacks texts of rows in view, or a List that lacks the rows, does not show it yet, so the answer waits for them too, and is `outdated` if they do not come in time. A platform such as GTK lays out and draws only with its next picture, so the answer waits for that: `tree` and `issues` for the picture of every window, `node`, `action` and `screenshot` for that of the window with the node. This holds from the first request on. Several requests can wait at once, and each answers with the application as it is by then: after a change by another request, or by the application, it waits for the picture of that, and if its node is gone, it says so. An application that changes something for every picture is answered with one of the next pictures, together with the tree of the turn that the picture shows.

A picture may not come, because the window is minimized or on another workspace. One second after the application has settled the answer comes with what there is, and with the member `outdated`: `true` at each node in `roots` whose window has not been drawn since the last change, at the node in the answer of `node` and `action`, and in that of `screenshot`; for `issues` the list of the paths of such windows. The frames, the focus and the picture may then be from before the change, and issues about frames may be wrong. Without the member they are not. The tree and the properties are never outdated. A window that has been drawn since the last change is not waited for, nor is one that is hidden by the application, whose nodes have no frame. A window that has never been drawn has no picture, and `screenshot` refuses with `not_ready`.

**Targets.** A target is an id or a path. A path starts with the id of the root and goes on with `kind[n]` for each level, where n counts from 0 the siblings of the same kind. A root whose id is empty, used by another root, or contains white space, a control character, `/`, `[`, `]` or `"`, is `window[n]` instead. A target that fits several nodes, as an id or as a path, is an error that lists their paths. A target that starts with `/` can only be a path; a path that is also the id of another node is reported in this form. So every reported path names exactly its node until the tree changes.

**Rows.** A Table has the member `rows`: `count`, how many it has; `first`, the place of the first one in view, counted from 0; and `shown`, those in view, each with its `key`, its `cells`, one text for each column, also for one that is not visible, and `selected`: `true` if it is. They are what the backend was last sent, and in view is what it reports. `node` with `rows: "500-599"` tells of those rows instead, wherever the view is, at most 1000, read from the application at once; a range that reaches past the end is cut. Another form is -32602, and a node that is no Table is `unsupported`. A TableColumn has the frame of its header. A Table needs an `accessible_label`, and columns that are wider than it are no `overflow`, as the user can scroll to them.

A List has the same member, but its rows are nodes, so `shown` has the `key` of each and its path as `node`, and no `cells`. A row for which there is no node has no path. All rows that exist are among the `children`, also those around the view, which are `out_of_view`; an action on a node in one scrolls there first. A row that is far away is no node and cannot be a target: `scroll_to` with its key brings it. `node` with `rows` tells the keys of others.

**Menus.** A node with a context menu has the member `context_menu`: that Menu as a node, which is none of its `children`. Its path is that of the node and `menu[0]`, such as `main/table[0]/menu[0]/menu_item[0]`. Its shortcuts are never a `duplicate_shortcut`, and it needs no name itself. The command prints a Menu in one line, with the number of its items without Separators, and `node main/menu[0]` prints these. `click` on a MenuItem chooses it as the user does, while its Menu is closed. A MenuItem with neither `text`, `role` nor `accessible_label`, and a Menu without a `text` or `accessible_label`, is a `missing_accessible_name`.

**Actions.** `click`, `set_value` (with `value`), `toggle`, `submit`, `focus`, `scroll_to`, `close`, `resize` (with `value`). They go through the platform control so that the real signal path is tested. `set_value` takes a string for a TextInput, a TextArea, which may have line breaks, a Select and a RadioGroup, and a number for a Slider; a value of another type is -32602. For a Select or a RadioGroup it is the text of an option, and any other, also `""`, is refused as `failed`: the user cannot choose it either. The properties of a node have `options` as a list, and the command shows the first twelve of them. For a Table `set_value` is the keys of the rows to select, a list of strings, or one string for one key, and an empty list selects none. A key that no record has, and more than one without `multiple`, are `failed`, and nothing changes. `submit` is `failed` while no row is selected. `click` on a TableColumn is a click on its header, `failed` if the application does not hear it. A Slider takes a number as a user could choose it: one outside the limits is refused, with the limits in the message, and one in between goes to the nearest allowed one. `change` is sent if that moves what is shown.

`scroll_to` scrolls the ScrollViews around a node as `scroll_into_view` does; for a node that is in none it is `unsupported`. With a `value`, a key, it scrolls a Table or a List until the row of that record is in view; a key that no record has is `failed`. Any other action on a node that is out of view scrolls there first, as a user would have to, but not one that its kind does not have. Only the platform knows whether something in a NativeHost takes the focus, so `focus` scrolls to one also if it is then refused. `screenshot` of a node that is partly in view shows that part, and refuses one that is out of view: a picture must not change what is shown.

`resize` does what a user does with the border of a window. Its `value` is the size of the content area in logical pixels: `400x300`, `400x`, which keeps the height, or `x300`, which keeps the width. A number is digits with or without a fraction and above 0; anything else is -32602. The platform decides what the window gets, never less than its content needs, and the frame in the answer says what that is. No property of the application changes, and a later change of `width` or `height` requests a size as before (section 5). Only a Window or Dialog that is visible can be resized: any other node, also a root made with `add_root` and an embedded Window (section 6), is `unsupported`, and so is every one on the web, where the page decides the size of a Window and nothing can be dragged at a Dialog. A platform that rounds, such as GTK to whole pixels, or that has a largest size does so here too.

Every action but `scroll_to` on a node in a window behind a Dialog or a Message is refused with the reason `covered`, and the message names the one in front.

`set_value` on a NativeHost takes a string, and `click` on one needs a `value`, the name of a part. Both go to the application, as `set_value` and `click_part` (section 6), and are `unsupported` if it has no handler for them. A part that is not there is `failed`, and the message names those there are. If the answer finds `value` neither another one than before nor the one asked for, that is no error, as the application may take the new one later or not at all. The answer then has `value_unchanged`, which is left out otherwise: the value that the host still has. The command and the tool say in a line that it is still that, and to look again. A host tells a value if its `value` was ever set or bound, also to an empty one; one that was not is not judged. Keys and the pointer at a place in the widget are to be actions of their own.

`click` on a Message needs a `value`, the button: `confirm`, `reject` or `cancel`. Without it, or with one that is not there, the answer is -32602 and names those there are. The properties of a Message always have `confirm`, also with its default.

**Dialogs for files are answered beside the platform.** That of macOS is drawn by another process, and the others change with each version, so nothing in the application can operate them. `set_value` on an OpenDialog or a SaveDialog has the core report the path as if the user had chosen it, and the dialog of the platform goes with the node. The value is a path, or for an OpenDialog also a list of them, several only with `multiple`. It should be a full path, as that of the platform is; the core checks only that it is not empty, as whether a file exists is the application's business. `close` cancels. Its `frame` is 0 by 0, as the platform does not tell the size, and `screenshot` refuses it. This is the one place where an action does not go through the control.

**Turns.** Every request first runs the turns that are pending. What was posted before a request is therefore done when it is answered or acts, and may have made the node that it is about. An action is then performed, and answered when no turn is requested any more. After `resize` the inspection then asks for a drawing and runs the turns once more, as a platform may find only there that the window has to grow to the height that its content needs at the new width. Of the pending turns and of those after the action, the first error of each counts. The action has been performed nevertheless, and `turn_error` tells of both; if the action is refused, the message of the error tells of the pending one. The other methods have no member for it.

A request runs up to ten of these turns itself, for about the time that one has for posted work (section 3), so that an application that settles at once answers at once. If there is more to do, it leaves the turns to the platform's loop and goes on when none is requested any more. Meanwhile the platform handles events and draws, and the requests that came later wait behind this one, so all take effect in the order in which they arrived. How many turns that takes says nothing: work that ends and work that never does, because an application posts to itself in every turn or threads post more than it gets done, look the same. So there is a limit of time, 5 s for each request, before and after the action together. After that the request goes on with what there is. The action itself is complete then, as its input goes before what was posted; `turn_error` says that the application has not settled.

A request that waits like this, or behind one that does, is dropped, without its action if that is still to come, once the client has closed the connection: nobody would get the answer, and the later requests should not wait for it. A client that has only closed its sending side, as `nc` does at the end of its input, still gets the answer. Linux and macOS tell the two apart; elsewhere, so on Windows, the request stays.

If the application ends while a request waits, nothing that has not been done yet is done, and the answer is -32005. A request that has already performed its action still tells what came of it, as that action may be what has ended the application.

The errors also reach the platform's loop. It has those of the turns that it runs itself. Of the turns that the request runs, it gets the first error with the turn that the request follows and, if there are two, the second with a turn of its own. A turn has one error, so either is dropped if it arrives with a turn that has already failed by itself, and the loop does not get the second if the application ends first. The client is told all the same.

**Errors.** Besides those of JSON-RPC (-32700, -32600 to -32603):

| Code | Meaning |
|---|---|
| -32001 | no node has the target |
| -32002 | the target fits several nodes: `data.paths` |
| -32003 | the application cannot do this: `data.reason` is `hidden`, `covered`, `disabled`, `unsupported`, `not_ready` or `failed` |
| -32004 | no answer in time; the message says whether the request may still take effect |
| -32005 | the application is ending |
| -32006, -32007 | message too long, too many clients |

**Issues.** Only nodes that are shown have issues. A defect is reported once.

| Type | When |
|---|---|
| `text_clipped` | the content of a Label, Button, TextInput, Checkbox, Toggle, Select or RadioGroup is more than one pixel larger than its frame |
| `overflow` | a node sticks out of its parent by more than one pixel; once for each parent and side, at the child that sticks out furthest. A node that `zero_size` reports is left out, and so is what sticks out of a ScrollView along its axis, where the user can scroll to it |
| `zero_size` | a control (Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Select, a RadioGroup with options, an Image with a picture), a Label with a text, a NativeHost or a ScrollView with something in it is less than one pixel wide or high; `text_clipped` is then left out. The message for a NativeHost says if nothing is attached |
| `duplicate_shortcut` | several items of a Window that can be operated have the same `shortcut`; at the first one, with the paths of all |
| `duplicate_id` | several nodes have the same id; at the first one shown, with the paths of all, also of invisible ones |
| `wrong_parts` | the application tells of parts of a NativeHost without a name, with the name of another one, or with a frame that is none; the others are shown |
| `broken_image` | the `data` of an Image is no picture that the platform can show, or there is no memory for it; the message says why |
| `missing_accessible_name` | a control has neither `text` nor `accessible_label`, and no Label with a text names it; a placeholder or value is not a name |
| `frame_mismatch` | with core layout, a number of the frame differs by more than one pixel from the one the core has computed |

**Security.** Inspection gives full control of the application. It is compiled in by a cargo feature, which the library of the C ABI has by default (section 8), and even then stays off unless the environment variable `NATIVANE_INSPECT` is `1` when the application starts it. There is no TCP listener. On the web the transport is a function of the page, below. Elsewhere, also on Windows (from Windows 10 1803), it is the Unix socket `<pid>.sock`, which nobody can reach from another computer:

- It is in a directory of the user, below. The system limits the path to about 100 bytes; a longer one is an error.
- Applications and clients refuse a directory whose path is not absolute, that is a link, belongs to someone else or is open to others.
- It is removed when the server is dropped, which answers the requests that still wait for the application with -32005. Applications and clients remove a socket at which nobody listens and whose process is gone, under a lock on the directory.

On Linux and macOS the directory is `$XDG_RUNTIME_DIR/nativane`, or `nativane-<user id>` in the temporary directory if that variable is not an absolute path; an empty or relative `TMPDIR` is refused. It has mode 0700, the socket 0600. A directory whose parent lets others replace it is refused too. Everything is checked through an open handle of the directory, and the application listens only once its socket has turned up in there. On Linux both sides also check the user of the other process.

On Windows it is `%LOCALAPPDATA%\nativane`, or `AppData\Local\nativane` in the user's profile if that variable is not an absolute path ([ADR 0016](adr/0016-inspection-on-windows.md)):

- An application makes it with an access list for the user, the system and the administrators only, which each file in it takes over when it is created. A directory in whose list anybody else is allowed anything is refused, and so is one that belongs to anybody else, one that is a junction, and one that is not on a disk of this computer.
- While an application or a client has it open, neither it nor a directory above it can be renamed or deleted, so what was checked is what is used. This also holds for the user, for as long as an application is inspected.
- An application that runs as administrator uses the directory `nativane-elevated` next to it. That has the same list and also the integrity level "high" from its creation on, and so has each file in it. So the user's normal processes cannot connect to these applications, nor change, replace or remove a socket. Applications and clients that run as administrator refuse the directory if the level is missing or lower, since a normal process has then made it, and the message says to remove it.
- A client that runs as administrator looks into both. Under the number of an application that it has found in `nativane-elevated` it reaches that application and nothing else; it looks there first, so one that starts at that very moment is not found there yet. What it finds in `nativane` may be any process of the user, whatever name and titles it gives, and gets to read what the client sends. A normal client only sees which processes in `nativane-elevated` are alive, and that they do not answer it.
- A normal process can still get in the way of the inspection, but not into it: if it makes the directory first or holds the file `lock`, applications that run as administrator do not start with the inspection.
- "As administrator" is every integrity level from "high" on. Where all processes of an account have it, as for the built-in administrator or without user account control, the applications and the clients all use `nativane-elevated`. A process below "medium", such as one in a sandbox, or between "medium" and "high" can neither inspect nor be inspected.
- The file `lock` in each directory stays, as Windows cannot lock a directory.

The transport has a thread for each connection, which hands requests to the UI thread with `follow_turns`. The UI thread never waits for a client, for the application to settle or for a picture, except that an ending application gives the answers under way one second. The limits are constants in `nativane_inspect::limits`: 1 MiB for a request, 16 clients, 60 s to send a request, 30 s to read a response, 30 s for the application to answer, and of those 5 s for it to settle and then 1 s for the platform to draw.

**On the web.** `window.__nativane__(message)` takes one message as a string and returns a promise of the response, also a string, for whoever controls the page, such as Playwright. The promise is never rejected: what is not a string or not JSON is answered with -32700.

- A page has no environment, so its global variable `NATIVANE_INSPECT` takes the place of the variable. The function exists only in builds with the feature, and only if the variable is `1` when the application starts. An address, a form or stored data cannot switch it on. Only a script of the page can, and such a script can already do everything in the page that the inspection could.
- The function belongs to one application. If the name is taken when an application with inspection starts, the start fails.
- It is taken off the page when the application ends. Requests that wait then, and those of a caller that has kept the function, are answered with -32005.

### The command

`nativane` is the client for a terminal, made for coding agents as much as for people: `tree`, `node <target>`, `issues`, `click`, `set-value <target> <value>...`, `toggle`, `submit`, `focus`, `scroll-to <target> [key]`, `close`, `resize <target> <width>x<height>` and `screenshot [target] [--output <file>]`; `mcp` serves [the same as tools](#the-tools). It speaks only the protocol above. Results go to stdout, everything else to stderr, and it never prompts.

- With one running application it uses that one. With several it lists them and `--pid <pid>` chooses.
- By default the output is one line for each node (target, kind, type of the hosted widget, text or value, frame as `x,y widthxheight`, states) or for each issue (target, type, message). `--json` prints the result of the method on one line.
- A target is printed as the id if that names the node alone, and else as the path, quoted where a shell needs it, so that it can be pasted back. The quotes are those of a POSIX shell, also on Windows, where Git has one.
- A node that is out of view has the state `out-of-view`.
- A NativeHost with a `kind_name` has that in place of its kind and of the type of the widget, and its `accessible_label` behind it. Below its line is one for each part: `part "<name>": "<text>"  x,y widthxheight`, with the place in the host. `click <target> <part>` clicks on one.
- Below the line of a Table is one for each row in view: `row "<key>": "<text>", "<text>"`, and `selected` if it is; the line of the Table tells how many rows there are and which are shown. `node <target> --rows <first>-<last>` prints others, at most 1000.
- `set-value` on a Table takes the keys of the rows to select, one argument each; keys of which one starts with `-` go behind `--`.
- A Window whose frame is not as wide or high as it asks for has the state `sized-by-platform` if the backend is without `multiple_windows`: the platform decides that size (section 5), and it is no defect.
- An answer that is `outdated` is printed like any other, with a note on stderr that names the window and says what to do. The exit code is the same.
- Every character of the application that has no visible shape of its own, or that steers the output, is written as an escape, in JSON as a `\u` escape, and in a target byte by byte so that it can be pasted back in any locale. Unicode's properties decide: the general categories C (controls, format characters, unassigned, private use) and Z (separators and spaces) apart from U+0020, and `Default_Ignorable_Code_Point` (such as fillers and variation selectors). So an application cannot drive the terminal, and no two quoted values look the same because of what cannot be seen. The text of a message is not quoted, and its own backslashes stay as they are. The messages about a wrong command line repeat its arguments with the same escapes.
- `node` adds the other properties that differ from the default: `enabled=false` or `visible=false` there is the node's own, the states `disabled` and `hidden` alone come from a parent.
- `set-value` on a Slider takes a number; anything else is wrong usage.
- `set-value` on a Checkbox or Toggle takes `true` or `false` and toggles it if it differs, because a user cannot set a check mark or a switch otherwise; if it is not as asked afterwards, the command fails and does not try again.
- `resize` prints the line of the window like the other actions; its frame is the size it got. A size that is not written as the protocol takes it is wrong usage.
- `screenshot` writes the PNG to the file or to stdout, never to a terminal, overwrites a file only with `--force`, and writes it whole or not at all. A file that is overwritten keeps its mode, on Windows it gets the access list of a new file; of a symbolic link, the file that it points to is overwritten and the link stays; what is no regular file, such as a pipe or a device, is written to as it is, and never if it is a terminal. If no node has the target and it looks like a file, the message says how to name the file.

| Exit code | Meaning |
|---|---|
| 0 | success |
| 1 | `issues` has found issues |
| 2 | wrong usage: the command line has to change, also to choose among several applications |
| 3 | failed: no application, no such node, a refused action, a `turn_error` or any other error |

### The tools

`nativane mcp` is a server of the [Model Context Protocol](https://modelcontextprotocol.io/) on stdin and stdout, so that a coding agent uses the inspection without a shell. It is built with the official Rust SDK and the cargo feature `mcp` of `nativane-cli`, which is on by default; without it the command is less than half as big. Nothing but the protocol is written to stdout, and the server ends when stdin closes. Starting and stopping an application is not part of it.

| Tool | Arguments | As the command |
|---|---|---|
| `apps` | | the list of the running applications: process id, program, titles |
| `tree` | `pid?` | `tree` |
| `node` | `target`, `rows?`, `pid?` | `node`, with `--rows` |
| `issues` | `pid?` | `issues` |
| `screenshot` | `target?`, `pid?` | the picture, as an image |
| `action` | `target`, `action`, `value?`, `pid?` | `click`, `set-value`, `toggle`, `submit`, `focus`, `scroll-to`, `close`, `resize` |

All but `action` are annotated as read-only. The actions are one tool with the names of the protocol, because a tool for each would repeat the same arguments in every conversation; the list of the tools is kept below 3000 bytes.

- A tool answers with one text: what the command prints to stdout and then what it says on stderr, with the same escapes, such as the note about an `outdated` answer. `issues` that finds some is no error. There is no structured content.
- What makes the command fail with exit code 2 or 3 is a result marked as an error (`isError`), with the same message and advice, which name tools and arguments instead of subcommands and options. Arguments that do not fit are answered as the SDK does, and so is an unknown tool, with a protocol error.
- A target is not read by a shell, so it is printed as it is, such as `main/column[0]`. One with a space, a quote, a backslash or a character that is written as an escape is printed as a JSON string, which can be copied into the arguments as it is.
- Calls run one after the other. They take effect and are answered in the order in which they arrive, so that a value is set before the click that follows it, also if both are sent at once. `ping` does not wait. A call that is cancelled while it waits is not run, and an action that has not begun when stdin closes is not run; such a call does not wait for its turn to be answered, as an error.
- `value` is a string; `true`, `false` and numbers are taken as their text. For `set_value` on a Table it may be a list of keys.
- `set-value` is taken for the action `set_value`, and a `pid` may be written as a float without a fraction.
- Every call looks for the application anew, since an agent restarts it after each change. `pid` chooses among several, by the same rule as `--pid`.
- The server has to find the sockets where the application puts them. Some agents give a server only a few environment variables; then `XDG_RUNTIME_DIR`, or `TMPDIR`, has to be in the server's configuration, or `LOCALAPPDATA` on Windows if the application has another one than usual.

## 8. C ABI

The crate `nativane-ffi` makes a shared and a static library with a C interface. Its users are the generated bindings of the other languages (section 10) and programs in C. The header is `crates/nativane-ffi/include/nativane.h`, with `nativane_gtk.h` next to it for widgets of GTK, `nativane_win32.h` for windows of Win32 and `nativane_appkit.h` for views of AppKit. The headers and the exported functions are generated from one list, `nativane_bindgen::c_abi`, which follows from the API spec, and which the generator of a binding reads too. The reasons are in ADR 0011 and, for signals and failures, ADR 0012.

```c
nva_app app = nva_app_new(NVA_ABI_VERSION, "org.example.Hello", NVA_STRLEN);
nva_node window = nva_window_new(app);
nva_node button = nva_button_new(app);
nva_button_set_text(button, "Greet", NVA_STRLEN);
nva_button_on_click(button, greet, NULL, NULL);
nva_node_append(window, button);
if (nva_app_run(app) != NVA_OK)
    fprintf(stderr, "%s\n", nva_last_error_message());
```

**Types.** A function takes and returns only the types of this table, so that every language can call it: no struct, `enum`, `bool`, `long`, bit field or variable number of arguments.

| In the header | Is | For |
|---|---|---|
| `nva_app`, `nva_node`, `nva_signal`, `nva_effect` | `uint64_t` | handles; 0 is never one |
| `nva_value` | `uint64_t` | the place for the value of a bound property, while its callback runs |
| `nva_status` | `int32_t` | 0 is `NVA_OK`, every error is negative |
| `nva_bool` | `int32_t` | 0 is false, anything else true; the library passes 0 or 1 |
| a number | `double` | `f64` |
| a `length` | `double` | pixels, or `NVA_AUTO`, which is -1e300; every other negative number is an error |
| `insets` | four `double` | top, right, bottom, left |
| `nva_align` and one for each enum, `nva_capability` | `int32_t` | the `code` of the spec, which no two values share, also not of different enums |
| a string | `const char *`, `size_t` | UTF-8 and its length in bytes, or `NVA_STRLEN` if it ends with a NUL |
| `strings` | `const char *const *`, `const size_t *`, `size_t` | the texts, their lengths in bytes and their number. For a length, a string's rules hold; NULL in place of all lengths means that each text ends with a NUL. The list may be NULL with the number 0 |
| `bytes` | `const void *`, `size_t` | the bytes and their number; they are copied, and may be NULL with the number 0 |
| a `node` | `nva_node` | another node of the same application; there is no `bind` for it |
| a list of signals | `const nva_signal *`, `size_t` | handles and their number; it is copied, and may be NULL with the number 0 |
| a callback | function pointer, `void *`, release function | see below |
| records | a count, three functions, `void *`, release function | [see below](#records-of-a-table) |
| a widget of the platform | `GtkWidget *`, `HWND`, `NSView *` | only in the headers for one platform |
| the place for a number | `int32_t *` | what the function gives in addition; it may be NULL |

**Names.** `nva_<kind>_new`, `nva_<kind>_set_<property>`, `nva_<kind>_bind_<property>` and `nva_<kind>_on_<event>` exist for each kind, and for each property and event it has, but no `bind` for a property whose value is a node. What is the same for nodes of every kind is `nva_node_...`: `append`, `insert`, `detach`, `destroy`, `clear`, `focus`, `close`. What exists for one platform only has its name, `nva_gtk_...`, `nva_win32_...` or `nva_appkit_...`. A property has no function that reads it (section 10).

**Handles.** The handle of a node, signal or effect says which application it belongs to, so only the functions that make something without a node take the application. There is one type for nodes of all kinds. Every function checks the handle before anything else: one that is 0, stale, of another kind, of another application or thread, or no handle at all is an error. A number that is a valid handle by accident cannot be noticed. An application holds at most 2^22 nodes at a time, as many signals and as many effects, and a process can make 2^18 - 1 applications in all; one more is an error.

**Start and end.** `nva_app_new` makes an application, which belongs to the thread that calls it. The program then builds the interface with ordinary calls. `nva_app_run` shows it, and returns when the last window has closed. On a platform that owns the loop it will return at once, and the application goes on (section 10). `nva_app_run` does not start the application if a call or a callback has failed while it was built, or if it has no window. If the environment variable `NATIVANE_INSPECT` is `1`, the application can be inspected while it runs (section 7), without any call for it; if that is not possible, `nva_app_run` returns `NVA_ERROR_PLATFORM`. A process has one socket, so of several applications that run at the same time this holds for each but the first.

`nva_app_run` ends the application in every case, unless the call itself is refused. `nva_app_destroy` ends one that is not to run. Both are refused with `NVA_ERROR_STATE` in a callback of the application, `nva_app_run` also in one of another application, and at any other moment at which the application is in use: while its `nva_app_run` has not returned, or in one of its turns, which the loop of another application on the same thread may run. The program can get there without a callback, for example in a timeout or a signal of GLib. It may run or end another application there. After either, everything of the application is released and all its handles are errors. An application whose thread ends without that is not released, because the language of its callbacks may be gone by then.

**Within a program.** A program that has windows and a loop of its own makes the application with `nva_app_new_within` and shows it with `nva_app_start` ("The other direction" in section 6). That it is made differently is for what the first call decides already: on Windows the thread keeps its awareness of the scale, without which `SetParent` would refuse the widget, and with GTK4 there is no `GtkApplication` that would be the default one of the program. So each is for its own loop, on every platform: `nva_app_start` refuses an application of `nva_app_new`, and `nva_app_run` one of `nva_app_new_within`, with `NVA_ERROR_STATE`. The headless library has nothing to embed, and `nva_app_new_within` fails there with `NVA_ERROR_CAPABILITY`.

- `nva_app_start` has the errors of `nva_app_run`, and ends the application with each, unless the call itself is refused. It returns after the first turn. It is allowed in a callback of another application.
- `nva_gtk_window_widget`, `nva_win32_window_widget` and `nva_appkit_window_widget` return the widget of a Window. The caller owns no reference (GTK calls this "transfer none"): the library keeps the widget until it has a parent for the first time, or until the Window has gone, and from then on it is held as any other widget. A window of Win32 has no references. `nva_win32_sizes` is `sizes` of section 6, and `NVA_WIN32_SIZE_CHANGED` the code of the notification.
- `nva_app_quit_now` ends the application at once: when it returns, the handlers for `closed` have run and everything is released. While the application is in use, as in one of its callbacks, it does what `nva_app_quit` does, and the end comes after that. It is for the thread of the application, and `nva_app_quit` for every thread.
- `nva_app_destroy` ends it at once as well, but no handler runs any more, so none for `closed`.
- It also ends when its last Window has closed, in the loop of the program. After each of these its handles are errors, `NVA_ERROR_ENDED`. The release function of the handler for errors is the last one that is called, by which a binding learns of the end.
- The widgets stay where the program has put them, empty, whichever ends first.

**Ending from inside.** `nva_app_quit` ends the application as `quit` in section 3 says, and `nva_app_run` then returns `NVA_OK`. It may be called in every callback and on every thread, and overtakes the tasks that wait; after the end it fails. Calling it again does nothing, and before `nva_app_run` it makes that return after the handlers for `closed` have run. A signal such as that of Ctrl-C is received on another thread, which calls it, because nothing may be called in a signal handler, and a language that defers signals to its own code, as Python does, runs none while the loop waits.

**Errors.** A call that fails changes nothing, except for `nva_app_run`. It returns a negative status, or 0 in place of a handle. The status is for programs. For people, `nva_last_error_message` says what was wrong and `nva_last_error_function` where. They and `nva_last_error` tell of the last call that has failed on this thread; a call that succeeds does not touch them. A text from them is valid until the next call fails on this thread.

A status need not be checked, because each error reaches the program in one more way. A handle of the wrong type or kind counts as one of its application:

| Error | Goes to |
|---|---|
| a call with a handle of an application, before `nva_app_run` or `nva_app_start` | the error handler, and `nva_app_run` returns the first one as `NVA_ERROR_INTERFACE` |
| the same later | the error handler |
| a turn | the error handler, and `nva_app_run`, but not `nva_app_start`, returns the first one when the application has ended |
| a callback that has failed, before `nva_app_run` | the error handler, and `nva_app_run` returns the first one as `NVA_ERROR_INTERFACE` |
| the same later | the error handler |
| the same without an application that could be told: it has ended, or the callback was released on another thread | stderr |
| what `nva_app_new`, `nva_app_new_within`, `nva_app_run` and `nva_app_start` return, also if the call is refused; a call on another thread, after the end, or with a number that is no handle | only the caller |
| a call with the handle 0 | only the caller; if there is a last error, it stays, because that is the cause |

The error handler is set with `nva_app_on_error`. It runs inside the call that has failed, and is told whether this call returns the error as well. For a callback that has failed it runs when that has returned, but while the library still does what it has called it for, such as computing a signal or building a row. So it may there what the callback may, what it makes while a row is built goes with that row, and a program that wants to set a state or open a window about such an error posts that. A binding that checks each status, to add its type, method and line, ignores those. Without a handler errors are printed to stderr, and so are those that the handler itself causes. A callback that has failed is the last error of its thread too, and `nva_last_error_function` names the function that was given it. So a binding collects the errors of section 10 itself, and does not call `nva_app_run` if there are any.

**Strings** that the program passes are copied before the call returns, and so are lists of them. One that is refused refuses its list, and the message says which. NULL is allowed only with the length 0. A NUL that the length counts is a character like others. The library passes strings to a handler with their length, valid until the handler returns, and ends them with a NUL that the length does not count. Nothing that comes from the library is freed by the program.

**Callbacks.** A callback is a function, a pointer for its own use, which it gets as its first argument, and a release function, which gets the same pointer. Both pointers may be NULL. A handler also gets its node, and then the value of the event.

| Callback | Runs | May call |
|---|---|---|
| handler, also of `nva_app_paste_text`, task, effect | in a turn | everything but `nva_app_run`, and `nva_app_destroy` and `nva_app_start` of the same application |
| `cells`, `row`, `keys`, `find` of records | in a turn, and for an action or a request of the inspection | everything but `nva_source_changed`, `nva_node_reset_records`, `nva_node_update_record`, `nva_app_copy_text` and `nva_app_paste_text` |
| `parts` of a NativeHost | for a request of the inspection | the same |
| `value` of a bound property | in the call that binds, and in a turn | the same; but it should only pass a value |
| `recompute` of a derived signal | in the call that makes it, in a turn, and in calls that need the value: `nva_signal_refresh`, and making a derived signal or binding a property that depends on it | the same without `nva_source_changed`, `nva_app_copy_text` and `nva_app_paste_text`, also where it calls something that calls back |
| handler for errors | in the call that has failed, or in a turn | what the code may that has caused the error |
| release function | in any call that gives a callback up, in a turn, and at the end | what the code may that has caused it; at the end nothing of this application |

- The release function runs exactly once, when the callback will not run again: it was replaced or taken away, its node was destroyed, its property was set or bound again, nothing depends on its signal any more, its effect was released, the application has ended, or the task or the handler of `nva_app_paste_text` has run. It never runs while its callback does.
- A call that is refused releases the callback too, before it returns and on its own thread. All other callbacks run and are released on the thread of the application.
- NULL as a handler takes the present one away. As any other callback it is refused with `NVA_ERROR_VALUE`.
- What a callback may call it may also call with any effect on itself: on its node, signal, effect or property. While the application ends, all calls with its handles are errors.
- A callback returns nothing, except for `recompute`. It has to return: an exception of C++ that leaves it ends the process, and a `longjmp` out of it is undefined. A panic inside the library is `NVA_ERROR_INTERNAL`, but in a turn with GTK it ends the process, as it cannot pass through the frames of GLib.

**Failed callbacks.** A callback that has failed, with an exception of C++ or Python or a panic of Go that it has caught, calls `nva_callback_fail` with a message, and then returns. The library tells the error handler after that, as `NVA_ERROR_CALLBACK`. Every callback can do this, also a release function; if the handler for errors does, its message is printed. The call belongs to the innermost callback that runs on its thread. Its first message counts. It fails only if no callback runs: it takes any text, as it would be of no use if the error of an error got lost. What it changes:

- The changes that the callback has made before stay.
- A derived signal keeps its value, whatever `recompute` returns, and what depends on it does not run for that reason. `recompute` runs again when one of its signals has changed. If the first computation fails, there is no value, so `nva_derived_new` returns 0 with this error.
- A bound property stays as it is, also if a value was passed before. The call that binds it succeeds even if the first value fails, since the property has one.

**Signals** are as in section 4, with these functions:

| Section 4 | C |
|---|---|
| `create_source`, `source_changed` | `nva_source_new`, `nva_source_changed` |
| `create_derived`, `refresh`, `release_signal` | `nva_derived_new`, `nva_signal_refresh`, `nva_signal_release` |
| `create_effect`, `release_effect` | `nva_effect_new`, `nva_effect_release` |
| `bind` | `nva_<kind>_bind_<property>` |

The program keeps the values. To set a state it compares the new value with the old one, calls `nva_source_changed` if they differ, and stores the new one if the call succeeds. To read a derived signal it calls `nva_signal_refresh` first; inside a callback that depends on the signal the value is current already.

`nva_signal_release` gives up the handle, not the signal: a derived signal, an effect or a bound property that depends on it keeps it, with its callback. So a callback finds its inputs up to date for as long as it runs, but their values are in the memory of the program, which has to keep them until the release function of the callback that reads them. Signals that are not released go with the application.

**The value of a bound property.** The callback `value` gets the number `out`, and passes the value to the function for the type of the property, such as `nva_value_set_string(out, text, len)`, which checks and copies it. The last value that was accepted counts. If there is none, the property stays as it is. A function for another type is refused with `NVA_ERROR_KIND`, and a value that the property does not allow with `NVA_ERROR_VALUE`, at once and like every failed call, and what was passed before stays. `out` is valid until the callback returns, and an error after that.

#### Records of a Table

`nva_table_set_records(table, count, cells, keys, find, user_data, release)` gives a Table its records, which stay with the program (section 4). The three functions share `user_data`, and `release` runs once for all of them, when they are replaced or the node goes. `cells(user_data, first, count, columns, out)` passes `count * columns` texts to one call of `nva_value_set_strings(out, ...)`, record by record; `keys(user_data, first, count, out)` the `count` keys, none empty and all different; `find(user_data, keys, lengths, count, places)` writes the place of each key into `places`, which holds -1 for one that no record has. `find` may be NULL: the library then asks for all keys whenever it looks for one. A list of another length is `NVA_ERROR_VALUE`. The program changes its records and then calls `nva_node_reset_records(table, count)`, or `nva_node_update_record(table, index)` for one that has other texts and the same key, before it returns to the library, which goes on to ask by place. `nva_node_scroll_to(table, key, len)` shows one. A program compares and sorts its records itself. An event that carries the selection gets `const char *const *texts, const size_t *lengths, size_t count`, which live until the handler returns.

#### Records of a List

`nva_list_set_records(list, count, row, keys, find, user_data, release)` is the same with a function that builds a row: `row(user_data, index, record, parent)` makes one node, with others in it if it likes, and appends it to `parent`, the List. What it does not append stays without a row. A function that has failed with `nva_callback_fail` leaves nothing behind that it has made, and its row stays empty.

- **`index`** counts only during the call, as the row moves with its record. The program remembers the key, in the user data of its callbacks for the row, and reads the record by it.
- **`record`** is the signal of the row, on which its bound properties and derived signals depend. The library makes it, changes it with `nva_node_update_record` and `nva_node_reset_records`, and releases it with the row, so `nva_source_changed` and `nva_signal_release` refuse it with `NVA_ERROR_KIND`. A derived signal of the program is released by the program, as always, best right after the properties are bound to it.
- **When a row ends** no function says. The release functions of the callbacks run that belong to its nodes.
- `nva_source_new` is refused in `row` with `NVA_ERROR_STATE`, as the source would stay behind, and so is what the other functions for records may not do.
- **Too many rows** for their height are `NVA_ERROR_LIMIT` if it is known by then. The program has changed its records before it calls `nva_node_reset_records`, so that takes them, shows as many as there is room for, and the handler for errors is told in the turn.

**The parts of a widget.** `nva_native_host_set_parts(host, parts, user_data, release)` has a NativeHost tell its parts (section 6), and NULL takes the function away. `parts(user_data, out)` calls `nva_value_add_part(out, name, name_len, text, text_len, x, y, width, height)` for each. What the inspection leaves out, such as a second part with the same name, is no error of this call; a text that is not UTF-8 is one. If the function fails with `nva_callback_fail`, there are no parts.

**Widgets of GTK.** `nva_gtk_native_host_set_content(host, widget)` and `nva_gtk_native_host_remove_content(host)` are the two functions of section 6. They are in a header of their own, `nativane_gtk.h`, so that `nativane.h` needs no GTK, and only the library with that backend exports them. In the terms of GObject:

- `widget` is `transfer none`, with the usual rule for a floating reference: the host sinks it. So `set_content(host, gtk_drawing_area_new())` leaves the host as the only owner, and a caller that has a reference of its own, as every binding of GTK has, keeps it.
- The host holds one reference, and gives it up when it gets another widget, at `remove_content`, when the node is destroyed and when the application ends. A widget that nobody else owns is then finalized, with the next iteration of the main loop where it has a parent by then. So who wants to have the widget back takes a reference before.
- A call that is refused takes no reference and leaves a floating one floating.
- An object that is not a `GtkWidget` is refused; a pointer to anything else is undefined.

**Windows of Win32.** `nva_win32_native_host_set_content(host, window)` and `nva_win32_native_host_remove_content(host)` are the two functions of section 6 for an `HWND`, in the header `nativane_win32.h`. It does not include `windows.h`, which defines many macros and which each program wants in another way, before or after it. The window belongs to the program at any time: nothing takes it over, and nothing destroys it. A number that is no window is an error, as Windows can be asked. `nva_win32_control(app, class_name, class_name_len, text, text_len, style, width, height)` makes a control of Windows that can be content, with the look, the parent and the scale that are needed, and returns it, or NULL. It takes the application for its errors, and because the windows of a thread have the scale of their monitor only once there is one.

**Views of AppKit.** `nva_appkit_native_host_set_content(host, view)` and `nva_appkit_native_host_remove_content(host)` are the two functions of section 6 for an `NSView`, in the header `nativane_appkit.h`. That can be included from Objective-C and Objective-C++ as well as from C and C++, before or after the headers of AppKit, which it does not include. Outside of Objective-C, `NSView` is a type of which nothing is known. In the terms of Objective-C:

- `view` is passed as in any method: the host retains it, and the caller keeps what it owns. So with ARC there is nothing to do, and a program without it that has made the view releases it when it needs it no longer.
- The host releases it when it gets another view, at `remove_content`, when the node is destroyed and when the application ends; a little later if that happens in a click on the view, once AppKit is done with it.
- A call that is refused retains nothing. An object that is not an `NSView` is refused; a pointer to anything else is undefined.
- A program needs no autorelease pool around these calls.

**Threads.** On another thread than that of the application, only `nva_app_post` and `nva_app_quit` work, and what tells of the last error. `nva_callback_fail` works on the thread of the callback, also for a release function there. If `nva_app_post` succeeds, the task runs in the next turn that has time for it (section 3), after those posted before it, and may be posted before `nva_app_run`. If the application ends first, also because of an `nva_app_quit` that came later, the task is released without having run, on the thread of the application; this is how a program notices. After the end the call fails and releases the task at once. Neither may be called in a signal handler. What releases a signal on another thread, such as a finalizer of Go or C#, posts a task that does it. Several applications may exist on one thread, one after the other or at the same time, and on several threads if the platform allows it. GTK allows one thread for the whole process, and two applications that run at the same time need different ids there, because both appear on the session bus; the second `nva_app_run` returns `NVA_ERROR_PLATFORM` otherwise. AppKit works on the first thread of the process only, so `nva_app_new` fails on any other with `NVA_ERROR_PLATFORM`.

**Versions.** The ABI has a version of its own, `[abi]` in the spec, with a major and a minor part. `nva_app_new` gets that of the header the program was built with, as its first argument, and fails with `NVA_ERROR_VERSION` if the library does not serve it. So a mismatch shows before anything else is called. A library serves its own major version, up to its own minor one. Before 1.0 nothing is promised, so both must be the same, and a change that would raise the major part later raises the minor one.

| Change | Raises |
|---|---|
| a new function, kind, property, event, enum value, capability or status | minor |
| a new cause for an error, another text of a message | nothing |
| removing or renaming a function; other parameters, another meaning; another number for a constant; a call in a callback that is no longer allowed | major |

So a program treats every negative status as an error, also one it does not know. A function that needs another parameter gets a sibling with a new name.

**The library in a process.** It exports only names that begin with `nva_`. It uses the GTK that is there already, for example that of PyGObject, if that was initialized on the same thread. From `nva_app_new` until the end, but not with `nva_app_new_within`, `g_application_get_default()` is the `GtkApplication` of the application, unless the program has one of its own; it is registered when the application runs. The library stays loaded once it was loaded, because GTK keeps the types it has registered. A process should hold it only once, and not next to the Rust binding, as both register the same types.

On Windows it is `nativane_ffi.dll`, with the import library `nativane_ffi.dll.lib`; `nativane_ffi.lib` is the static library, for the compiler of Visual Studio. Everything else holds there too: text is UTF-8 whatever the code page is, a `size_t` has 64 bits, and the library stays loaded, as Windows keeps the classes of its windows. It needs nothing but Windows and the runtime of Visual C++, `vcruntime140.dll`, and a compiler of any kind can use it, as only the calling convention for C counts, which all share. Several applications may run at the same time, each on a thread of its own.

On macOS it is `libnativane_ffi.dylib`, with `libnativane_ffi.a` for a program that has it inside, which then also links the frameworks AppKit, Foundation and CoreFoundation, `-lobjc` and `-liconv`. It names itself `@rpath/libnativane_ffi.dylib`: a program that links it notes this, and finds the file in the directories of its `-rpath`, without any variable. It stays loaded once it was loaded, as the runtime of Objective-C keeps the classes of the backend. It also exports some variables of objc2 whose names contain `::`, which no name in C can. A process has it only once, as the names of its classes are unique in a process.

## 9. Conformance

A scenario builds a UI with the `nativane` crate, drives it only through inspection and checks only what inspection reports. The same scenarios run on every backend. A backend may not skip a scenario except through a missing capability. Geometry checks compare relations (order, containment, equal widths, gaps), or exact numbers only where all sizes are set explicitly, with a tolerance of one pixel.

The suite is the crate `nativane-conformance`. A scenario has a name, the capabilities it needs, a function that builds the UI and a check. The UI runs in the application under test, one program that is told which scenario to build: by its argument, or on the web by `?scenario=` in the address. The check runs in the test `conformance`, outside the application, and reaches it only through the socket or `window.__nativane__`. It is the same Rust code for every backend, and neither it nor the UI can tell which one it is.

**In the background.** The tests start applications with the variable `NATIVANE_BACKGROUND=1`, so that whoever runs them can go on with their work. Where a platform lets an application choose, its windows then open behind those of others and never take the keyboard from them, and what it copies and pastes goes to a clipboard of its own, which no other program looks at. At present only AppKit does so: elsewhere the variable has no effect, and the window manager decides.

**Adding a scenario.** Write a file like the others in `src/scenarios/`, or one more scenario in one of them, and add it to `SCENARIOS`. Handlers write to the `Log`, a hidden Label, and every method of the `Driver` that acts names the events it expects there, in order. An event that no check has named, an issue that no check has expected, or a line of output that starts with `nativane` fails the scenario.

**Coverage.** Every property, event, action and capability of the API spec must be covered. It is not declared but recorded while the checks run:

| Entry | Covered when |
|---|---|
| property | a check has read a value that is not the default |
| event | the handler has run after an action |
| action | it was performed, `scroll_to` on a node of any kind |
| capability | a scenario that needs it has passed |
| value of an enum, other than the default, once for each property | a check has read it |

A new entry of the spec fails the suite until a scenario covers it. On a backend that does not have a kind yet (`unfinished`, section 2), the scenarios with that kind are left out, and what only this kind has need not be covered. Coverage is compared when all scenarios have run and passed. On a backend without a capability the scenarios that need it do not count, so an entry that is covered only by those is missing there. The action `focus` of a NativeHost counts only with `native_host`, as it needs a widget.

**Effects.** Inspection reports the properties that the core holds, not what the control shows. A check of a property therefore also checks an effect of it, such as a frame, the focus or an event. The suite makes sure of it: when all scenarios have passed on the headless backend, it breaks that backend for each covered property of each kind in turn, in two ways: it ignores the property, or it applies it only as it creates the control and ignores every later change. Either way at least one scenario that has read the property must fail. So a property needs a scenario that changes it; all properties can change at runtime. For each covered value of an enum it also breaks the backend so that it ignores a change to this value, which some scenario that has read it must notice. This backend does the layout itself, like the web, so that neither a right frame nor a `frame_mismatch` of the core gives the defect away. A property without an effect that inspection shows on the headless backend is in the list `NO_EFFECT` with the reason, for both ways or only for the first, and fails if a scenario notices it after all. An event needs no such test: it is covered only by a line in the `Log` that its handler has written.

**Window size.** A platform that shows one window inside something else, such as a page, decides its size (section 5). So the suite compares `width` and `height` of a Window only in a scenario that needs `multiple_windows`, and the action `resize` counts only with it.

**Waiting.** An action is answered after its turns, so its events and the properties are compared once. So are frames and issues, because an answer tells of what the platform shows after the last turn (section 7). Only one that is `outdated` does not count: on a busy machine a picture may take longer than an answer waits for it, and the driver then asks again, up to a limit. A `frame_mismatch` that no check has expected fails a check of frames, as they could fit by accident. The scenarios `answers` and `window_answers` ask right after one change after the other, as often as the variable `NATIVANE_TRIES` says.

**A failure** names the backend, the scenario, the line of the check, and what was expected and found.

### Bindings

A second test of the crate, `bindings`, tells whether a binding does what that of Rust does. It takes a program that was written with the binding, starts it once for each scenario and checks it through the inspection, with the same driver. It compares names, values and events, not how an interface looks. The program in Rust, `src/bin/nativane-binding/`, is the reference; the comment in its `main.rs` says what a program does and prints.

**Connecting a language** takes a program with these interfaces:

- `every`, written by a generator of the binding from the spec: one node of each kind, each property set through its method, each event with a handler, each value of each enum. A kind that can only be in another one, such as TableColumn, is in the node of that one, and a Table gets records. The nodes and the values come from `nativane_bindgen::samples`, from which the driver derives what it expects, so that both agree. `nativane_bindgen::rust_every` is the generator for Rust, `cpp_every` that for C++, and `go_every` that for Go.
- The others, written by hand like those in Rust: `signals`, `children`, `records`, in which a Table shows records that are sorted by a click on a header and changed by buttons, `list`, in which a List shows them as rows of controls, `windows`, `scrolling`, `context_menu`, `clipboard`, in which a text is copied and pasted, `quit`, `errors`, `no_window`, `later_errors`, `content`, `post`, `flood`, in which a handler posts work for many turns, and then threads post more than the application gets done until it quits, and `failing_handler`, in which a handler raises or panics and the error handler gets it. Only the program in Rust is without the last, as a handler there returns nothing.

Then run the test with its command line, against the library with the backend that the test is built for:

```sh
NATIVANE_BINDING="python3 bindings/python/conformance" \
    cargo test -p nativane-conformance --test bindings
```

The scenario `content` puts a widget of the platform into a NativeHost, whose type the check knows for each platform: `GtkDrawingArea` and then `GtkEntry`, on Windows `Static` and then `Edit`, or on macOS `NSView` and then `NSTextField`.

`scripts/binding-tests.sh` does this for each language, next to the tests that only it has, and also operates its examples `counter` and `form` with the test of those in Rust. Several languages run one after the other in the same way, each with its command. The process that is started has to be the one that runs the application, so a script ends with `exec`. A language that cannot tell the line of a call sets `NATIVANE_BINDING_WITHOUT_LINES=1`, and one in which a function that computes cannot get at a state, so that the mistake to set one there does not compile, `NATIVANE_BINDING_WITHOUT_STATES=1`. A second method for a property that takes a signal, such as `BindGap`, counts as that of the property.

**Coverage** is that of the spec, as recorded from what the checks have read and caused: a new kind, property, event or value of an enum fails a program that does not use it, and nothing has to be listed for it. That the suite notices a wrong binding is tested with the program in Rust, which can break its interface `every` as a wrong method would: without a screen, each property is left unset and confused with another, each enum value and the order of insets are changed, and each handler is left out, one at a time.

The suite does not see a property method that does something besides, if that does not show in the tree; whether the binding releases what it holds; what it does from a wrong thread; nor a wrong line of an error that is still in the order of the calls. The kinds share the methods for children and the focus, so these are not checked for each kind.

## 10. Bindings

A binding is the API of one host language. All have the same shape, so that who knows one, or its documentation, knows the others. That holds as far as the language can have this shape: where it cannot, the binding does what is usual in the language, and no workaround (ADR 0033). So far that is Blood alone. The Rust binding is the crate `nativane`; its generator is `nativane_bindgen::rust_binding`. That for C++ is in `bindings/cpp`, with the generator `nativane_bindgen::cpp` (ADR 0013), and that for Go in `bindings/go`, with `nativane_bindgen::go` (ADR 0015). That for Blood, in `bindings/blood` with `nativane_bindgen::blood`, is experimental; what follows is for the others, and the end of this section says what it has instead.

**Generated and written by hand.** Everything that follows from the spec is generated: one type for each widget kind, and on it a method or property for each property and event, with the documentation of the spec. Written by hand are the start of an application, signals, the conversion of values, and the few operations below.

**Nodes.** An object `ui` makes nodes, one method for each kind: `ui.text_input()`. The node exists at once. What comes back is a typed handle, and it is the only type for that kind: the call that builds an interface and the one that changes it later are the same. There is no separate builder, and no description that is compared with the last one.

| On a handle | For |
|---|---|
| the name of a property | every property; takes a value or a signal |
| `on_` and the name of an event | every event; the handler gets the payload as its type, or nothing |
| `child` | kinds with children |
| `children`, `insert`, `clear` | kinds with any number of children; whether `children` takes several kinds at once depends on the language |
| `focus` | kinds that are `focusable` |
| `close` | kinds with the event `closed` |
| `detach`, `destroy` | kinds of the group `item`; only these can be a child. `destroy` also a Message, an OpenDialog and a SaveDialog, which have no `close` |

`run` shows the interface and runs the loop. `start` is for a program that has a loop of its own: it returns once the interface is built, with a handle that can `quit` (section 6). All four have it, with the widget of a Window from the module, header or package of the platform. In C++, the end of the handle quits, unless `detach` was called, as its language expects of an object; in the others the application goes on without the handle. In Python the handle is a context manager, whose end quits, and a `SystemExit` or `KeyboardInterrupt` of a handler, which in `run` leaves that, is raised by `quit` of the handle, as there is no call of Nativane under way that could raise it; if the handle is gone, it is printed.

`ui.quit()` ends the application (section 3), for a "Quit" in a menu. In all languages it takes effect after the handler or function that is running and the handlers for what the user has done before, and what was sent or posted before and has not run does not run any more. Who wants that done first posts a function that quits. Outside Rust it works on every thread; in Rust, where `ui` does not leave its thread, the handler of a sender calls it, and so after what was sent before.

`ui.copy_text(text)` and `ui.paste_text(handler)` use the clipboard (section 2). The handler gets the text as the text type of the language. In Go they are `CopyText` and `PasteText`. An exception or a panic of the handler is an error like that of any other, with the place of the call. In a binding over the C ABI they work on the thread of the application only.

A name is spelled as the language does it (`on_click`, `OnClick`, `onClick`), but not replaced by another. One that is a keyword gets a `_` after it, such as `align_self::auto_` in C++. In a typed language, a property, event or child that a kind does not have, and a value of the wrong type, do not compile.

**Values.** A number stands for a length in pixels and for insets that are equal on all sides. No other conversion guesses: a number is not a text. A language without overloading may need a second name for a property that takes a signal, or a parameter without a type, and the same for the type of `ui.state(value)`. A list of texts is written as the language does it: an array, a slice or a vector in Rust (an empty one with the type of its texts, as `Vec::<String>::new()`), `{"A4", "Letter"}` or a range in C++, any sequence of `str` in Python, but not a `str` itself, and any number of strings in Go (ADR 0020). In Go a property has the methods `Text`, for a value, and `BindText`, for a signal; one of insets also has `PaddingInsets`, for four numbers. States and signals are made by functions there, `nativane.NewState(ui, value)`, `nativane.Map` and `nativane.Combine`, as its methods have no type parameters; an error then names the package in place of the type. A state keeps text as the text type of the language, never as a reference to somebody else's.

**Signals.** `ui.state(value)` makes a state, `set` and `update` change it, and `map` and `combine` derive a signal from it. A property that is given a signal is bound (section 4), and one that is given a value is set, and no longer follows a signal. State goes one way: a property follows its signal, and the handler of `change` sets it. So a text input that is bound needs such a handler, or it cannot be edited.

**What a signal reads.** The inputs of a derived signal are the signals and records that it was made from. If the function that computes it reads another one, the signal would not learn of its changes, so this is an error in all bindings ([ADR 0036](adr/0036-what-a-signal-reads-is-its-input.md)). C has nothing of it, as the values are the program's own there.

- **These functions compute a signal:** those given to `map` and `combine` of a signal or a state, and to `map` of records; in Go to `nativane.Map`, `nativane.Combine` and `nativane.MapRecords`. A signal that is made within such a function has inputs of its own, and to read it there is an error for the outer one, whose input it is not.
- **These calls read:** `get` of a state or a signal, and `get` and `all` of records. An input may be read with them too.
- **Everything else reads what it likes:** handlers, posted functions, the function that builds the interface, that of `follow`, that of `update`, and those that build a row of a List, make the texts of a Table, a key or an order. So does what they call. While a function that computes a signal calls one of these, it counts as a part of that function.
- **The error** has the method and the line that made the signal: "this state is read but is no input: name it with `combine`", with "this signal" for one that is computed. For records it says "these records are read but are no input: name what `selected` or `map` makes of them with `combine`". It goes where all errors go, and waits like the others of a function that gives a signal (see below). Each line of the application is told of once, in Rust and C++ each line and column, however many signals it makes and however often they are computed.
- **The signal has the value that was computed.**
- **No error** for a read on another thread, which is the error that it always was, for a signal that could not be made, and after the end of the application: none of them changes any more.

**Handlers** return nothing. They have no parameter for the application or the node, because they take the handles they need with them. In Rust, `ui`, nodes and states are `Copy` for that reason, and in return every state costs a little memory until the program ends, so the data of rows that come and go belongs in one state for all of them (ADR 0010). In a language that counts references, a handle must not keep the application alive, or handlers form a cycle. A signal has the same danger: the library holds the callback of a derived signal until the signal is released, so the callback must not hold the object whose finalizer releases it. It holds the values instead: one object has the value and nothing else, the handle that the application gets has this object and the number, and a callback holds the objects with the values that it reads and the one that it writes (ADR 0012). A node that is never put into another one, or was taken out with `detach`, keeps its handlers and what they hold until it is destroyed or the application ends.

**Errors.** The methods of nodes and signals return no error, so that an interface can be written without a check in every line. The errors are collected instead, each with the type and the method (`Column.gap`, `State.set`) and, where the language can tell, the line of the call. While the interface is built, they are all returned at once by `run`, and nothing is shown. Later ones go to the error handler of the application, or are printed. Those of calls that the error handler itself makes, that come after the end of the application, or that are made on another thread, are always printed; in Python, those of another thread go to the error handler in the next turn. An error comes from a call or from a later value of a signal. In a language with exceptions, one that leaves a handler, a posted function, a function given to `map` or `combine`, or the conversion of a value is such an error too: it has the method and the line where the function or the signal was given to the binding, and the text of the exception (section 8 says what happens to the signal or property). One that leaves the function that builds the interface is returned by `run`; in Go, where that function returns an error, a panic in it goes on through `Run` instead. A node or signal that could not be made can be used without further errors, as the first one is reported already. Such a signal has the value computed once from its inputs, and never changes; `combine` with a signal of another application gives one. It has no value at all if it could not be made because of the thread, its own or that of an input: the value is not looked at there, and no function of the application runs.

**When the error handler runs**, in Rust and in a binding over the C ABI. As a rule it runs within the call that is wrong, or when the function that has failed has returned. But while something is computed, the handler could change no state, and what it made while a row is built would go with that row. So an error that comes from a function that gives a signal, builds a row, gives the texts of a Table, tells the parts of a NativeHost, or a key or an order of records, raised by it or a wrong call within it, and the one of a List with too many rows, waits until that is done. The handler gets it in the next turn, or before the next error that arises outside of such a computation, whichever is first, so errors keep their order. So the handler may set states and open a Message whatever the error is. What is wrong in the calls of the handler itself, also in what it has computed, is printed, so that it does not call itself again and again. An error that still waits when the application ends is printed. Giving a bound property the value of its signal is no such computation: a value that the property does not take is told of at once.

**Other threads.** What a binding gives the application belongs to its thread. One thing brings the result of another thread, a download for example, or its progress, into the interface.

| In | Is | On the thread of the application |
|---|---|---|
| Rust | `ui.sender(handler)` returns a `Sender<T>`, which is `Clone` and `Send`; `send(value)` may be called on any thread | `handler` gets the value |
| the other languages | `ui.post(function)`, which may be called on any thread; it is `nva_app_post` (section 8) | `function` runs, with the handles that it takes with it |

The handler of a sender stays on the thread of the application and uses signals and nodes as any other handler; only the value travels. Rust has no `post`, because states and nodes are not `Send` there, so a closure that goes to another thread could not take them with it. An application would have to keep them in a place of its own for the closure to find.

- **Order.** What is sent or posted runs in the next turn (section 3): after the start if the interface is not shown yet, and in the turn after the present one if the call is made during a turn, in a handler for example. It runs in the order of the calls, through all senders and from all threads: what one thread hands over keeps its order, and a call that has returned before another began comes first. Each call runs once, and none are merged.
- **Much to report.** The application gives this work 8 ms in each turn and leaves the rest to the next, so that the window reacts and is drawn however much is waiting (section 3). But what a thread sends faster than the application gets it done arrives later and later, and takes memory; there is no limit, and no call tells of it. So a thread reports no more often than the screen changes, about 60 times in a second, and the last state instead of every step: a loop looks at the clock and sends its progress when 16 ms have passed, and once more at its end.
- **End.** If the application ends first, what waits is dropped without running. After the end the call fails and says so, `send` by its result, so that a thread can stop. A call that succeeds says that its work is on the way, not that it will run.
- **Release.** The handler of a sender is released on the thread of the application when the last clone of the sender is gone, dropped on whatever thread, and what it has sent has arrived, or when the application ends, whichever is first; never while it runs. A handler that holds a sender of itself keeps itself until the application ends.
- **Errors** of calls that the handler or function makes are collected like all others.

In a browser, which has no threads, a future sends in the same way, for example one given to `wasm_bindgen_futures::spawn_local`.

**Widgets of the platform.** On the handle of a NativeHost, `content` takes a widget and `remove_content` takes it away again (section 6). The first is named and works like a property: it returns the handle, a second call replaces the widget, and an error is collected with its line. It is not called `attach`, because `detach` already takes the node itself out of its parent. The type of the widget is the platform's, so the two are not generated, and they exist only where the backend does: a binding has a module for each platform with them and with the library of the platform that the backend uses, so that both have the same version. In C++ these are the headers `<nativane/gtk.hpp>`, `<nativane/win32.hpp>` and `<nativane/appkit.hpp>`, which complete the two methods for a `GtkWidget *`, an `HWND` or an `NSView *`. In Go, where no package can add a method to the type of another one, they are the packages `gtk`, `win32` and `appkit` with the functions `gtk.Content(host, widget)`, which returns the host, and `gtk.RemoveContent(host)`; `widget` is the address of a `GtkWidget` or an `NSView`, or an `HWND`. In Rust they are `nativane::gtk`, `nativane::win32`, `nativane::appkit` and `nativane::web`, each with a trait `HostContent` and a re-export of `gtk4`, `windows`, `objc2_app_kit` or `web_sys`. The one for Windows also has the function `control`, which makes one of the controls of Windows; outside Rust it takes `ui` as well, and an error of it is collected like others, with the name `win32.control`, so that what it returns can be given to `content` without a look: after a `control` that has failed, `content` collects a second error, "the window is NULL". The rest of an interface stays portable.

**A widget that follows a signal.** The core knows nothing of what a widget of the platform shows, so no property can follow a signal there. In its place the handle of a NativeHost has `follow(signal, function)`: the function gets the value of the signal and shows it in the widget. It is the same for every platform, and returns the handle. In Go it is the function `nativane.Follow(host, signal, function)`, because of its type parameter. Below, it is an effect of the node (section 4), in C `nva_effect_new`.

- **First** it runs in the next settle step, never inside the call: once the function that builds the interface has returned, in the turn that shows it, or after the handler that has made the call. So `content` may come before or after it. The value is that of this moment, not that of the call. What was posted while the interface was built may run before.
- **Then** it runs in each settle step in which the signal has changed, once, with the value that it has by then: after a handler or a posted function, however often that has set the state. A turn that handles several of these may run it after each of them, as it does everything that depends on a signal, so the handler that comes next finds the widget up to date. A state that was set to another value and back has changed; a derived signal whose value is equal has not.
- **It may do what a handler may,** also set states, with the one that it follows among them. Then it runs again in the same turn, and one that never comes to rest ends the turn with its error (section 3). On the thread of the application, as everything.
- **Only the signal is followed,** not what the function reads besides with `get`. For several, `combine` them, or call `follow` for each: a second call adds a function and replaces none. They run in the order of the calls.
- **It ends with the node,** and with nothing else. If the function destroys the node itself, it comes to its end, and is released then. It goes on while the host is detached, hidden, disabled or empty, and with another widget, so that the widget is right when it is seen again. So the function takes the widget with it. That has to live as long: where the host is the only owner of a widget, as it may be in C++ and Go, `remove_content` and another `content` end the widget and not the function.
- **Errors.** A signal of another application, a node that was destroyed and, where the language lets it through, something else than a function are errors of the call, which then does nothing. A signal that could not be made never changes: the function runs once if it has a value, and not at all without one. An error, an exception or a panic within the function goes where those of a handler go, with the place of the call of `follow`; the function runs again when the signal changes. As the first run comes after the interface is built, `run` does not return its errors.

**The parts of a widget.** `parts` on the handle of a NativeHost takes a function that returns them (section 6), and returns the handle; a second call replaces the function. A part has a name, a text and a frame with `x`, `y`, `width` and `height`: in Rust `Part` and `Rect`, in C++ `nativane::part` and `nativane::rect`, in Python `Part` and `Rect`, named tuples, and in Go `nativane.Part` and `nativane.Rect`. In C++ and Python any range or iterable of parts will do. A part that the library refuses, or that is none, is an error with the line of the call of `parts`, and the others are there; if the function fails, none is.

**Start.** An application has an id, such as `org.example.Notes`, and a function that builds its interface. `run` takes both. The function may fail with an error of the application, which `run` returns as well. In C++, `run` returns the status for `main` and prints the errors, or gives them to a `run_error` that is passed to it. In Go it returns an `error`, a `*BuildError` with all of them if the interface could not be built. The application does not name the backend: the target decides, and the way the binding is built (in Rust, cargo features). `run` returns when the last window has closed, except where the platform owns the loop, as a browser does. There it returns at once, so code after it is not portable, and the documentation of every binding says so. An interface without a window is an error, since it would never end. In a binding over the C ABI, `run` in a callback is an error too, before an application is made, as it could be neither run nor released there (section 8). On macOS `run` works on the first thread of the process only, and is an error on another. A language whose code may move from one thread to another, as a goroutine does, stays on that of `run` until it returns.

**In Python** (ADR 0014) the binding is the package in `bindings/python`; its generators are `nativane_bindgen::python` and, for the interface `every`, `python_every`. It differs where the language does:

- `run` raises instead of returning an error. All wrong calls of the interface are one `InterfaceError`, an `ExceptionGroup`. An exception of the function that builds the interface comes out as it is, and is the last of the group if there are wrong calls as well. A group cannot have `SystemExit` or `KeyboardInterrupt` in it, so these come out alone, and the wrong calls are printed.
- An argument of the wrong type is an error like any other, also something else than a function, or a function that cannot take the arguments. `map` and `combine` then give a signal without a value. `get` raises if there is none.
- Such an error shows the value that was refused while the interface is built, as it is the application's own then. Later it may be what the user has typed or pasted, given straight to a method or through a state, which cannot be told apart, so the message names only the type (`takes a number, not a str`); `None`, booleans, numbers and values of an enum are still shown. This does not reach the text of an exception that a function of the application raises, as `int(text)` does with the text in it, nor the keys of records, which the errors of all languages quote.
- If the application gives a method of the binding to the binding, as in `ui.post(label.text, "Done")`, an error has the line of that. If no code of the application has made the call, as with `Thread(target=state.set)`, the error has no place.
- An exception in a handler, a posted function, or a function given to `map` or `combine` goes to the error handler as the cause of an `Error`, which has the place where the function was given to the binding. Only the first exception of a function given to `map` or `combine` leaves that call, because there is no value yet, and every one of a function given to `update`.
- `SystemExit` and `KeyboardInterrupt` end the application as `quit` does, and `run` raises them afterwards. While the interface is built, they leave `run` without showing it. Ctrl-C does the same at any moment from the start of `run` to its end, also while the application waits, and the program's own handlers of `signal.signal` run, if `run` is called on the main thread.
- `ui.post(function, *arguments)` takes the arguments of the function, because a `lambda` sees the later value of a variable. It returns `False` once the application has ended.
- The posted functions that a turn has time for run one after the other, and signals settle and the window changes after all of them: a function given to `map` need not see each value that they set, though `get` is always current. What is posted while they run has the next turn. A thread that posts while much is waiting gives up the global interpreter lock for a moment now and then, so that the application gets it.
- A call on another thread is an error that names `post`. It goes to the error handler in the next turn, on the thread of the application. Only `get` returns something there, the value as it is, which may be out of date.
- Records are the objects themselves and not copies, so `get` returns the object, and one that is changed in place has to go through `put` or `update`. The function of `update` returns the new record, as that of `State.update` does; `None` in place of one is an error. The method that sorts is `sort(key=..., reverse=False)`, as that of a list. An exception of a function that runs at once, for a key, an order or in `update`, leaves the method, and nothing has changed. On another thread `get` of records returns `None`.
- A forked process, such as that of a `ProcessPoolExecutor`, has no application: its copy has ended, and its signals do not reach the parent. An exception that leaves the function that has forked ends that process.
- A value of another type is a change, even if it is equal (`1` and `True`). So is the same list or object that is set again, as it may have been changed in place.
- `content` and `remove_content` are always there, and an error where the backend has no `native_host`. On Linux it takes a widget of PyGObject, for which the module `nativane.gtk` has `Gtk` in the right version, or an address in a `ctypes.c_void_p`, but no plain number. On Windows `content` takes the number of an `HWND`, and `nativane.win32` has the function `control`. On macOS it takes a view of PyObjC, or an address in the same way.

**In Blood** (ADR 0033) the binding is the package in `bindings/blood`; its generators are `nativane_bindgen::blood` and, for the interface `every`, `blood_every`. It is experimental: it works with one version of Blood, not on Windows, and no part of `scripts/check.sh` runs its tests. Blood cannot keep a function with what it has captured, so there are no handlers and no signals:

- An application has one state, `ui.state`, and messages, an enum of its own. `run(id, state, build, on)` calls `build` once to make the interface, and `on` with each message.
- `on_click(mut ui, message)` sends a message, and `on_change(mut ui, function)` the one that the function makes of the payload.
- `bind_text(mut ui, function)` has a property follow a function of the state, which is called after each message. A value sets the property, and ends that.
- `bind_text_for(mut ui, key, function)` and `on_change_for` give the function a key, by which it knows in which of many rows it is.
- `Table.records` and `List.records` take functions of the state for the number of records, the key of each and its texts. A List sends a message for each row that is to be built.
- `ui.send(message)` is `post`. Other threads call `nativane.send(inbox, message)`, with a channel of Blood that `run_with` has got as `Options.inbox`; one application of a process at a time has one.
- `run` returns the status for `main`, and prints what was wrong. `Options.on_error` makes a message of each later error, which comes when the present one is done. `ui.report(text)` tells of an error of the application, and while the interface is built it prevents the start. Errors have no line.
- An error of a value or of records that are computed again after each message is told of once, until it has been gone.
- A trap in a function of the application ends the process.
- There is no `content` and no `follow` yet, so no widget of the platform can be in a NativeHost.

A binding also gives access to the core's handles, for tests and tools. An application needs none of them, and no name of a property as a string.

## 11. Extensions

An extension is a library of its own that makes a widget, for one or more platforms, and knows nothing of Nativane. A file describes it. `nativane-bindgen` makes from that file the C header, the bindings, and what a library in Rust needs. A library in Rust serves all four languages; one in C serves C, C++, Python and Go, as there is no binding for Rust over it yet, which [ADR 0035](adr/0035-extensions-only-make-a-widget.md) speaks of. From the description it also makes the page of the extension for coding agents, a skill, which is its reference too: one short file for all languages. [extensions.md](extensions.md) shows how to write one. In an application its kinds are used like those of Nativane. The reasons, and how a browser view and a canvas fit, are in [ADR 0035](adr/0035-extensions-only-make-a-widget.md).

### The description

A TOML file in the format of the API spec: `[[property]]`, `[[event]]`, `[[enum]]` and `[[kind]]`, with these additions and limits.

```toml
[extension]
name = "nativane-sample"                  # of the package, from which all other names follow
doc = "A number with two buttons."
version = { major = 0, minor = 1 }        # of the functions, as `[abi]` in the spec
go = "github.com/ventrion/nativane/extensions/sample/go"    # the module; without it no Go

[[call]]
name = "reset"
doc = "Goes back to the number that it began with."

[[kind]]
name = "Stepper"
doc = "A number that the user changes with two buttons."
properties = ["amount"]
events = [{ name = "change", property = "amount" }]
calls = ["reset"]
value = "amount"                          # the property that is the value for an agent
parts = true                              # the library tells its parts
```

- **Types** of properties, of payloads and of what calls take: `bool`, `f64`, `string`, `strings`, `bytes` and the enums of the file. The layout is the business of the host, so `length` and `insets` are not among them. The names of the properties and methods that every host has are taken.
- **A call** may have `parameters` and `returns`, each a list of a name, a type and a line of documentation. `returns` has only numbers and truth values, with names that no parameter of the call has.
- **A `[[shape]]`** is an entry of a drawing: a name, a `code` and `fields`. A kind that lists `shapes` gets its drawing with one call, as a list of numbers and one text. An entry is its code and then its fields in their order: `f64`, `bool` and an enum are one number, `point` is two, `rect` four, `points` their count and two for each, `color` two (light and dark), and a `string` is the number of its bytes, which follow each other in the text. A role is a number of the library's own, above zero, and its code is that with a minus before it.
- **`internal`** is a list of what a kind has only for code that is written by hand in the package: names of its events and calls, `draw` for its drawings, and `new` for the function that makes a node. An application does not see them, and they are not on the page for agents. An internal event that names no property is told in a way of its own (below, "An internal event").
- **`keeps = true`** at a property has the method of a library in Rust say whether the widget has the value now or keeps what it shows (below, `set_...`). An event has to name the property in every kind that has it. A library in C needs no key for that, and the bindings do not depend on it.
- **What the generator cannot do yet** it refuses by name: at present the types `strings`, `bytes` and `shortcut`, and `min` and `affects_size` of a property.
- **Every kind can take the keyboard focus,** as a NativeHost does, so a kind has no `focusable`.

### The library

It has these functions, with the name of the package in `snake_case` as prefix, here `nativane_sample`, and the kind after it. The types are those of section 8.

| Function | |
|---|---|
| `uint32_t nativane_sample_version(void)` | the version that it was built with, major part times 65536 plus minor |
| `const char *nativane_sample_last_error(void)` | what was wrong with the last call that has failed on this thread |
| `nativane_sample_stepper *nativane_sample_stepper_new(void)` | an instance, or NULL with an error |
| `void *..._widget(stepper)` | its `GtkWidget`, `HWND` or `NSView`, always the same one, or NULL if there is nothing to show, as with a stand-in for tests without a screen |
| `int32_t ..._set_amount(stepper, value)` | for each property |
| `int32_t ..._on_change(stepper, function, user_data)` | for each event; the function gets `user_data` and the value |
| `int32_t ..._reset(stepper)` | for each call; what it returns goes to pointers at the end, `double *` or `int32_t *`, of which none may be NULL |
| `int32_t ..._draw(stepper, numbers, count, text, text_len)` | with `shapes`: shows this drawing instead of the one before |
| `int32_t ..._enter(stepper, text, text_len)` | with `value`: does what the user does to choose this value |
| `int32_t ..._parts(stepper, function, user_data)` | with `parts`: calls the function for each part, before it returns |
| `int32_t ..._click_part(stepper, name, name_len)` | with `parts`: does what a click on this part does |
| `void ..._free(stepper)` | the end |

The functions that it is given have these types, where `prefix` is `nativane_sample`:

```c
/* An event without a value, and one with a `bool` or an enum, an `f64` or a `string`. */
typedef void (*prefix_fn)(void *user_data);
typedef void (*prefix_i32_fn)(void *user_data, int32_t value);
typedef void (*prefix_f64_fn)(void *user_data, double value);
typedef void (*prefix_string_fn)(void *user_data, const char *text, size_t text_len);
/* A part. */
typedef void (*prefix_part_fn)(void *user_data, const char *name, size_t name_len,
        const char *text, size_t text_len, double x, double y, double width, double height);
```

- **Places and sizes** are in logical pixels from the top left corner of the widget on every platform, also with Win32 and AppKit: the frames of parts, the fields of a drawing, and what a call returns.
- **Errors.** A status is 0 or negative, or `KEPT` as said below at `set_...`, with the numbers of `nva_status`, and the header has those that a library needs: `VALUE`, `STATE`, `PLATFORM`, `UNSUPPORTED` (that of `NVA_ERROR_CAPABILITY`) and `INTERNAL`, and `HANDLE` for an instance that is not there. A call that fails changes nothing. `new` works without the engine of the widget if that can be missing: the instance says so with an event.
- **The widget** belongs to the instance, and whoever shows it may hold it too, as its platform counts that. With GTK the instance has a reference of its own, and no floating one is left. A window of Win32 is made as a child of `HWND_MESSAGE` with its natural size, in the pixels of the scale that it has there. If the node is disabled, the window around it is, of which Windows tells it nothing; Nativane has it painted anew then, so one that draws itself can ask each window around it with `IsWindowEnabled`. AppKit has no disabled views: there the view of Nativane around the widget answers `isEnabled`, as an `NSControl` does, and what is in it is drawn anew when that changes. It is a leaf with a natural size as any content of a NativeHost (section 6).
- **A drawing** is checked as a whole before anything of it is shown, whoever has written it: a list that ends within a shape, a length that is not that of what comes, a code that there is not, NaN and infinity, and bytes of the text that no shape has are the error `value`, and the drawing before stays. For a library in Rust the generated code does this, and the message names the shape and its field. Which roles there are only the library knows.
- **`free`** may come at any time but while a function of the instance runs or within an internal event (see below), also while the widget is shown or while something is loading. The instance gives up its widget, on Win32 it destroys the window, and calls nobody any more.
- **Threads.** Everything happens on the thread that has called `new`, also the events. A library that works on other threads brings the result back itself.
- **Once in a process.** On macOS a process has the code of an extension once, as it has that of Nativane (section 8): not its library beside its crate. A class of Objective-C has one name in a process. For a fixed name, as the classes of the canvas have, objc2 panics the second time; for one that it makes itself, as for the class of the sample, it takes the class that is there, with the code of the first.
- **Events** are called at any time after the function was given, but never by a `set_...`: only what the user, the engine, a call, `enter` or `click_part` causes is an event. So `reset` changes the number as the user does, and whoever follows the number hears of it. An event that names a property tells of a change that the widget shows already. Whoever gets an event may not call the library before it has returned, and texts are valid until then. NULL takes a function away.
- **An internal event** without a property, such as `frame` of the canvas, asks code of the package for something that the platform needs now, as `parts` asks for the parts. The library tells it from what the platform calls: when a layout is done and the picture comes next, or when somebody wants to give the widget the focus. It never tells it within a function of its own that was called, though a `set_...` may be the reason for it; only a stand-in does, which has no loop. Whoever gets it may call the library, and what it has asked for is there when it returns. It only computes, like the function of `map` (section 4): the binding calls it at once, not in a turn, refuses a change of a state in it, and tells its errors in the next turn. **`free` never comes within it:** if the node ends there, whatever ends it, the binding keeps the instance until the function has returned to the library, and frees it then, in the next turn or with the end of the application. At present only the binding for Rust does so; those of the other languages follow with their pens. The library calls it from what the platform calls. A panic of Rust in it does not go through that: on every platform it does what a panic in a handler does, as it goes on as one in a posted callback. So `run` returns with it on macOS and Windows; with GTK4 it ends the process, as every panic in a turn does there (section 10, [ADR 0011](adr/0011-c-abi-numbers-and-plain-calls.md)). Without a screen the turn ends with it, and in a browser, where a panic cannot be caught, it ends the WebAssembly call as any panic does.
- **Before the function is there.** A library keeps what has happened until the function for it is given: that the engine is missing may be known within `new`. No function is called within `new` or `..._on_...`, but as soon as the loop comes back to the library.
- **`set_...`** with the value that is there already does nothing, as the handler of an edit usually sets it again. It returns 0 if the widget has the value now, and 1, `KEPT` in the header, if it has understood the value and keeps what it shows, which goes by another value: the one that its last event for this property has told. So a browser view that was given an address, and was led on from there to another one, stays where it is when it is given the first one again. That is no error. The binding then leaves everything as that event has left it, so an agent goes on to read what the widget shows. A status above 1 is taken as 0.
- **What the user has not done** the library does not do: it prints nothing, and it does not take the focus.
- **Version.** A binding asks for it before anything else and refuses a library that does not serve it, by the rules of section 8: the same major version and at least the minor one, and before 1.0 the same of both.

**In Rust** the author does not write these functions but implements the trait `library::Stepper` that is generated, with one method for each, and `widget_address`, which is the widget as the other languages get it. The method of a property with `keeps` returns `library::Given`, which is `Taken` or `Kept`. The type that implements it is `platform::Stepper` of the same crate, and its end is `free`. A function that takes NULL away is one that does nothing there. A panic is the error `internal`, and an instance that was freed or belongs to another thread is an error too. A kind with shapes has the method `draw`, which gets them as a list of `library::StepperShape`, an enum with a variant for each. The crate has the feature `c-abi`, which adds the exported functions made from the trait, and the feature `nativane`, on by default, which adds the binding for Rust and is off for the shared library.

### In an application

`stepper(ui)`, in Go `sample.NewStepper(ui)`, makes a node and returns a handle of the type of the extension. It can be a child wherever a node can. It has the properties, events and calls of the description, the properties that every host has (`id`, `visible`, `enabled`, `accessible_label`, `accessible_description`, those of the layout), `follow`, `focus`, `detach` and `destroy`, and a context menu. What is for the widget of a host alone, such as `content`, it does not have.

- **A property** takes a value or a signal. A value goes to the widget at once, unless an event waits (see below). A signal is followed as with `follow`, so first in the next turn; a value or another signal that is given later takes its place. A value that the library refuses changes nothing, also if it had to wait: the signal that was followed still is.
- **A handler** runs in the turn after the event, as if it had been posted: the one that is there by then. A second one replaces the first. It does not run any more once the node has ended.
- **A value of an enum that the binding does not know,** which a library that is newer may tell from 1.0 on, runs no handler. It is an error with the type, the method that sets the handler and the number, at the line that has set the handler or else the one that has made the node. Everything after goes on, also the comparison with the signal below, and so it does after a handler that fails in any other way. Rust cannot hold such a value, and its binding has the enum of the library itself.
- **What the user does wins over what is older,** as with "Fast typing" in section 3. While an event that names a property waits for its turn, the binding gives the widget no value of this property. After the handler of the last one, and all that this has caused, it compares the signal that the property follows with what the event said that the widget has, and gives the value to the widget if it is another one. So a handler that rounds a number is seen, and an edit that no handler takes over is undone. A plain value that is given while an event waits is given after the last one too, as in `reset().amount(4)`, whose call causes an event. It is dropped if the handler of an older event has given it, as the next one tells of something newer. Without a signal or such a value the edit stays.
- **A call** goes to the widget at once, and returns the handle if the description has no result for it. Else it returns the value, or several in their order: as a tuple in Rust, Python and C++, and as several results in Go. After an error they are 0 and false.
- **A drawing** is written with a `StepperDrawing`, in C++ `stepper_drawing`, which has a method for each shape, and is given to `draw`. A point, a rect and a colour are two or four plain numbers there. A pen with types of its own is written by hand on it, in the package of the extension. What is `internal` it reaches as follows: in Rust it is `pub(crate)`, in Go it begins with a small letter, in Python its name ends with `_` and is not exported, and in C++ it is private with the struct `detail::stepper_internals` as a friend. If `new` is internal, the class of C++ is in `detail`, and the generated header includes `<prefix>_by_hand.hpp` at its end.
- **Errors** are collected or told like those of any other method: with the type of the extension, the method, and the line of the application, never one in the extension: in Go and Python no line of the whole package of the binding is named, and in C++ and Rust the line is that of the call of the method, so a function of the extension that wraps one passes `where` on, or has `#[track_caller]`. If the node cannot be made, because the library is missing for example, the method is `new`, and the handle can be used without further errors. What a library refuses that an agent has asked for is `enter` or `click_part`, with the line that has made the node.
- **Without a screen,** or without a widget, the instance is made, but nothing is shown. In Go, a widget next to a library of Nativane that has no function to show one is an error.
- **The end.** The instance is freed when its node ends, whatever ends that.
- **For an agent** the type of the node is the name in the description, such as `Stepper`, in every language, also in C++, whose errors have its own spelling, as for our own kinds. It is shown with its value and its parts, and `set_value` and `click` on a part are `enter` and `click_part` (section 7). A number as value is written as `%.15g` of C writes it, with up to 17 digits if fewer do not give it back, such as `1e-07`, and infinity as `inf`; a value of an enum that the binding does not know is its number.

### Names

| | `nativane-sample` | of others: `acme-gauge` |
|---|---|---|
| shared library | `libnativane_sample.so`, `.dylib`, `nativane_sample.dll` | `libacme_gauge.so` |
| C header, prefix | `nativane_sample.h`, `nativane_sample_` | `acme_gauge.h`, `acme_gauge_` |
| Rust crate | `nativane-sample`, `nativane_sample::stepper` | `acme-gauge` |
| C++ | `<nativane_sample.hpp>`, `nativane_sample::stepper`; CMake package and target `nativane-sample`, `nativane-sample::nativane-sample` | `<acme_gauge.hpp>` |
| Python package | `nativane-sample`, imported as `nativane_sample` | `acme-gauge` |
| Go | the module in the description, whose last part that is not `go` names the package | the same |
| variable for a library elsewhere, in Python | `NATIVANE_SAMPLE_LIBRARY` | `ACME_GAUGE_LIBRARY` |

Names that begin with `nativane` are for the extensions of this project. In Go, a kind that is called like its package is made by `New`.

As the API is the same in every language, a name in a description is refused if it is a word of C, C++, Python, Go or Rust, or one that the generated code or the frame around it uses in one of them; the message says which. So are two entries that would make one name in a language. The package and the last part of its module for Go may be no such word either.

### The canvas

`nativane-canvas` in `extensions/canvas` shows what a function of the application draws, on every platform with the means of the platform: GSK and Pango with GTK4, Direct2D and DirectWrite with Win32, Core Graphics and the texts of AppKit on macOS, Canvas 2D in a browser. The pens in C++, Python and Go are not there yet. No other language than Rust runs in a browser. `canvas(ui, value, draw)` makes a node of the kind `Canvas`, which has the property `value`, the name of the chosen part, and the event `change`. How the node is written in each language is next to the page for agents, `making.md`.

- **When `draw` runs:** when the state or signal `value` has changed, the size, or the chosen part, and for each picture while something glides. Never else. For a new value it runs once after each handler, as `follow` does, however often that has set a state. If the size or the chosen part changes in the same turn, it may run once more for that, and the picture shows the last drawing. It begins with an empty drawing each time. A new size, a choice and a glide are drawn right before the picture that shows them, so there is no picture without the drawing, nor one with that of another size. If somebody asks who takes the focus before there was a layout, as a Dialog does that comes up, it runs for that too, with the frame that Nativane has computed. So a canvas takes the first focus and that of `focus` as every other control. With a width or a height of 0 it does not run. A canvas that is hidden or out of view is drawn as any other, so that it is right when it comes back.
- **It only draws.** What holds for the function of `map` (section 4) holds for it: to read another state or signal is an error with the line that has made the canvas, and to set a state is one with its own line. If it destroys its canvas, that is an error with the line that has made the canvas.
- **An error in a drawing** names the type `Pen`, the method and the line of the application. The first one is told, nothing glides on, and the drawing before stays until there is another reason to draw: with the same value, size and chosen part it is not tried again, whoever asks for the parts. It is an error to draw with a number that is infinite or none, with a place, a size, a radius or a line of more than 16,777,216 on either side of 0, or with a font of more than 8,192, as far beyond that a platform shows nothing at all, to give a name two values in `glide`, a font less than 0 and a colour that is none. It is none if something is less than nothing wide or high, as in a small window, or has a radius below 0: that shows nothing.
- **Places** are in logical pixels from the upper left corner. What lies beyond the canvas is not seen, but the ring of the focus is, and so is what a letter has beyond the room of its text, as with a Label: the hook of a J at the left edge. Nothing beyond the canvas can be clicked. Shapes have smooth edges and are not moved to whole pixels.
- **`fill` and `stroke`** take a colour and how much of it covers what is below, from 0 to 1; what is outside is taken as the nearer of the two. The line of `stroke` lies with one half on each side of the edge, has round joints but at the corners of a `rect`, and ends where its last point is. `polyline` and `polygon` differ only in the line back to the first point.
- **Colours** are the roles `accent`, `text`, `muted`, `background` and `separator`, or one of the application for a light and one for a dark look. They are looked up with each picture, so another look needs no new drawing. A disabled canvas fades as the text of a Label does.
- **Texts** have the font of a Label, in its size or in that of `text_size`, which holds for the texts and the `measure` that follow in the drawing. The place is that of the upper left corner of the text, whose height is that of a Label with it.
- **`part(name, text, frame)`** makes a place a part that the user can choose, and says whether it is the chosen one, from the click on. Parts behave as the options of a RadioGroup (section 2): the order is that of the drawing, Tab goes to the chosen one or else to the first, the arrow keys choose, a click chooses when the button is let go on the part whose name was pressed, also if a new drawing has moved it, and Space chooses the one with the focus. Of two that overlap, the upper one is clicked. A button that is held when the canvas is disabled chooses nothing. Screen readers hear `text`, the place among the parts and which one is chosen. GTK does not pass the place on to the bus of the desktop; there a screen reader counts the buttons of the group. Enter does nothing, as the widget in a NativeHost keeps it from the primary button. A canvas without parts takes no focus, and is no group for a screen reader but a picture, with its `accessible_label` as its name.
- **A name that comes twice** is that of the first part. The other one cannot be chosen, nor can one without a name, and the inspection has an issue for both. A `value` that no part has chooses none.
- **`glide(name, value, seconds)`** is `value`, or a number evenly on the way there from the last one of this name. It ends at the value exactly. A new value on the way goes on from where the last picture was. The first value of a name is there at once, and so is that of a name which the drawing before did not have, every one while the user cannot see the canvas, because it is hidden, out of view or has not been in a picture yet, and every one if the user has switched animations off.
- **After a click** the next drawing shows the choice, whatever the application does with it. If no handler takes it over, the drawing after that shows the value of the application again.
- **On Windows** the same holds, with these differences. A window cannot draw beyond its edge. So the ring of the focus, which is the dotted line of the controls of Windows, stays inside there and may lie over the part, and what a letter has beyond the room of its text is cut off at the edge, as a Label of Windows cuts it off. The ring shows once the user takes the keyboard. The arrow keys go around at the ends, as in a RadioGroup there. A screen reader is told the place of each part, and hears the `accessible_label` as the name of the group too. The colours are those of `nativane-win32`, `muted` is that of a placeholder and `separator` that of the line of a Separator. With a contrast theme `accent` is the colour of what is selected, and a disabled canvas has the theme's colour for that in all roles but `background`; a colour of the application fades. The pen draws within the layout, so also for a new size while the canvas is hidden. What glides goes by a timer of about 60 ticks in a second, also on a screen with more pictures, as Windows has no clock of the pictures that does not block. That a canvas is covered by other windows Windows does not say, so things glide there as if they were seen.
- **In a browser** the same holds, with these differences. The arrow keys go around at the ends, as in its RadioGroup; with Shift they do the same, and with Ctrl, Meta or Alt they are the page's. The box of a part ends at the edge of the canvas, as one that sticks out would give the page something to scroll to, and the ring is around that box; a part that lies wholly outside has an empty one, and is there for the keys and a screen reader as any other. What is in the canvas is in a shadow root: the style sheets of the page reach its element, not the parts. A screen reader is told the place of each part, but has nothing of a disabled canvas: its NativeHost is `inert`, which takes it out of what a screen reader sees. A Label of the browser keeps its colour when it is disabled; a canvas fades all the same. With forced colours it is grey instead, as a disabled control is: `background` stays the colour of the page, every other colour, also one of the application, is that grey, and a text in it has a ground of the page's colour behind it, so that it is seen on what is filled. The accent and the separator are those of `nativane-web`, and the ring of the focus is that of the browser. A text is as high as the line of a Label, 20 pixels, or in another size as high as its font. The pen is asked again for a font that the page loads or for another size of its text. A rule of the page that gives the canvas another family alone, which Nativane's own font keeps a page from doing by inheritance, is seen with the next drawing. A page that scales the canvas with a CSS transform stretches its pixels.
- **On macOS** the same holds, with these differences. A click does not give the canvas the focus, as no button of macOS takes it with a click; if the canvas has it, it goes to the part that was clicked. A click on a part in a window that is not in front chooses it, as one on a button does. Tab reaches the canvas only with the setting "Keyboard navigation", as a RadioGroup there (section 2). `focus` and the first focus of a Dialog reach it in any case, as every view in a NativeHost that accepts the focus. The arrow keys go around at the ends, as in a RadioGroup there. A screen reader is told the place of each part, and hears the `accessible_label` as the name of the group too. The colours are those of the system: `accent` is the accent colour of the user, `text` that of a Label, `muted` that of a second label and `separator` that of the line of a Separator, each also for "Increase contrast". The whole drawing of a disabled canvas fades as much as the text of a Label. The pen draws within the layout, so also for a new size while the canvas is hidden. What glides goes by the clock of the screen that the canvas is on, and before macOS 14 by a timer of 60 ticks in a second. It ends if the window is covered as a whole or the screen is off, at the latest after a quarter of a second.

### What a third party does

1. Write the description, and choose the platforms.
2. Run `nativane-bindgen <description> <directory>`. It writes the files, and with `--check` it only says which are out of date.
3. In Rust implement the trait for each platform; in C write the functions of the header.
4. Build the shared library, and put it into the package of each language. For a library in Rust, `scripts/release/extension.sh build` does both and makes the packages that others get ([extensions.md](extensions.md#9-make-the-packages)); they are of one platform, and the wheel and the module of Go require the minor version of Nativane that they were made with.
5. Try it with a program of each language, and with `NATIVANE_INSPECT=1` look at it as an agent does.

The generator writes nothing into a package but its own files, which nobody edits, and it replaces no file that has no line with `@generated`. What is written by hand lies next to them:

| Generated | Next to it, by hand |
|---|---|
| `include/<prefix>.h` and `.hpp` | `CMakeLists.txt`, and with an internal `new` `include/<prefix>_by_hand.hpp` |
| `src/generated.rs` | `Cargo.toml`, `src/lib.rs` with `mod generated; pub use generated::*;`, and the module `platform` |
| `python/src/<prefix>/_generated.py` and `py.typed` | `pyproject.toml`, and `__init__.py` with `from ._generated import *` |
| `go/generated.go` and `go/<prefix>.h` | `go/go.mod` |
| `skills/<name>/SKILL.md` | with an internal `new` `making.md`, to which it refers |

An application in C++ includes the header of its platform, such as `<nativane/gtk.hpp>`, before that of the extension. Without it a widget cannot be shown, which is an error of `new`.
