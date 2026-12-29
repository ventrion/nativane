---
name: nativane
description: Writing and debugging applications with Nativane, a UI toolkit for native applications written as code in Rust, C++, Python or Go (GTK4 controls on Linux, those of Win32 on Windows and of AppKit on macOS, and for Rust HTML controls in a browser). Use when creating or changing a window, form or list with Nativane, when code imports or depends on nativane, or when looking at and operating a running Nativane application with the `nativane` command or its MCP tools.
---
<!-- Generated from the API of Nativane. Do not edit. -->

# Nativane

An application is a function that makes nodes and states. The controls are those of the platform, and a running application can be inspected and operated from outside, so that you can check what you have written.

Read the reference of your language before you write code. It has how to depend on Nativane, a whole application, and every kind of node, property and event with its signature:

- [Rust](reference/rust.md): Linux with GTK4, Windows, macOS, and the browser
- [C++20](reference/cpp.md), [Python 3.11+](reference/python.md), [Go 1.24+](reference/go.md): Linux with GTK4, Windows, and macOS

## What there is

The kinds of node are `Window`, `Dialog`, `Message`, `OpenDialog`, `SaveDialog`, `Column`, `Row`, `Grid`, `ScrollView`, `Tabs`, `Tab`, `Label`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Image`, `Select`, `RadioGroup`, `Table`, `TableColumn`, `Separator`, `Menu`, `MenuItem`, `List`, `NativeHost`. A `NativeHost` takes a widget of the platform, which is how anything else gets into an interface.

## What there is not

Do not search for these, they do not exist yet:

- No tree view, password field, spin box, chooser of dates or colors, image, or field that both takes text and offers options. For the rest, put a widget of the platform into a NativeHost.
- No tooltips, timers, drag and drop or notifications. No way to read or set how far a ScrollView is scrolled, only to scroll to a node. No way to ask whether the platform has menus or dialogs for files.
- No styling: no fonts, colors or borders. Controls look as the platform draws them.
- The browser has only Rust, and shows no Menus, also no context menus: the same program runs without them there, so give what matters a Button too. Applications in C++, Python and Go run on Linux, Windows and macOS.
- Nothing is published in a registry: depend on a checkout or the repository, `https://github.com/ventrion/nativane`.

## How an application is written

1. Start an application with an id that has two parts or more, such as `org.example.Notes`, and a function that builds the interface.
2. In it, make one Window with one child, usually a Column, and put everything into that. Its Menus are further children of the Window.
3. A node is a handle. Its methods set properties and handlers, while the interface is built and later, from a handler.
4. What changes lives in a state. Properties follow states, and signals that are computed from them. State goes one way: a TextInput, TextArea, Checkbox, Toggle, Slider, Select, RadioGroup or Tabs whose value follows a state needs a change handler that sets the state, and so does a Table whose `selection` follows one.
5. Give every node that is operated, or whose value you want to check, an `id` of its own. In a list, put the number of the entry into the id, such as `remove-3`.
6. Give every TextInput and TextArea an `accessible_label`. A placeholder is not a name.
7. A wrong call does not fail where it is made. The errors of the build function come out of the start together, later ones go to an error handler or stderr. Read them.
8. Handlers run on the thread of the application, one after the other. Another thread hands its results over (`sender` in Rust, `post` elsewhere).

## Which control

| For | Take |
|---|---|
| On or off | Checkbox; Toggle for a setting that takes effect at once |
| One of a few options, all in sight | RadioGroup; Select for more than about five |
| A number | Slider where about is enough, a TextInput where it must be exact |
| A few entries | a Column with a Row for each |
| Many records of texts, to select and sort | Table |
| Many records with buttons or fields in each row | List: all rows equally high, nothing selected |
| Commands | Buttons, Menus of a Window, a `context_menu` of one node |

## Layout: do and don't

Layout is CSS flexbox. A Column places its children from top to bottom, a Row from left to right, and a Grid in rows of `columns` cells, which the children fill row by row. `gap` is the space between children, `padding` that around them, in logical pixels.

- **Do** set `align` to `stretch` on a Column whose fields, rows and buttons should fill its width. **Don't** expect children to stretch by themselves: `align` is `start`, and each child has its natural size.
- **Do** give `grow` 1 to the child that takes the rest of a Row or Column, such as the TextInput next to a Button. **Don't** expect `grow` or `justify` to do anything in a Row that is only as wide as its children: it has no free space. Stretch the Row, with `align` of the Column around it or its own `align_self`.
- **Do** build a form as a Grid of two columns, a Label and its field by turns, with `grow` 1 on the fields: their column takes the rest of the width. **Don't** count cells: an invisible child takes none, so hide a Label with its field. `column_span` lets a child take several columns of its row; it counts only in a Grid and has no effect elsewhere. A child that spans makes no column wider, so put what is wider than the form, such as several buttons, below the Grid in a Column. **Don't** expect a ScrollView in a Grid to scroll without a `height` or `max_height`.
- **Do** leave the height of a Label to the layout. **Don't** set `height` on a text that may wrap: what does not fit is cut off (`text_clipped`).
- **Do** read `width` and `height` of a Window as the first size of its content. **Don't** rely on them as a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. In a browser the page gives the window its size.
- **Do** put what may not fit into a ScrollView. Its one child is usually a Column. **Do** let it fill its container in the direction in which it scrolls, or give it a `height`: in a Column with `grow` 1, in a Row with `align` `stretch` of the Row. The containers around it fill theirs in the same way, up to the Window. Then it takes what the others leave, at least 100 pixels, whatever is in it. **Don't** leave that out: its content then counts, and what is next to it may get too little room and stick out. In a Row without `stretch` it is as high as its content, sticks out, and does not scroll. Call `scroll_into_view` on a node to show it.
- **Don't** make lists of thousands of nodes: every node has a control, also one that is out of view. A Table and a List name records by keys and scroll by themselves: give them `grow` or a `height`, no ScrollView. The application sorts when a header is clicked.
- **Do** hide a node with `visible` false: it takes no space and no gap. It keeps its state.
- **Do** ask a question with up to three answers, or tell something, with a Message: it looks as the platform has it, and each button has a handler. The first answer destroys it, so make a new one each time. **Don't** look for a call that waits for the answer: there is none.
- **Do** let the user choose files with an OpenDialog, and the place for one with a SaveDialog. The handler of `confirm` gets full paths; reading and writing is up to you. Opening one is no error on the web, but only runs `cancel`, as a page never learns a path.
- **Do** ask for anything else that the user has to say before going on with a Dialog: make it, give it one child, and `open` it over the window. What follows belongs into the handlers of its buttons, which call `close`. Mark the button that confirms with `primary`, so that Enter presses it.
- **Do** copy a link or a code with `ui.copy_text`, and read a text with `ui.paste_text`, whose handler runs later. **Don't** build copy and paste for text fields: they have both.
- **Do** give a Tab a `key` where its text changes, as in "Inbox (3)": `value` of the Tabs names the page by its `key`, or by its text without one. All pages exist at once; the Tabs are as large as the largest, so put a long page into a ScrollView.
- **Don't** put a second child into a Window (Menus aside), a Dialog, a ScrollView or a Tab. Put a Column into it.

## The loop: start, look, operate, correct

The command `nativane` looks at a running application and operates it as a user would. Install it from a checkout in `../nativane`:

```sh
cargo install --locked --path ../nativane/crates/nativane-cli
```

Start the application with the variable `NATIVANE_INSPECT=1`, as your reference shows (in Rust, with the feature `inspect`), in the background or in another terminal. It needs a display; on a machine without one, run it under `xvfb-run`. On macOS, `NATIVANE_BACKGROUND=1` keeps its windows behind those of the user and gives it a clipboard of its own. Then ask for the tree and the issues. This is a first try at a list of tasks:

```text
$ nativane tree
main  Window  "Tasks"  0,0 360x190
  'main/column[0]'  Column  0,0 360x190
    hint  Label  "Type a task and press Enter. Tick it off when you have done it."  16,16 328x20
    new  TextInput  value=""  16,48 328x34  focused
    'main/column[0]/row[0]'  Row  16,94 328x34
      'main/column[0]/row[0]/checkbox[0]'  Checkbox  "Buy milk"  0,4 226x26
      'main/column[0]/row[0]/button[0]'  Button  "Remove"  234,0 94x34
    'main/column[0]/row[1]'  Row  16,140 328x34
      'main/column[0]/row[1]/checkbox[0]'  Checkbox  "Call Ada"  0,4 226x26
      'main/column[0]/row[1]/button[0]'  Button  "Remove"  234,0 94x34
$ nativane issues
hint  text_clipped  At its width of 328 the text needs a height of 35 but the Label is only 20 high: make it at least 35 high or shorten the text.
new  missing_accessible_name  The TextInput has no name for assistive technology: set accessible_label, as a placeholder is not a name.
'main/column[0]/row[0]/button[0]'  duplicate_id  The id "remove" belongs to 2 nodes: give each of them its own id (main/column[0]/row[0]/button[0], main/column[0]/row[1]/button[0]).
```

A line of the tree is: id (or path, for a node without an id), kind, text or value, `x,y widthxheight` relative to the parent, and states such as `focused`, `disabled`, `hidden`, `checked` or `out-of-view`, for what the user has to scroll to. Without an id a node has a path, which you pass quoted.

Correct the source, stop the application, start it again, and ask again. Then operate it and check what it shows. Here is the finished list of tasks, as in every reference:

```text
$ nativane issues
nativane: no issues
$ nativane set-value new "Buy milk"
new  TextInput  value="Buy milk"  0,0 257x34  focused
$ nativane submit new
new  TextInput  value=""  0,0 257x34  focused
$ nativane toggle done-1
done-1  Checkbox  "Buy milk"  0,4 226x26  checked
$ nativane tree
main  Window  "Tasks"  0,0 360x150
  'main/column[0]'  Column  0,0 360x150
    'main/column[0]/row[0]'  Row  16,16 328x34
      new  TextInput  value=""  0,0 257x34  focused
      add  Button  "Add"  265,0 63x34  disabled
    list  Column  16,62 328x34
      task-1  Row  0,0 328x34
        done-1  Checkbox  "Buy milk"  0,4 226x26  checked
        remove-1  Button  "Remove"  234,0 94x34
    'main/column[0]/row[1]'  Row  16,108 328x26
      count  Label  "0 open"  0,4 217x18
      open-only  Checkbox  "Open only"  225,0 103x26
$ nativane node count
count  Label  "0 open"  grow=1  0,4 217x18
$ nativane click add
nativane: refused (disabled): add: the node is disabled
Do what enables it first, such as filling in what is required; `nativane tree` marks what is disabled.
$ nativane screenshot --output tasks.png
$ nativane close main
nativane: main is gone
```

Then try a narrow and a wide window, as most faults of a layout show only there: `resize <target> 400x600`, look at `tree` and `issues`, then `resize <target> 1200x`. A part left out, as here the height, keeps what there is. It does what a user does with the border, so no source and no property changes, and the line it prints has the size that the window got: it is never smaller than its content needs.

The commands: `tree`, `node <target>`, `issues`, `click`, `set-value <target> <value>`, `toggle`, `submit` (Enter in a TextInput), `focus`, `scroll-to`, `close`, `resize <target> <width>x<height>` and `screenshot [target] --output <file>`. `--json` prints an answer as JSON. With several applications running, `--pid` chooses. Exit codes: 0 success, 1 `issues` found some, 2 wrong usage, 3 failed (no application, no such node, a refused action, an error of the application).

What is not obvious about the actions:

- A MenuItem is a node: `click` it without opening its menu, also in a context menu. No action presses keys, so no shortcut.
- A Table prints a line for each row in view, with its key and texts; `node <target> --rows 500-599` prints others. `set-value <target> <key>...` selects the rows with these keys as the user would (several need `multiple`), `submit` is Enter on them, `scroll-to <target> <key>` brings a row into view, and `click` on a TableColumn is a click on its header. The nodes in the rows of a List are operated like any other; `scroll-to <list> <key>` brings a row into view.
- A Message is answered with its button: `click <target> confirm`, `reject` or `cancel`. What is behind a Message or a Dialog is refused as `covered`.
- An OpenDialog or a SaveDialog is answered with `set-value <target> <path>...` and full paths, as if the user had chosen them, or with `close`, which cancels. Do that also where a person could see the dialog: nothing else here reaches it, and it is in no screenshot.
- `close` asks, like a user who closes the window: the handler for `close_requested` runs, and the window stays unless it closes it. A window without that handler closes.
- `set-value` replaces the whole text as if the user had typed it: the change handler runs once, with the new text, which in a TextArea may have line breaks. On a Slider it takes a number within the limits, which goes to the nearest step.
- `click`, `set-value`, `toggle` and `submit` do not move the focus. `focus` does.
- An action on a node out of view in a ScrollView scrolls there first; `scroll-to` does only that.
- `resize` is refused in a browser, where the page decides the size: change the viewport or the element with the application there, as with `setViewportSize` of Playwright.

| Issue | What to do |
|---|---|
| `text_clipped` | Remove the fixed `height` or `width`, shorten the text, or make the node larger. |
| `overflow` | A node sticks out of its parent: remove a fixed size of the parent, or give the child less. |
| `zero_size` | Give the node content or a size; a NativeHost needs a widget and `grow`, or a width and a height; a ScrollView needs `grow` or `min_height` where the others leave it nothing. |
| `duplicate_id` | Give each node its own id. |
| `duplicate_shortcut` | Give each MenuItem of a Window its own `shortcut`. |
| `missing_accessible_name` | Set `text`, or `accessible_label`. |
| `frame_mismatch` | The platform did not give a node the frame of the layout: report it. |

`issues` finds defects of form, not wrong behaviour: operate the interface and compare what it shows with what you expect. Look at a screenshot for what a tree does not say (not in a browser).

In a browser there is no socket: the same protocol is the function `window.__nativane__(message)` of the page, for whoever controls the page, such as Playwright. It exists only in a build with the feature `inspect`, if `window.NATIVANE_INSPECT = "1"` is set before the application starts.

## As an MCP server

For an agent that speaks the Model Context Protocol, `nativane mcp` offers the same as tools (`apps`, `tree`, `node`, `issues`, `screenshot`, `action`). With `nativane` on the `PATH`, the configuration is:

```json
{
  "mcpServers": {
    "nativane": { "command": "nativane", "args": ["mcp"] }
  }
}
```

Starting and stopping the application is not part of it: do that yourself.
