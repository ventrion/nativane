<!-- Generated from the API of Nativane. Do not edit. -->
# Nativane in Go

The API of Nativane for applications in Go, on Linux with GTK4, and on Windows and macOS with their own controls. [SKILL.md](../SKILL.md) has what holds for every language: the layout rules, and how to look at and operate a running application. `nativane skill install` puts this skill into your project; `cargo install --locked nativane-cli` installs the command.

Contents: [Depend on it](#depend-on-it), [A whole application](#a-whole-application), [How it works](#how-it-works), [States and signals](#states-and-signals), [Rows that come and go](#rows-that-come-and-go), [Many records](#many-records), [Other goroutines](#other-goroutines), [Errors](#errors), [Quitting](#quitting), [Widgets of the platform](#widgets-of-the-platform), [In an application that you have](#in-an-application-that-you-have), [Node kinds](#node-kinds), [Shared properties](#shared-properties), [Other methods](#other-methods), [Enums](#enums).

## Depend on it

The module stands on a shared library, which each release has in an archive. It needs Go 1.24 or later with cgo, so a C compiler: on Windows a GCC such as MinGW-w64, on macOS the command line tools of Xcode (`xcode-select --install`). On Linux it needs GTK 4.14 or later and glibc 2.39 or later, as in Ubuntu 24.04, Debian 13 and Fedora 40. In the directory of the application, get the library first.

On Linux, for an ARM processor with `aarch64` in place of `x86_64`:

```sh
curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-linux-x86_64.tar.gz | tar xz
```

On macOS, for both processors:

```sh
curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-macos-universal.tar.gz | tar xz
```

On Windows, in PowerShell:

```powershell
curl.exe -LO https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-windows-x86_64.zip
Expand-Archive nativane-0.2.0-windows-x86_64.zip .
```

Then the module of the same version, and say where the library is, here for Linux:

```sh
go get github.com/ventrion/nativane/bindings/go@v0.2.0
lib=$PWD/nativane-0.2.0-linux-x86_64/lib
export CGO_LDFLAGS="'-L$lib' '-Wl,-rpath,$lib'"
```

On macOS only the name of the directory differs. On Windows, where the program finds the library through `PATH`:

```powershell
go get github.com/ventrion/nativane/bindings/go@v0.2.0
$lib = "$PWD\nativane-0.2.0-windows-x86_64\bin"
$env:CGO_LDFLAGS = "`"-L$lib`""
$env:PATH = "$lib;$env:PATH"
```

This is an alpha: a new version may break an application.

The import is `nativane "github.com/ventrion/nativane/bindings/go"`. Start the application, here with the inspection switched on, which the library has by default:

```sh
NATIVANE_INSPECT=1 go run .
```

```powershell
$env:NATIVANE_INSPECT = 1
go run .
```

For a program that you give to others, put the library next to it, with `-Wl,-rpath,\$ORIGIN` in `CGO_LDFLAGS`, on macOS with `-Wl,-rpath,@executable_path`; Windows needs neither. `-ldflags -H=windowsgui` makes a program for Windows without a console, where printed errors are lost.

For what is not released yet, use a checkout of the repository, here in `../nativane`, and build the library with Rust 1.92 or later. That needs on Linux the development files of GTK (`libgtk-4-dev` on Debian), and on Windows the build tools of Visual Studio:

```sh
(cd ../nativane && cargo build -p nativane-ffi)
go mod init example.com/notes
go mod edit -require github.com/ventrion/nativane/bindings/go@v0.0.0 \
    -replace github.com/ventrion/nativane/bindings/go=../nativane/bindings/go
# Go splits it at spaces, but not what is in quotes of its own.
export CGO_LDFLAGS="'-L$PWD/../nativane/target/debug' '-Wl,-rpath,$PWD/../nativane/target/debug'"
```

This is the same on macOS, where the linker warns of duplicates that it ignores. On Windows, in PowerShell:

```powershell
cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
# In a directory of its own: next to it, cargo leaves a static library that the
# linker would take instead.
mkdir lib
copy ..\nativane\target\debug\nativane_ffi.dll lib
go mod init example.com/notes
go mod edit -require "github.com/ventrion/nativane/bindings/go@v0.0.0" `
    -replace "github.com/ventrion/nativane/bindings/go=../nativane/bindings/go"
# Go splits it at spaces, but not what is in quotes of its own.
$env:CGO_LDFLAGS = "`"-L$PWD\lib`""
# Windows looks for the library here, or next to the program.
$env:PATH = "$PWD\lib;$env:PATH"
```

On macOS, call `Run` from `main`: only the first thread of the process may have windows, which importing the package keeps for the goroutine of `main`. On another goroutine `Run` returns an error, also in a test, which hands the call to `TestMain`. Command and Q asks every window to close, as the user does with its button. `NATIVANE_BACKGROUND=1` keeps the windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

## A whole application

A list of tasks: Enter or the button adds one, a check box ticks it off, a button removes it, a label counts the open ones, and a filter hides those that are done.

```go
import (
	"fmt"
	"log"
	"maps"
	"strings"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// tasks says whether each task is done, by its number.
type tasks = map[int]bool

func main() {
	if err := nativane.NewApp("dev.nativane.Tasks").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	made := nativane.NewState(ui, 0)
	all := nativane.NewState(ui, tasks{})
	draft := nativane.NewState(ui, "")
	isOpenOnly := nativane.NewState(ui, false)

	list := ui.Column().ID("list").Gap(4).Align(nativane.AlignStretch)
	input := ui.TextInput().
		ID("new").
		AccessibleLabel("New task").
		Placeholder("What is to do?").
		Grow(1).
		BindValue(draft).
		OnChange(draft.Set).
		Focus()

	// The same for Enter in the input and for the button.
	add := func() {
		title := strings.TrimSpace(draft.Get())
		if title == "" {
			return
		}
		number := made.Get() + 1
		made.Set(number)
		all.Update(with(number, false))
		list.Child(row(ui, number, title, all, isOpenOnly))
		draft.Set("")
		input.Focus()
	}
	input.OnSubmit(add)

	open := nativane.Map(all, func(all tasks) string {
		count := 0
		for _, isDone := range all {
			if !isDone {
				count++
			}
		}
		return fmt.Sprint(count, " open")
	})
	isFilled := nativane.Map(draft, func(text string) bool {
		return strings.TrimSpace(text) != ""
	})

	ui.Window().ID("main").Title("Tasks").Width(360).Child(
		ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
			ui.Row().Gap(8).Children(
				input,
				ui.Button().ID("add").Text("Add").BindEnabled(isFilled).OnClick(add),
			),
			list,
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Label().ID("count").Grow(1).BindText(open),
				ui.Checkbox().ID("open-only").Text("Open only").OnChange(isOpenOnly.Set),
			),
		),
	)
	return nil
}

// with returns a copy of the tasks, in which one is as given.
func with(number int, isDone bool) func(tasks) tasks {
	return func(all tasks) tasks {
		all = maps.Clone(all)
		all[number] = isDone
		return all
	}
}

// row is one row of the list. What removes it takes its data out of the state
// too.
func row(
	ui nativane.UI, number int, title string,
	all *nativane.State[tasks], isOpenOnly *nativane.State[bool],
) nativane.Row {
	node := ui.Row().ID(fmt.Sprint("task-", number)).Gap(8).Align(nativane.AlignCenter)
	isShown := nativane.Combine(isOpenOnly, all, func(openOnly bool, all tasks) bool {
		return !(openOnly && all[number])
	})
	done := ui.Checkbox().ID(fmt.Sprint("done-", number)).Text(title).Grow(1).
		OnChange(func(isDone bool) { all.Update(with(number, isDone)) })
	remove := ui.Button().ID(fmt.Sprint("remove-", number)).Text("Remove").OnClick(func() {
		all.Update(func(all tasks) tasks {
			all = maps.Clone(all)
			delete(all, number)
			return all
		})
		node.Destroy()
	})
	return node.BindVisible(isShown).Children(done, remove)
}
```

## How it works

- `nativane.NewApp(id)` takes an id with at least two parts, such as `org.example.Notes`. `Run` calls the function that builds the interface with a `nativane.UI`, shows it, and returns when the last window has closed. The function returns an `error`, which `Run` returns too.
- `ui` makes everything: a method for each kind of node, `Post` and `Quit`. States are made with `nativane.NewState(ui, value)`, and the records of a table with `nativane.NewRecords(ui, items, key)`.
- A node is a handle with a method for each property and event. Each returns the handle, so calls can be chained, and the same call changes the node later: `label.Text("Done")`.
- A property has a method for a value, such as `Text`, and one for a signal, `BindText`, which takes a state as well.
- A window takes one child, usually a column. A node is shown only once it is in a window.
- A function that makes a part of an interface returns the type of the node, or `nativane.Child`. To give the nodes of a slice to `Children`, the slice has to be a `[]nativane.Child`.
- A number is a length in logical pixels, and equal insets on all sides. `PaddingInsets(nativane.Insets{Top, Right, Bottom, Left})` sets each side, and `nativane.Auto` is no fixed size.
- A handler replaces the one set before.
- A number is not a text: `fmt.Sprint(n)`.

## States and signals

`nativane.NewState(ui, value)` makes a `*nativane.State[T]`, which `Set` and `Update` change and `Get` reads. The function of `Update` returns the new value. `nativane.Map` and `nativane.Combine` derive a `nativane.Signal[T]`, which is read only. A derived signal is computed again only when one of its inputs changes. So it is an error if its function reads another state, signal or records with `Get`: name each with `Combine`, as in `nativane.Combine(nativane.Combine(a, b, f), c, g)`. A `*State[T]` is a `Signal[T]` too: give it to any `Bind...` method, `Map` or `Combine`. Every `Signal` has `Get`. A property that is given a signal with `Bind...` follows it; a property that is given a value stops following.

State goes one way. A control that the user changes, such as a text input, check box, select or slider, and that follows a state needs `OnChange` to set it, or what the user enters is undone. The values of a node cannot be read back from it: what the program needs later is in a state.

A value that Go cannot compare, such as a map or a slice, always counts as a change. Copy a map before you change it, as the example does with `maps.Clone`.

```go
name := nativane.NewState(ui, "")
isAccepted := nativane.NewState(ui, false)

// Derived signals are computed, not set. Map has one input, Combine two.
// Both are functions of the package, and a property takes a signal with the
// method that begins with Bind.
greeting := nativane.Map(name, func(name string) string { return "Hello, " + name })
isComplete := nativane.Combine(name, isAccepted, func(name string, isAccepted bool) bool {
	return name != "" && isAccepted
})

input := ui.TextInput().AccessibleLabel("Name").BindValue(name).OnChange(name.Set)
terms := ui.Checkbox().
	Text("I accept the terms").
	BindChecked(isAccepted).
	OnChange(isAccepted.Set)
clear := ui.Button().Text("Clear").OnClick(func() {
	name.Set("")
	// Update returns the new value.
	isAccepted.Update(func(bool) bool { return false })
})
greet := ui.Button().Text("Greet").BindEnabled(isComplete).OnClick(func() {
	fmt.Println("complete:", isComplete.Get(), name.Get())
})
column := ui.Column().Children(
	input, terms, ui.Label().BindText(greeting), clear, greet,
)
```

## Rows that come and go

A few entries are a column that gets a row for each, made in a handler and removed with `Destroy`; for many there are [records](#many-records). Keep the data of all rows in one state, with an id for each, as `tasks` above; what removes a row changes the state and destroys the row.

```go
list := ui.Column().Gap(4)
first := ui.Label().Text("First")
second := ui.Label().Text("Second")
list.Children(first, second)
list.Insert(0, ui.Label().Text("Before the first"))
// Takes a node out. It keeps its state and can be a child again.
second.Detach()
list.Child(second)
// Destroys a node: using it again is an error.
first.Destroy()
// Destroys all children.
list.Clear()
```

## Many records

A [Table](#table) shows texts of 100,000 items as easily as of ten: it asks only for those in view. The items are `*nativane.Records[T]`, made by `nativane.NewRecords(ui, items, key)`, which copies the slice; `key` returns a string that belongs to one item alone, such as a path. Everything about one of them uses this key, never a position. A change copies only the item that it is about, so do not keep such a list in a state.

The function of `nativane.TableRecords(table, files, ...)` returns the texts of one record, one for each column. It only computes: it changes nothing. If it uses something else, such as a unit that the user chooses, call `TableRecords` again when that changes; selection and position stay.

```go
files := nativane.NewRecords(ui, readFolder(), func(f File) string { return f.Path })
chosen := nativane.NewState(ui, []string{})

table := ui.Table().Grow(1).Children(
	ui.TableColumn().Text("Name").Grow(1).OnClick(func() {
		files.SortFunc(func(a, b File) int { return cmp.Compare(a.Name, b.Name) })
	}),
	ui.TableColumn().Text("Size").Width(90).TextAlign(nativane.TextAlignEnd).OnClick(func() {
		files.SortFunc(func(a, b File) int { return cmp.Compare(a.Size, b.Size) })
	}),
).OnChange(chosen.Set).OnSubmit(func() { open(chosen.Get()) })
nativane.TableRecords(table, files, func(f File) []string {
	return []string{f.Name, fmt.Sprint(f.Size, " kB")}
})

// It follows the selection and the records.
status := ui.Label().BindText(nativane.Map(files.Selected(chosen), func(found []File) string {
	size := 0
	for _, f := range found {
		size += f.Size
	}
	return fmt.Sprint(size, " kB selected")
}))

files.Update("src/main.rs", func(f *File) { f.Size = 14 })
```

| Method | What it does |
|---|---|
| `Get(key)` | The record, and whether there is one. |
| `Put(record)` | Replaces the one with the same key, or adds it at the end. |
| `Insert(index, record)` | Adds it at this place. |
| `Update(key, func(record *T) { ... })` | Changes one in place, and returns whether there was one. The key stays the same. |
| `Remove(key)` | Takes it out, and returns whether there was one. |
| `SortFunc(func(a, b T) int { ... })` | Sorts them. Records that come later are not sorted in. |
| `KeepSorted(column, func(a, b T) int { ... })` | A click on the header of the column sorts them by this order, and they stay sorted, see below. |
| `Set(records)` | Replaces all by the elements of a slice, which it copies. |
| `All()` | A copy of all of them, a `[]T` in their order, as to save them. |
| `nativane.MapRecords(files, func(records []T) R { ... })` | A signal of all of them, for example for their number. The function neither changes nor keeps the slice. |
| `Selected(keys)` | A signal of the records with the keys of another signal, a `[]T` in their order. What is gone is not in it. |

Two records with the same key, or an empty key, are an error, which changes nothing, and so is an `Update` of a record that was replaced while its function ran. `Get`, `Update` and `Remove` of a key that is gone do nothing. If the function for the texts panics, or returns another number of them, the rows stay empty and the handler of `App.OnError` learns of it. `Insert` and `Remove` move every record after theirs, so take many out with one `Set` of those that stay.

**Kept sorted.** Call `KeepSorted` once for each column. The first one named sorts at the start; a click on another sorts by that, a second click on the same one reverses, and the arrow shows it. Equal records keep their order, also reversed, the selection stays with its records, and the column's own click handler runs after the sort. A new, changed or replaced record goes to its place, so `SortFunc` and `Insert` are errors from then on. Do not sort by hand.

A [List](#list) shows the same records as rows of nodes:

```go
tasks := nativane.NewRecords(ui, readTasks(), func(t Task) string { return t.Key })
open := nativane.MapRecords(tasks, func(tasks []Task) string {
	count := 0
	for _, t := range tasks {
		if !t.IsDone {
			count++
		}
	}
	return fmt.Sprint(count, " open")
})

list := ui.List().RowHeight(30).Height(200)
// The row is built once. What may change is bound to the signal of the record.
nativane.ListRecords(list, tasks, func(task nativane.Signal[Task]) nativane.Child {
	return ui.Row().Children(
		ui.Checkbox().
			BindText(nativane.Map(task, func(t Task) string { return t.Title })).
			BindChecked(nativane.Map(task, func(t Task) bool { return t.IsDone })).
			OnChange(func(isDone bool) {
				tasks.Update(task.Get().Key, func(t *Task) { t.IsDone = isDone })
			}),
		ui.Button().Text("Remove").OnClick(func() { tasks.Remove(task.Get().Key) }),
	)
})

tasks.Put(Task{Key: "3", Title: "Water the plants"})
tasks.SortFunc(func(a, b Task) int { return cmp.Compare(a.Title, b.Title) })
list.ScrollTo("3")
```

## Menus and shortcuts

The menu bar and its items are described under [Menu](#menu) and [MenuItem](#menuitem).

`ContextMenu` gives any node that is in a container a Menu of its own, which opens with the right button; the [Table](#table) has an example. It is no child of the node, goes with it, and needs no `text`. Its items are those of the bar, but a shortcut there is only shown.

A shortcut is a text such as `"Ctrl+Shift+S"`: `Ctrl` (Command on macOS), `Alt` and `Shift`, then a letter, a digit, `Plus`, `Minus`, `F1` to `F12`, `Delete`, `Enter`, an arrow (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` or `PageDown`. A letter, a digit, `Plus` and `Minus` need `Ctrl`. Those of text fields, such as `Ctrl+C`, and `Ctrl+Q` belong to the roles and are an error here. The control with the focus comes first, so `Delete` deletes a character while the user types in a TextInput. On the web there are no menus and no shortcuts, and the same program runs without them.

## The clipboard

`ui.CopyText("…")` puts a text on the clipboard, for a button "Copy link", and `ui.PasteText(function)` reads the one that is there. Text fields copy and paste by themselves. The function runs once and never inside the call: many platforms answer later, and some ask the user before a program may read. It gets an empty text if there is none or the platform refuses. The handler of `App.OnError` is told why, if the platform says it. Each line break is `\n`. On Linux a text that was copied is gone when the application ends, unless the desktop has a clipboard manager, as the large ones do.

```go
copyLink := ui.Button().Text("Copy link").
	OnClick(func() { ui.CopyText("https://nativane.dev") })
address := nativane.NewState(ui, "")
paste := ui.Button().Text("Paste address").OnClick(func() {
	// Runs later, once. Without a text, or if the user refuses, it is empty.
	ui.PasteText(func(text string) {
		if text != "" {
			address.Set(text)
		}
	})
})
```

## Other goroutines

Only `ui.Post` and `ui.Quit` work on another goroutine; `Set` changes nothing there and `Get` returns the zero value. `Post` runs a function on the goroutine of the application, in its next turn. It returns false once the application is ending, as when its last window has closed; to tell a goroutine that waits or posts seldom, cancel a `context.Context` in `OnClosed` of the window. A handler that waits, for a channel for example, stops the whole interface. However much is posted, the window goes on to react, but the functions run later and later. So report at most as often as the screen changes, about 60 times in a second, and the last state instead of every step.

```go
status := nativane.NewState(ui, "Loading ...")
ui.Label().BindText(status)
go func() {
	// Post runs the function on the goroutine of the application. It
	// returns false once that has ended: then stop working.
	ui.Post(func() { status.Set("Done") })
}()
```

## Errors

No method of a node or state returns an error. `App.Run` returns all wrong calls of the build function together, as a `*nativane.BuildError` with file and line of each, and shows nothing. Later ones, and panics in handlers, go to the handler of `App.OnError`, or to stderr, and the application goes on.

```go
// Two wrong calls: the use of a destroyed node, and a value out of range.
build := func(ui nativane.UI) error {
	gone := ui.Label()
	gone.Destroy()
	gone.Text("too late")
	ui.Window().Child(ui.Column().Gap(-1))
	return nil
}
app := nativane.NewApp("dev.nativane.Notes")
// Gets the errors that arise after the interface was built.
app.OnError(func(err *nativane.Error) { log.Print(err) })
err := app.Run(build)
// All wrong calls of the build function: nothing was shown.
var wrong *nativane.BuildError
if errors.As(err, &wrong) {
	for _, one := range wrong.Errors {
		log.Print(one)
	}
}
```

## Quitting

The application ends when its last window closes. `ui.Quit` closes all windows without asking `OnCloseRequested`. It does not wait for posted functions, which then do not run; `ui.Post(ui.Quit)` ends after them:

```go
quit := ui.Button().Text("Quit").OnClick(ui.Quit)
```

`window.Close()` closes one window, without asking. To ask before the user closes a window, give it `OnCloseRequested`, as in the example of [Window](#window). A MenuItem with the role "quit" asks each window in the same way. Ctrl-C ends a Go program at once; catch it with `os/signal` and call `ui.Quit` if something has to be saved.

## Widgets of the platform

For a chart, a rating or a diagram with parts that the user chooses, take [the canvas](https://nativane.dev/docs/canvas/), the extension `nativane-canvas`. What else no kind of node offers, such as a video, is a widget of the platform in a `NativeHost`. Before you write a control that draws itself, read [A control of your own](own-control-go.md): it has the code for each platform, with keys, focus, a name for screen readers, dark colours and animation. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md) has the graphics card draw, with OpenGL, Direct3D or Metal.

On Linux it is one of GTK, with the package `github.com/ventrion/nativane/bindings/go/gtk`. `gtk.Content(host, widget)` takes the address of a `GtkWidget`, so it works with any binding of GTK4 for Go and with cgo. The example is under [NativeHost](#nativehost).

On Windows it is a window, given by its `HWND`, with the package `github.com/ventrion/nativane/bindings/go/win32`. Its `Control` makes one of the controls that Windows has:

```go
// The class of the control, its text, its styles, and its natural size.
const tabStop = 0x00010000 // WS_TABSTOP
calendar := win32.Control(ui, "SysMonthCal32", "", tabStop, 230, 165)
host := win32.Content(ui.NativeHost().AccessibleLabel("Calendar"), calendar)
```

An `HWND` of any other origin is a child window of the thread of the application whose parent is `HWND_MESSAGE`. It belongs to the application, which destroys it once the host has let it go. What a control tells its parent, such as `WM_NOTIFY`, comes back to the control with `OCM__BASE` added to the number of the message, where a procedure set with `SetWindowSubclass` gets it.

On macOS it is a view of AppKit, with the package `github.com/ventrion/nativane/bindings/go/appkit`. `appkit.Content(host, view)` takes the address of an `NSView`, so it works with any binding of Objective-C for Go, and with cgo, which compiles Objective-C itself. In a file of the application:

```go
/*
#cgo CFLAGS: -x objective-c
#cgo LDFLAGS: -framework AppKit
#import <AppKit/AppKit.h>

static void *new_calendar(void)
{
    NSDatePicker *calendar = [[NSDatePicker alloc] init];
    calendar.datePickerStyle = NSDatePickerStyleClockAndCalendar;
    calendar.datePickerElements = NSDatePickerElementFlagYearMonthDay;
    return calendar;
}

static void release_view(void *view)
{
    [(NSView *)view release];
}
*/
import "C"

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/appkit"
)

// Calendar shows a view that Objective-C has made.
func Calendar(ui nativane.UI) nativane.NativeHost {
	calendar := C.new_calendar()
	// Once the host has it, that is the only owner.
	defer C.release_view(calendar)
	return appkit.Content(ui.NativeHost().AccessibleLabel("Calendar"), calendar)
}
```

Any `NSView` that is in no other view will do. Its natural size is what AppKit knows of it, and otherwise the size that it has when it comes, so a view that only draws is made with a frame, or the node gets a width and a height.

## In an application that you have

A program with windows and a loop of its own takes one page or panel from Nativane: `Start` in place of `Run` builds the interface and returns, and the `Widget` function of the platform's package gives what shows a Window, to put where any widget of the platform goes. With GTK4 it is the address of a `GtkWidget`, here with cgo:

```go
// addAppearance adds the page that Nativane shows.
func addAppearance(pages *C.GtkStack) (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		name, title := C.CString("appearance"), C.CString("Appearance")
		defer C.free(unsafe.Pointer(name))
		defer C.free(unsafe.Pointer(title))
		widget := (*C.GtkWidget)(gtk.Widget(appearance(ui)))
		C.gtk_stack_add_titled(pages, widget, name, title)
		return nil
	})
}
```

`Start` returns a `*Running`, with `Quit`, which ends the page; `defer` it where the program ends its loop itself. Nothing ends the page when the `Running` is forgotten: it also ends with the window around it, and `OnClosed` runs in both cases. Errors of the interface are returned by `Start`, as by `Run`.

Call `Start` on the thread of the program's loop, usually the main goroutine after `runtime.LockOSThread` in an `init`. Another goroutine is refused before anything is touched: `Widget` gives nil there, and `Quit` asks the loop to end the page. `Widget` is nil, or 0 on Windows, whenever there is no widget, and `OnError` says why. You get no reference of your own: Nativane keeps the widget until it is put into a container, and then that does. The widget asks for the size of its content, and has the background and the fonts of its place; Tab goes in and out. Dialogs open over the window around it. Menus of the Window are not shown, but context menus are.

On Windows it is an `HWND`, from the package `win32`, here with `syscall`. The program gives it its place, and asks `win32.SizesOf` what the content needs, as Windows asks no window for its size:

```go
// addAppearance adds the page that Nativane shows.
func (p *preferences) addAppearance() (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		p.page = win32.Widget(appearance(ui))
		setParent.Call(p.page, p.window)
		return nil
	})
}

// arrange gives the list its place, and the pages theirs: in WM_SIZE, and in a WM_NOTIFY
// with win32.SizeChanged, when the page needs another size than before.
func (p *preferences) arrange() {
	var area struct{ left, top, right, bottom int32 }
	getClientRect.Call(p.window, uintptr(unsafe.Pointer(&area)))
	dpi, _, _ := getDpiForWindow.Call(p.window)
	side := 160 * int32(dpi) / 96
	moveWindow.Call(p.list, 0, 0, uintptr(side), uintptr(area.bottom), 1)
	// What does not fit is cut off, so the page is never lower than it has to be.
	width := area.right - side
	height := max(area.bottom, int32(win32.SizesOf(p.page, int(width)).LeastHeight))
	for _, one := range []uintptr{p.general, p.page} {
		moveWindow.Call(one, uintptr(side), 0, uintptr(width), uintptr(height), 1)
	}
}
```

The page closes with the window around it, or with `DestroyWindow`. Tab goes in and out if the loop calls `IsDialogMessage` for the window around. Start the application with the awareness of the scale that the window around was made with, or `SetParent` fails.

On macOS it is the address of an `NSView`, from the package `appkit`, for constraints or a frame:

```go
// addAppearance adds the page that Nativane shows, to the right of the list.
func addAppearance() (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		C.add_page(appkit.Widget(appearance(ui)))
		return nil
	})
}
```

`add_page` is a function in Objective-C, in the preamble of cgo (`#cgo CFLAGS: -x objective-c -fobjc-arc`). `arrange` constrains the page to the four edges of its place:

```go
// Puts the page to the right of the list, with the other pages.
static void add_page(void *page)
{
    @autoreleasepool {
        NSView *const view = (__bridge NSView *)page;
        NSView *const content = preferences.window.contentView;
        [content addSubview:view];
        arrange(content, content.subviews[0], view);
        [preferences.pages addObject:view];
    }
}
```

With constraints the page is as high as its width needs, and the window gets no smaller than the page needs. A view in a tab of an `NSTabView` that was never selected has no superview yet, so the page does not end with the window around it. The page also closes when `NSApplication` terminates; a program that ends its loop with `stop` calls `Quit` before.

## Node kinds

The kinds are `Window`, `Dialog`, `Message`, `OpenDialog`, `SaveDialog`, `Column`, `Row`, `Grid`, `ScrollView`, `Tabs`, `Tab`, `Label`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Image`, `Select`, `RadioGroup`, `Table`, `TableColumn`, `Separator`, `Menu`, `MenuItem`, `List`, `NativeHost`. Each method returns the handle.

### Window

A top-level window of the application.

`Width` and `Height` are the first size of its content, not a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. It takes one child, usually a Column, and any number of Menus besides. Without a handler for `OnCloseRequested` it closes when the user asks; with one it stays open until the handler calls `Close`. The application ends when its last window closes.

`ui.Window()` makes one, a `nativane.Window`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Title(value string)`<br>`BindTitle(value Signal[string])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Width(value Length)`<br>`BindWidth(value Signal[Length])` | `Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Height(value Length)`<br>`BindHeight(value Signal[Length])` | `Auto` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnCloseRequested(handler)` | `func()` | The user asked to close the window; with a handler the window stays open. |
| `OnClosed(handler)` | `func()` | The window was closed. |

[Other methods](#other-methods): `Child(node)`, `Close()`.

```go
window := ui.Window().ID("settings").Title("Settings").Width(320)
isAsked := nativane.NewState(ui, false)
window.Child(ui.Column().Padding(16).Children(
	ui.Label().Text("Close the window again to leave.").BindVisible(isAsked),
))
// With this handler the window stays open until Close is called.
window.OnCloseRequested(func() {
	if isAsked.Get() {
		window.Close()
	}
	isAsked.Set(true)
})
// Runs when the window is closed. The application ends with its last one.
window.OnClosed(func() { fmt.Println("closed") })
```

### Dialog

A small window over another one, which the user cannot operate meanwhile.

Ask for anything with a Dialog: give it one child and `Open` it over the window, its owner, which the user cannot operate meanwhile. What follows belongs into the handlers of its buttons, which call `Close`. A Button with `primary` is the one that Enter presses. It closes on request as a Window does, so `OnCloseRequested` decides if it has a handler.

On macOS it has no title bar: its title is a line above its child.

`ui.Dialog()` makes one, a `nativane.Dialog`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Title(value string)`<br>`BindTitle(value Signal[string])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Width(value Length)`<br>`BindWidth(value Signal[Length])` | `Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Height(value Length)`<br>`BindHeight(value Signal[Length])` | `Auto` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnCloseRequested(handler)` | `func()` | The user asked to close the window; with a handler the window stays open. |
| `OnClosed(handler)` | `func()` | The window was closed. |

[Other methods](#other-methods): `Child(node)`, `Open(window)`, `Close()`.

```go
name := nativane.NewState(ui, "notes.txt")
rename := func() {
	text := nativane.NewState(ui, name.Get())
	dialog := ui.Dialog().Title("Rename")
	cancel := ui.Button().Text("Cancel").OnClick(dialog.Close)
	// Enter presses it, also in the text input.
	confirm := ui.Button().Text("Rename").Primary(true).OnClick(func() {
		name.Set(text.Get())
		dialog.Close()
	})
	dialog.Child(ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
		ui.TextInput().AccessibleLabel("Name").BindValue(text).OnChange(text.Set),
		ui.Row().Gap(8).Justify(nativane.JustifyEnd).Children(cancel, confirm),
	))
	// Returns at once. Until the dialog is closed, the user cannot operate window.
	dialog.Open(window)
}
button := ui.Button().ID("rename").Text("Rename").OnClick(rename)
```

### Message

A question to the user, or something to tell, in the platform's own form, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

Ask a question with up to three answers, or tell something, with a Message, which `Open` shows over a window. The button that confirms is always there, and an empty text for it is "OK"; `reject` and `cancel` are there if they have a text. It is answered once: the handler of the first answer runs, and then the Message is destroyed. Enter confirms, and Escape cancels if there is `cancel`. There is no call that waits for the answer: it would stop the interface.

`ui.Message()` makes one, a `nativane.Message`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Title(value string)`<br>`BindTitle(value Signal[string])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Confirm(value string)`<br>`BindConfirm(value Signal[string])` | `"OK"` | Text of the button that confirms, which is always there: an empty text is "OK". |
| `Reject(value string)`<br>`BindReject(value Signal[string])` | `""` | Text of the button that says no, such as "Don't save"; empty means that there is none. |
| `Cancel(value string)`<br>`BindCancel(value Signal[string])` | `""` | Text of the button that leaves everything as it is; empty means that there is none. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnConfirm(handler)` | `func()` | The user confirmed, with the button or with Enter, or chose files or a place for one. |
| `OnReject(handler)` | `func()` | The user chose the button that says no. |
| `OnCancel(handler)` | `func()` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `Open(window)`, `Destroy()`.

```go
window.OnCloseRequested(func() {
	ui.Message().
		Title("Save the changes?").
		Text("They are lost otherwise.").
		Confirm("Save").
		OnConfirm(func() {
			save()
			window.Close()
		}).
		Reject("Don't save").
		OnReject(window.Close).
		// Without a handler, all stays as it is.
		Cancel("Cancel").
		// Returns at once: what follows the answer is in the handlers.
		Open(window)
})
```

### OpenDialog

The platform's dialog in which the user chooses files or folders that there are, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

`Open` shows it over a window. The handler of `OnConfirm` gets full paths; reading and writing is up to the application. `OnCancel` runs for everything else that ends the dialog on the user's side. It is answered once, and the node is destroyed after the handler. With `extensions` only files that end in one of them are offered, and without any, all are.

`ui.OpenDialog()` makes one, a `nativane.OpenDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Title(value string)`<br>`BindTitle(value Signal[string])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Extensions(texts ...string)`<br>`BindExtensions(value Signal[[]string])` | `none` | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `Multiple(value bool)`<br>`BindMultiple(value Signal[bool])` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |
| `Folder(value bool)`<br>`BindFolder(value Signal[bool])` | `false` | Whether the user chooses folders instead of files; `extensions` has no meaning then. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnConfirm(handler)` | `func(paths []string)` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `paths`: The full path of each file or folder that was chosen, at least one. |
| `OnCancel(handler)` | `func()` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `Open(window)`, `Destroy()`.

```go
open := func() {
	ui.OpenDialog().
		Extensions("txt", "md").
		Multiple(true).
		// Runs only if the user has chosen something, so paths has at least one.
		OnConfirm(func(paths []string) {
			for _, path := range paths {
				load(path)
			}
		}).
		// Returns at once: the platform shows its dialog after this turn.
		Open(window)
}
button := ui.Button().ID("open").Text("Open…").OnClick(open)
```

### SaveDialog

The platform's dialog in which the user says where a file goes and what it is called, over a window that cannot be operated meanwhile. It writes nothing. The first answer destroys it, after its handler.

`Open` shows it over a window. The handler of `OnConfirm` gets the full path; writing is up to the application. It asks before it replaces a file, so the application does not ask again. `file_name` is a name alone, without a folder. It is answered once, and the node is destroyed after the handler.

`ui.SaveDialog()` makes one, a `nativane.SaveDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Title(value string)`<br>`BindTitle(value Signal[string])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `Extensions(texts ...string)`<br>`BindExtensions(value Signal[[]string])` | `none` | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `FileName(value string)`<br>`BindFileName(value Signal[string])` | `""` | The name that the file has if the user gives no other: a name alone, without a folder. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnConfirm(handler)` | `func(path string)` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `path`: The full path of the file, which need not exist. The user has agreed to replace it if it does. |
| `OnCancel(handler)` | `func()` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `Open(window)`, `Destroy()`.

```go
saveAs := func() {
	ui.SaveDialog().
		FileName("notes.txt").
		Extensions("txt").
		OnConfirm(func(path string) {
			// The platform has asked already whether to replace a file.
			save(path)
			window.Close()
		}).
		// Without a handler for the event cancel, all stays as it is.
		Open(window)
}
window.OnCloseRequested(func() {
	ui.Message().
		Title("Save the changes?").
		Text("They are lost otherwise.").
		Confirm("Save…").
		OnConfirm(saveAs).
		Reject("Don't save").
		OnReject(window.Close).
		Cancel("Cancel").
		Open(window)
})
```

### Column

Lays out its children from top to bottom.

`gap` is the space between its children and `padding` that around them, in logical pixels. `align` is `start` by default, so children keep their natural size: set it to `stretch` where fields, rows and buttons should fill the width. Give `grow` 1 to the child that takes the rest of the height. A child that is hidden with `visible` false takes no space and no gap.

`ui.Column()` makes one, a `nativane.Column`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Gap(value float64)`<br>`BindGap(value Signal[float64])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `Padding(all float64)`<br>`PaddingInsets(value Insets)`<br>`BindPadding(value Signal[Insets])` | `0 on all sides` | Space between the container's edges and its children. Smallest: `0`. |
| `Align(value Align)`<br>`BindAlign(value Signal[Align])` | `AlignStart` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `Justify(value Justify)`<br>`BindJustify(value Signal[Justify])` | `JustifyStart` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
name := ui.TextInput()
column := ui.Column().
	Padding(16).
	Gap(8).
	Align(nativane.AlignStretch).
	Justify(nativane.JustifyCenter).
	Children(
		// The text of the Label is the name of the field, also for screen readers.
		ui.Label().Text("Name").Names(name),
		name,
		// One node can leave the Align of its container.
		ui.Button().Text("Save").AlignSelf(nativane.AlignSelfEnd),
	)
```

### Row

Lays out its children from left to right.

`gap` is the space between its children and `padding` that around them, in logical pixels. Give `grow` 1 to the child that takes the rest, such as the TextInput next to a Button. `grow` and `justify` do nothing in a Row that is only as wide as its children, as it has no free space: stretch the Row. A child that is hidden with `visible` false takes no space and no gap.

`ui.Row()` makes one, a `nativane.Row`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Gap(value float64)`<br>`BindGap(value Signal[float64])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `Padding(all float64)`<br>`PaddingInsets(value Insets)`<br>`BindPadding(value Signal[Insets])` | `0 on all sides` | Space between the container's edges and its children. Smallest: `0`. |
| `Align(value Align)`<br>`BindAlign(value Signal[Align])` | `AlignStart` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `Justify(value Justify)`<br>`BindJustify(value Signal[Justify])` | `JustifyStart` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
row := ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
	ui.TextInput().AccessibleLabel("Search").Grow(1),
	ui.Button().Text("Find"),
)
```

### Grid

Lays out its children in rows and columns, which they fill row by row. A column that has a child with `grow` takes the rest of the width.

Its rows have `columns` cells each, and an invisible child takes none. A column is as wide as its widest child, unless one of them has `grow`: then it takes a share of the rest of the width. A form is a Grid of two columns, a Label and its field by turns, with `grow` 1 on the fields. `column_span` lets a child take several columns of its row, and has no effect outside a Grid. A ScrollView in a Grid needs a `height` or `max_height` to scroll.

`ui.Grid()` makes one, a `nativane.Grid`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Columns(value float64)`<br>`BindColumns(value Signal[float64])` | `1` | How many columns the Grid has. The whole part counts, and no more than 1,000. Smallest: `1`. |
| `Gap(value float64)`<br>`BindGap(value Signal[float64])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `Padding(all float64)`<br>`PaddingInsets(value Insets)`<br>`BindPadding(value Signal[Insets])` | `0 on all sides` | Space between the container's edges and its children. Smallest: `0`. |
| `Align(value Align)`<br>`BindAlign(value Signal[Align])` | `AlignStart` | Placement of the children on the cross axis; in a Grid, of each child in its row. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
news := nativane.NewState(ui, false)
// Cells are filled row by row. The column of the fields has Grow and takes
// the rest of the width, that of the labels is as wide as the widest.
name, city := ui.TextInput(), ui.TextInput()
form := ui.Grid().Columns(2).Gap(8).Padding(16).Align(nativane.AlignCenter).Children(
	ui.Label().Text("Name").Names(name),
	name.Grow(1),
	ui.Label().Text("City").Names(city),
	city.Grow(1),
	// Takes both columns of a row of its own, and makes neither wider.
	ui.Checkbox().Text("Send me news").BindChecked(news).OnChange(func(checked bool) {
		news.Set(checked)
	}).ColumnSpan(2),
)
```

### ScrollView

Shows one child, which may be larger than the view, and lets the user scroll it.

Put what may not fit into a ScrollView: it takes one child, usually a Column, and scrolls along its `axis`. Let it fill its container in the direction in which it scrolls, with `grow` 1 along that direction or `align` `stretch` across it, or give it a `height`; the containers around it fill theirs in the same way. Then it takes what the others leave, at least 100 pixels, and else it is as large as its content. `ScrollIntoView` shows a node.

`ui.ScrollView()` makes one, a `nativane.ScrollView`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Axis(value ScrollAxis)`<br>`BindAxis(value Signal[ScrollAxis])` | `ScrollAxisVertical` | Direction in which the content scrolls; in the other one it fills the view. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Child(node)`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
lines := ui.Column()
// Lower than its content, it scrolls. With Grow it takes the room there is.
scrolling := ui.ScrollView().ID("log").Height(200).Child(lines)
add := ui.Button().Text("Add a line").OnClick(func() {
	line := ui.Label().Text("One more")
	lines.Child(line)
	// Shows the new line, also if the user has scrolled up.
	line.ScrollIntoView()
})
column := ui.Column().Align(nativane.AlignStretch).Children(scrolling, add)
```

### Tabs

Shows one of several pages, and a row of tabs with which the user chooses another. Without a `value` that names one, it is the first.

`value` names the page that is shown, by its `key`, or by its text if it has none; an empty or unknown one shows the first visible page. `OnChange` comes when the user has chosen another page. All pages exist at once and keep their state, but what is on a page that is not shown counts as hidden. The Tabs are as large as the largest page, so put a long page into a ScrollView.

`ui.Tabs()` makes one, a `nativane.Tabs`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Value(value string)`<br>`BindValue(value Signal[string])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(value string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
server := ui.Column().Padding(16).Gap(8)
general := ui.Column().Padding(16).Child(ui.Checkbox().Text("Start at login"))
page := nativane.NewState(ui, "general")
// Which page is shown. Without a value it is the first, and the user
// chooses: an application needs this only to know or to change the page.
settings := ui.Tabs().ID("settings").BindValue(page).OnChange(page.Set).Children(
	ui.Tab().Text("General").Key("general").Child(general),
	ui.Tab().Text("Server").Key("server").Child(server),
)
// Shows the other page. What is on the first one stays as it is.
page.Set("server")
```

### Tab

A page of Tabs, with the text of its tab.

It takes one child. Give it a `key` where its text changes, as in "Inbox (3)": without one, the page that is shown has another name then. Its child fills it like the child of a Window, and what sticks out is cut off. Where it needs more, put a Column into it.

`ui.Tab()` makes one, a `nativane.Tab`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Key(value string)`<br>`BindKey(value Signal[string])` | `""` | What the `value` of the Tabs calls this page; empty means its `text`. It is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `Child(node)`, `Detach()`, `Destroy()`.

```go
unread := nativane.NewState(ui, 3)
text := nativane.Map(unread, func(count int) string { return fmt.Sprintf("Inbox (%d)", count) })
// The key stays the same while the text changes. Without one, the text is the key.
inbox := ui.Tab().Key("inbox").BindText(text).Child(ui.ScrollView().Child(ui.Column()))
sent := ui.Tab().Text("Sent").Child(ui.Column())
mail := ui.Tabs().Value("Sent").Children(inbox, sent)
```

### Label

A piece of read-only text.

Leave its height to the layout: what does not fit is cut off, and the inspection reports `text_clipped`. An empty Label is one line high and has no width. `wrap` is true by default.

`style` makes it a heading, which screen readers find as one: `title` for that of a page, `heading` for that of a section. `names` takes the control beside it, or a container, whose name for screen readers is then the text of the Label, unless it has an `accessible_label`. A second Label for the same control is an error.

`ui.Label()` makes one, a `nativane.Label`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Wrap(value bool)`<br>`BindWrap(value Signal[bool])` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |
| `Style(value TextStyle)`<br>`BindStyle(value Signal[TextStyle])` | `TextStyleBody` | Whether the text is a heading, for the eyes and for screen readers. |
| `Names(other Child)` | none | The node that the text of the Label names for assistive technology, as if it were its `accessible_label`, which wins if there is one. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
// The heading of a page, for the eyes and for screen readers.
title := ui.Label().Text("Downloads").Style(nativane.TextStyleTitle)
files := nativane.NewState(ui, 3)
text := nativane.Map(files, func(count int) string { return fmt.Sprint(count, " files") })
status := ui.Label().ID("status").BindText(text)
```

### Button

A push button.

Its `OnClick` runs when the user presses it. `primary` marks the one that Enter presses in its Window or Dialog, and gives it the colour that the platform has for such a button. The control with the focus comes first, so a Button with the focus presses itself. A key that is held down counts once.

`ui.Button()` makes one, a `nativane.Button`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Primary(value bool)`<br>`BindPrimary(value Signal[bool])` | `false` | Whether Enter presses this button in its window, unless the control with the focus takes the key. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnClick(handler)` | `func()` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
saved := nativane.NewState(ui, 0)
isAllowed := nativane.Map(saved, func(count int) bool { return count < 3 })
save := ui.Button().
	ID("save").
	Text("Save").
	BindEnabled(isAllowed).
	OnClick(func() { saved.Update(func(count int) int { return count + 1 }) })
```

### TextInput

A single-line text field.

`OnChange` gets the text that the user has made, and `OnSubmit` runs for Enter. A TextInput without a handler for `OnSubmit` leaves Enter to the primary button. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`: a `placeholder` is not a name.

`ui.TextInput()` makes one, a `nativane.TextInput`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(value string)`<br>`BindValue(value Signal[string])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `Placeholder(value string)`<br>`BindPlaceholder(value Signal[string])` | `""` | Hint shown while the text input is empty. The core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(value string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `OnSubmit(handler)` | `func()` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
name := nativane.NewState(ui, "")
entered := nativane.NewState(ui, "")
input := ui.TextInput().
	ID("name").
	AccessibleLabel("Name").
	Placeholder("Your name").
	BindValue(name).
	// The state takes over what the user types. Without this, no edit stays.
	OnChange(name.Set).
	// Enter.
	OnSubmit(func() { entered.Set(name.Get()) })
```

### TextArea

A text field with several lines, which scrolls by itself.

`value` has `\n` alone between its lines, and each `OnChange` carries the whole text. By nature it is as wide as a TextInput and four lines high and does not grow with its content, so give it `grow` or a `height`. Enter starts a new line, and Tab leaves it. It has no `placeholder`, so give it an `accessible_label`.

`ui.TextArea()` makes one, a `nativane.TextArea`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(value string)`<br>`BindValue(value Signal[string])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `Wrap(value bool)`<br>`BindWrap(value Signal[bool])` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(value string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
notes := nativane.NewState(ui, "Milk\nBread")
area := ui.TextArea().
	ID("notes").
	AccessibleLabel("Notes").
	// Four lines high without this.
	Grow(1).
	BindValue(notes).
	OnChange(notes.Set)
```

### Checkbox

A box the user can check, with a label.

Take it for something that is on or off. `OnChange` gets the new state when the user changes it. A `checked` that follows a state needs that handler to set it, or what the user has done is undone. For a setting that takes effect at once, take a Toggle.

`ui.Checkbox()` makes one, a `nativane.Checkbox`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Checked(value bool)`<br>`BindChecked(value Signal[bool])` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(checked bool)` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
isAccepted := nativane.NewState(ui, false)
terms := ui.Checkbox().
	ID("terms").
	Text("I accept the terms").
	BindChecked(isAccepted).
	OnChange(isAccepted.Set)
```

### Toggle

A switch that is on or off, with a label.

Take it for a setting that takes effect at once. Its text is at the left and the switch at the right end of its frame, and a click on the text switches too. `OnChange` gets the new state. In a frame that is too narrow for both, the switch keeps its place and the text is cut off before it.

`ui.Toggle()` makes one, a `nativane.Toggle`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Checked(value bool)`<br>`BindChecked(value Signal[bool])` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(checked bool)` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
isDark := nativane.NewState(ui, false)
dark := ui.Toggle().
	ID("dark").
	Text("Dark mode").
	BindChecked(isDark).
	OnChange(isDark.Set)
```

### Slider

A handle on a line that the user moves to choose a number.

For a number where about is enough; where it must be exact, take a TextInput. It allows `minimum` plus whole steps up to `maximum`, and `maximum` itself; with `step` 0 every number between the limits. `OnChange` comes for each move while the user drags. It is 160 pixels wide where nothing else says so, and the wheel never changes its value.

`ui.Slider()` makes one, a `nativane.Slider`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(value float64)`<br>`BindValue(value Signal[float64])` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `Minimum(value float64)`<br>`BindMinimum(value Signal[float64])` | `0` | The smallest number the user can choose. |
| `Maximum(value float64)`<br>`BindMaximum(value Signal[float64])` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `Step(value float64)`<br>`BindStep(value Signal[float64])` | `1` | How far apart the numbers are that the user can choose, counted from `minimum`; 0 for no steps. Smallest: `0`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(value float64)` | The user changed the node's value. The handler gets `value`: The number the control shows: where a Slider stands, or how far a ProgressBar is. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
volume := nativane.NewState(ui, 30.0)
slider := ui.Slider().
	ID("volume").
	AccessibleLabel("Volume").
	Step(5).
	BindValue(volume).
	OnChange(volume.Set)
```

### ProgressBar

A bar that shows how far some work is.

The part `value` / `maximum` of its bar is filled. With `indeterminate` it shows that something goes on, in the way of the platform, and ignores `value`. It takes no focus. It is 160 pixels wide where nothing else says so, and needs a name: from a Label that `names` it, or its `accessible_label`.

`ui.ProgressBar()` makes one, a `nativane.ProgressBar`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(value float64)`<br>`BindValue(value Signal[float64])` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `Maximum(value float64)`<br>`BindMaximum(value Signal[float64])` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `Indeterminate(value bool)`<br>`BindIndeterminate(value Signal[bool])` | `false` | Whether the progress is unknown: the bar then moves by itself and shows no `value`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
done := nativane.NewState(ui, 3.0)
progress := ui.ProgressBar().
	ID("upload").
	AccessibleLabel("Upload").
	Maximum(8).
	BindValue(done)
```

### Image

A picture. Without an `accessible_label` it is decoration, which screen readers pass over.

The application gives the bytes of a PNG or JPEG file as `data`. By nature it has the size of the picture, one pixel of the file for one logical pixel, and `fit` says how it lies in a frame of other proportions. Without an `accessible_label` it is decoration. What is no picture shows nothing, and the inspection reports `broken_image`; the call cannot fail.

`ui.Image()` makes one, a `nativane.Image`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Data(value []byte)`<br>`BindData(value Signal[[]byte])` | `none` | The file of the picture, PNG or JPEG. One pixel of it is one logical pixel, unless the Image has a `width`: then the height follows. By itself it gets no narrower than the picture: a large one that is to follow its window has a `width` of 0 and `grow` in a Row. |
| `Fit(value ImageFit)`<br>`BindFit(value Signal[ImageFit])` | `ImageFitContain` | How the picture lies in a frame of other proportions. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
logo := ui.Image().
	ID("logo").
	AccessibleLabel("Logo of Example").
	Data(logoFile).
	Width(120)
```

### Select

Shows one of several options and lets the user choose another from a list.

Take it for more than about five options. `value` is the text of the chosen option, and empty means that none is. Two equal options, or an empty one, are an error. A `value` that is none of the options shows nothing and stays, so `options` and `value` may change in either order. `OnChange` comes once, when the user has chosen.

`ui.Select()` makes one, a `nativane.Select`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Options(texts ...string)`<br>`BindOptions(value Signal[[]string])` | `none` | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `Value(value string)`<br>`BindValue(value Signal[string])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(value string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
paper := nativane.NewState(ui, "A4")
format := ui.Select().
	ID("format").
	AccessibleLabel("Paper").
	Options("A4", "Letter", "Legal").
	BindValue(paper).
	OnChange(paper.Set)
```

### RadioGroup

Shows several options one below the other, each with a radio button, of which the user chooses one.

Take it for one of a few options, all in sight. What a Select says of `value`, of the options and of what the application sets holds for it too. `OnChange` comes once for each choice of the user. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`.

`ui.RadioGroup()` makes one, a `nativane.RadioGroup`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Options(texts ...string)`<br>`BindOptions(value Signal[[]string])` | `none` | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `Value(value string)`<br>`BindValue(value Signal[string])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(value string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
sides := nativane.NewState(ui, "One")
printed := ui.RadioGroup().
	ID("sides").
	AccessibleLabel("Sides").
	Options("One", "Both").
	BindValue(sides).
	OnChange(sides.Set)
```

### Table

Shows the texts of many records as rows, which can be selected, below the headers of its columns.

It scrolls by itself: give it `grow` or a `height`. The selection is a list of keys, also without `multiple`, so it survives sorting; `OnChange` gets all that are selected, and `OnSubmit` runs for Enter and a double click. A `Selection` that follows a state needs `OnChange` to set it, and the key of a removed record stays in the selection until the user selects again: reading the record by its key tells whether it is still there. `ScrollTo` brings the row of a key into view.

`ui.Table()` makes one, a `nativane.Table`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Selection(texts ...string)`<br>`BindSelection(value Signal[[]string])` | `none` | Keys of the selected records. A key that no record has is kept and shows nothing. |
| `Multiple(value bool)`<br>`BindMultiple(value Signal[bool])` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnChange(handler)` | `func(selection []string)` | The user changed the node's value. The handler gets `selection`: Keys of the selected records. A key that no record has is kept and shows nothing. |
| `OnSubmit(handler)` | `func()` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `nativane.TableRecords(table, records, function)`, `ScrollTo(key)`, `Detach()`, `Destroy()`.

```go
// Each has a key, a text that no other one has.
files := nativane.NewRecords(ui, readFolder(), func(f File) string { return f.Path })
// The keys of the selected records.
chosen := nativane.NewState(ui, []string{})
table := ui.Table().
	ID("files").
	AccessibleLabel("Files").
	Multiple(true).
	Children(
		ui.TableColumn().Text("Name").Grow(1),
		ui.TableColumn().Text("Size").Width(90),
	).
	OnChange(chosen.Set).
	// Enter, or a double click.
	OnSubmit(func() { open(chosen.Get()) })
nativane.TableRecords(table, files, func(f File) []string {
	return []string{f.Name, fmt.Sprint(f.Size, " kB")}
})
count := nativane.MapRecords(files, func(files []File) string {
	return fmt.Sprint(len(files), " files")
})
// Changes one row, and copies nothing else.
files.Update("src/main.rs", func(f *File) { f.Size = 13 })
// A right click selects the row first, so it is among the chosen ones.
remove := ui.MenuItem().Text("Delete").OnClick(func() {
	for _, key := range chosen.Get() {
		files.Remove(key)
	}
})
table.ContextMenu(ui.Menu().Child(remove))
```

### TableColumn

A column of a Table, with its header.

`text` is its header. The Table does not sort: name the column to the records with `keep_sorted`, and a click on it sorts them and keeps them so. Else the application sorts, in `OnClick` of the TableColumn, and `sort` shows the arrow. A column is 120 pixels wide where `width` says nothing else, and what is left of the width of the Table is shared by `grow`. The user may drag its width, and the application does not learn of that.

`ui.TableColumn()` makes one, a `nativane.TableColumn`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Width(value Length)`<br>`BindWidth(value Signal[Length])` | `Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Grow(value float64)`<br>`BindGrow(value Signal[float64])` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `TextAlign(value TextAlign)`<br>`BindTextAlign(value Signal[TextAlign])` | `TextAlignStart` | Where the texts of the column and its header are. |
| `Sort(value SortOrder)`<br>`BindSort(value Signal[SortOrder])` | `SortOrderNone` | The arrow in the header. The rows are as the records are, which the application sorts, unless the records are kept sorted: then they set this. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `OnClick(handler)` | `func()` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `Detach()`, `Destroy()`.

```go
files := nativane.NewRecords(ui, readFolder(), func(f File) string { return f.Path })
name := ui.TableColumn().ID("name").Text("Name").Grow(1)
size := ui.TableColumn().ID("size").Text("Size").Width(90)
size.TextAlign(nativane.TextAlignEnd)
// The application sorts, and says where the arrow is.
name.OnClick(func() {
	files.SortFunc(func(a, b File) int { return cmp.Compare(a.Name, b.Name) })
	name.Sort(nativane.SortOrderAscending)
	size.Sort(nativane.SortOrderNone)
})
size.OnClick(func() {
	files.SortFunc(func(a, b File) int { return cmp.Compare(b.Size, a.Size) })
	size.Sort(nativane.SortOrderDescending)
	name.Sort(nativane.SortOrderNone)
})
```

### Separator

A line across its container, between what comes before and after it.

It is upright in a Row and lies elsewhere. It has no property for its direction and takes no focus. Its thickness is that of the platform. In a Menu it divides the items.

`ui.Separator()` makes one, a `nativane.Separator`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`.

```go
line := ui.Separator().ID("line")
```

### Menu

A list of commands that opens: in the menu bar of a Window, or beside an item of another Menu. A Separator divides its items.

The Menus of a Window are its menu bar, and a Window takes any number of them besides its one child. A Menu in a Menu opens beside its entry. A Menu has no frame and takes no part in the layout. `ContextMenu` gives a node in a container a Menu of its own.

On macOS the Menus are in the bar of the screen while the window is in front.

The guidelines of GNOME want no menu bar but a button in the title bar; Nativane shows a bar there too for now.

`ui.Menu()` makes one, a `nativane.Menu`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `Child(node)`, `Children(first, second)`, `Insert(index, node)`, `Clear()`, `Detach()`, `Destroy()`.

```go
window.Child(ui.Menu().Text("File").Children(
	ui.MenuItem().Text("Save").Shortcut("Ctrl+S").BindEnabled(isChanged).OnClick(save),
	ui.Separator(),
	// Asks each window to close, as its button does.
	ui.MenuItem().Role(nativane.MenuRoleQuit),
))
window.Child(ui.Menu().Text("Edit").Children(
	ui.MenuItem().Role(nativane.MenuRoleUndo),
	ui.MenuItem().Role(nativane.MenuRoleRedo),
	ui.Separator(),
	ui.MenuItem().Role(nativane.MenuRoleCut),
	ui.MenuItem().Role(nativane.MenuRoleCopy),
	ui.MenuItem().Role(nativane.MenuRolePaste),
))
```

### MenuItem

A command in a Menu.

Its `OnClick` runs when the user chooses it. A MenuItem with a `role` such as "quit" or "copy" has the text and the shortcut of the platform, and does its work without a handler; only the roles "about" and "settings" need one. `checked` shows a mark that only the application sets. A shortcut belongs to the item in the menu bar; in a context menu it is only shown.

`ui.MenuItem()` makes one, a `nativane.MenuItem`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Text(value string)`<br>`BindText(value Signal[string])` | `""` | Text the node shows. |
| `Checked(value bool)`<br>`BindChecked(value Signal[bool])` | `false` | Whether the box, the switch or the item of a menu is checked. |
| `Shortcut(value string)`<br>`BindShortcut(value Signal[string])` | `""` | Keys that choose the item while its menu is closed, such as "Ctrl+S": Ctrl, Alt, Shift, then a letter, a digit, F1 to F12 or a named key such as Delete, Up or Plus. Ctrl is Command on macOS. Empty means none. |
| `Role(value MenuRole)`<br>`BindRole(value Signal[MenuRole])` | `MenuRoleNone` | What the item is for, if every platform has such an item. It then has the text and the shortcut of the platform where the application sets none. |

Shared properties: [common](#shared-common), [control](#shared-control).

| Event | The handler | When |
|---|---|---|
| `OnClick(handler)` | `func()` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `Detach()`, `Destroy()`.

```go
wraps := nativane.NewState(ui, true)
item := ui.MenuItem().
	Text("Wrap lines").
	BindChecked(wraps).
	// BindChecked shows a mark and nothing else: the handler changes it.
	OnClick(func() { wraps.Set(!wraps.Get()) })
```

### List

Shows many records as rows of nodes, which a function of the application builds: only those in view and some around them. All rows are equally high.

Nothing in it can be selected; a row has buttons instead. The function of `nativane.ListRecords` builds the row of one record and returns its node, which may have others in it; it gets a signal of the record, which changes with it. It runs once each time a row is built, for those in view and some around them, and again for one that comes back after scrolling. It changes nothing: making a state and changing records are errors there. What it makes, such as handlers and signals with all that they capture, goes with the row. If it fails, the row stays empty and the error goes where those of handlers go.

The signal of the record is a `nativane.Signal[T]`.

`ui.List()` makes one, a `nativane.List`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `RowHeight(value Length)`<br>`BindRowHeight(value Signal[Length])` | `Auto` | Height of each row in logical pixels; `auto` is that of the first row that the List makes, at the width that it has then, and stays so. A row that needs more is cut off, and its own size has no effect. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `nativane.ListRecords(list, records, function)`, `ScrollTo(key)`, `Detach()`, `Destroy()`.

```go
tasks := nativane.NewRecords(ui, readTasks(), func(t Task) string { return t.Key })

list := ui.List().Grow(1)
nativane.ListRecords(list, tasks, func(task nativane.Signal[Task]) nativane.Child {
	return ui.Checkbox().
		BindText(nativane.Map(task, func(t Task) string { return t.Title })).
		BindChecked(nativane.Map(task, func(t Task) bool { return t.IsDone })).
		OnChange(func(isDone bool) {
			tasks.Update(task.Get().Key, func(t *Task) { t.IsDone = isDone })
		})
})
```

### NativeHost

Hosts one platform widget supplied by the application.

What no kind of node offers, such as a drawing, a video or a browser view, is a widget of the platform in a NativeHost. It is a leaf in the layout. Give it `grow`, or a `width` and a `height`, where the widget has no size of its own. The widget gets the wheel first. An agent sees only its type and frame, unless `kind_name`, `value` and `parts` tell more. It sets a value and clicks on a part only through `OnSetValue` and `OnClickPart`, which do what the user does there.

`ui.NativeHost()` makes one, a `nativane.NativeHost`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `Value(value string)`<br>`BindValue(value Signal[string])` | `""` | What the widget shows, as a text for an agent, such as "3" for a rating. The user does not see it. |
| `KindName(value string)`<br>`BindKindName(value Signal[string])` | `""` | What kind of control the widget is, for an agent, such as "Rating". Shown in place of NativeHost. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `OnSetValue(handler)` | `func(value string)` | An agent asks for a value: do what the user does to choose it. Never sent for what the user does. The handler gets `value`: The value that the widget is to have. |
| `OnClickPart(handler)` | `func(part string)` | An agent clicks on one of the `parts`: do what a click of the user there does. Never sent for one of the user. The handler gets `part`: The name of the part. |

[Other methods](#other-methods): `Focus()`, `ScrollIntoView()`, `ContextMenu(menu)`, `RemoveContextMenu()`, `Detach()`, `Destroy()`, `gtk.Content(host, widget)`, `gtk.RemoveContent(host)`, `nativane.Follow(host, signal, function)`, `Parts(function)`.

```go
// showWidget puts a widget of GTK into the interface, with the package
// bindings/go/gtk. The pointer is that of a GtkWidget, from any binding of GTK4
// or from cgo: what gotk4 returns from Native, for example.
// It follows a state: show gives it the value.
func showWidget(ui nativane.UI, widget unsafe.Pointer, level *nativane.State[float64],
	show func(level float64),
) nativane.NativeHost {
	// A widget asks for little space, so say what it gets.
	host := ui.NativeHost().ID("chart").AccessibleLabel("Chart").Width(200).Height(100)
	return nativane.Follow(gtk.Content(host, widget), level, show)
}
```

## Shared properties

### Shared: common

Every kind has these.

| Property | Default | What it is |
|---|---|---|
| `ID(value string)`<br>`BindID(value Signal[string])` | `""` | Application-chosen name of the node for tests and agents; empty means none. |
| `Visible(value bool)`<br>`BindVisible(value Signal[bool])` | `true` | Whether the node is shown; an invisible node takes no space. |
| `AccessibleLabel(value string)`<br>`BindAccessibleLabel(value Signal[string])` | `""` | Name of the node for assistive technology. |
| `AccessibleDescription(value string)`<br>`BindAccessibleDescription(value Signal[string])` | `""` | Longer description of the node for assistive technology. |

### Shared: control

Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `TableColumn` has these.

| Property | Default | What it is |
|---|---|---|
| `Enabled(value bool)`<br>`BindEnabled(value Signal[bool])` | `true` | Whether the user can operate the node. |

### Shared: item

How a node takes part in its container's layout. Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `Tab` and `TableColumn` and `Menu` and `MenuItem` has these.

| Property | Default | What it is |
|---|---|---|
| `Width(value Length)`<br>`BindWidth(value Signal[Length])` | `Auto` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `Height(value Length)`<br>`BindHeight(value Signal[Length])` | `Auto` | Height in logical pixels; for a Window or Dialog, the initial content height. |
| `MinWidth(value Length)`<br>`BindMinWidth(value Signal[Length])` | `Auto` | Smallest width the layout may give the node. |
| `MinHeight(value Length)`<br>`BindMinHeight(value Signal[Length])` | `Auto` | Smallest height the layout may give the node. |
| `MaxWidth(value Length)`<br>`BindMaxWidth(value Signal[Length])` | `Auto` | Largest width the layout may give the node. |
| `MaxHeight(value Length)`<br>`BindMaxHeight(value Signal[Length])` | `Auto` | Largest height the layout may give the node. |
| `Grow(value float64)`<br>`BindGrow(value Signal[float64])` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `Shrink(value float64)`<br>`BindShrink(value Signal[float64])` | `1` | How readily the node gives up size when space is short. Smallest: `0`. |
| `AlignSelf(value AlignSelf)`<br>`BindAlignSelf(value Signal[AlignSelf])` | `AlignSelfAuto` | Placement on the cross axis, overriding the container's `align`. |
| `ColumnSpan(value float64)`<br>`BindColumnSpan(value Signal[float64])` | `1` | How many columns of a Grid the node takes. It counts only in a Grid. The whole part counts, and more than the Grid has counts as all of them. Smallest: `1`. |

## Other methods

| Method | Kinds | What it does |
|---|---|---|
| `Child(node)` | Window, Dialog, Column, Row, Grid, ScrollView, Tabs, Tab, Table, Menu | Adds a node after the other children. One that is a child already, here or elsewhere, is moved. A Window, a Dialog and a ScrollView take one only. |
| `Children(first, second)` | Column, Row, Grid, Tabs, Table, Menu | Adds several nodes, as `child` does. |
| `Insert(index, node)` | Column, Row, Grid, Tabs, Table, Menu | The same as `child`, but the node is at `index` afterwards, counted from 0. |
| `Clear()` | Column, Row, Grid, Tabs, Table, Menu | Destroys all children. |
| `Focus()` | Tabs, Button, TextInput, TextArea, Checkbox, Toggle, Slider, Select, RadioGroup, Table, List, NativeHost | Gives it the keyboard focus, when all changes made so far are shown. It may be called at any time, also in the handler that empties the input and before the window is shown; of several calls before the next picture, the last one counts. Without effect if it is not shown or not enabled by then. |
| `ScrollIntoView()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Scrolls every ScrollView that it is in, as far as needed to show it, when all changes made so far are shown. It may be called at any time, like `focus` and together with it: the focus is given first. In each ScrollView the last call before the next picture counts. |
| `ContextMenu(menu)` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Opens this Menu when the user asks for one here: with the right button, with Ctrl and a click on macOS, or with the key for it on Windows and Linux. Of several nodes at one place the innermost one with a menu counts. The Menu is no child, but goes with the node, and with another one in its place. A right click in a Table selects the row first, so the handler of an item finds it in the selection. |
| `RemoveContextMenu()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Destroys the Menu that `context_menu` has set. |
| `Open(window)` | Dialog, Message, OpenDialog, SaveDialog | Shows it over a Window or a Dialog, its owner, and returns at once. While it is shown, the user cannot operate the windows that it is in front of; handlers, posted work and other windows go on. It is open until it is closed or, for a Message, answered, and goes with its owner. Opening it again is an error: make a new one. |
| `nativane.TableRecords(table, records, function)` | Table | Shows these records, each as a row, in place of those that it has. The function returns the texts of one, in the order of the columns. It is called again when the record has changed. Selection and position stay. |
| `nativane.ListRecords(list, records, function)` | List | Shows these records, each as a row of nodes, in place of those that it has. The function builds the row of one from the signal of its record and returns its node. It runs for the rows in view and some around them, and what it makes goes with the row. |
| `ScrollTo(key)` | Table, List | Scrolls to the record with this key, as far as needed to show its row, when all changes made so far are shown. Without effect if there is no such record then. |
| `Close()` | Window, Dialog | Closes the window: runs the handler of `closed`, and then destroys it with all that is in it. The Dialogs over it are closed before it, and a Message over it goes without an answer. It does not ask `close_requested`. |
| `Detach()` | Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Takes it out of its parent. It keeps its state and can be a child again. |
| `Destroy()` | Message, OpenDialog, SaveDialog, Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Destroys it with all that is in it. Its handlers are dropped, and using it again is an error. |
| `gtk.Content(host, widget)` | NativeHost | Shows a widget of the platform in it, in place of the one it has. |
| `gtk.RemoveContent(host)` | NativeHost | Takes the widget out of it, so that it can be used elsewhere. |
| `nativane.Follow(host, signal, function)` | NativeHost | Has the widget in it follow a state or signal: the function gets the value and shows it in the widget. It runs once the interface is built, and again after each handler that has changed the signal, until the node is destroyed. It may do what a handler may. A second call adds a function. |
| `Parts(function)` | NativeHost | Has a function tell an agent the parts of the widget, such as the bars of a chart, each with a name, a text and a frame in the host. It is asked whenever an agent looks, reads states and sets none. |

## Enums

### Align

How a container places its children on the cross axis.

| Value | What it means |
|---|---|
| `nativane.AlignStart` | At the start of the cross axis. |
| `nativane.AlignCenter` | Centered on the cross axis. |
| `nativane.AlignEnd` | At the end of the cross axis. |
| `nativane.AlignStretch` | Stretched to fill the cross axis. |

### AlignSelf

How one node is placed on the cross axis of its container.

| Value | What it means |
|---|---|
| `nativane.AlignSelfAuto` | As the container's `align` says. |
| `nativane.AlignSelfStart` | At the start of the cross axis. |
| `nativane.AlignSelfCenter` | Centered on the cross axis. |
| `nativane.AlignSelfEnd` | At the end of the cross axis. |
| `nativane.AlignSelfStretch` | Stretched to fill the cross axis. |

### Justify

How a container distributes its children on the main axis.

| Value | What it means |
|---|---|
| `nativane.JustifyStart` | Packed at the start of the main axis. |
| `nativane.JustifyCenter` | Packed in the middle of the main axis. |
| `nativane.JustifyEnd` | Packed at the end of the main axis. |
| `nativane.JustifySpaceBetween` | The free space is spread evenly between the children. |

### ScrollAxis

The direction in which the content of a ScrollView scrolls.

| Value | What it means |
|---|---|
| `nativane.ScrollAxisVertical` | Up and down. |
| `nativane.ScrollAxisHorizontal` | To the left and to the right. |

### TextAlign

Where the texts of a TableColumn are.

| Value | What it means |
|---|---|
| `nativane.TextAlignStart` | At the left. |
| `nativane.TextAlignCenter` | In the middle. |
| `nativane.TextAlignEnd` | At the right, as numbers are. |

### SortOrder

What the arrow in the header of a TableColumn says about the order of the rows.

| Value | What it means |
|---|---|
| `nativane.SortOrderNone` | No arrow: the rows are not sorted by this column. |
| `nativane.SortOrderAscending` | The smallest first. |
| `nativane.SortOrderDescending` | The largest first. |

### MenuRole

What a MenuItem is for, if every platform has such an item.

| Value | What it means |
|---|---|
| `nativane.MenuRoleNone` | Something of the application. |
| `nativane.MenuRoleAbout` | Tells about the application, which shows that in its handler. |
| `nativane.MenuRoleSettings` | Opens the settings of the application, which does that in its handler. |
| `nativane.MenuRoleQuit` | Asks each Window to close. |
| `nativane.MenuRoleUndo` | Takes back the last edit in the control with the focus. |
| `nativane.MenuRoleRedo` | Repeats what was taken back. |
| `nativane.MenuRoleCut` | Moves what is selected to the clipboard. |
| `nativane.MenuRoleCopy` | Copies what is selected to the clipboard. |
| `nativane.MenuRolePaste` | Puts in what the clipboard has. |
| `nativane.MenuRoleSelectAll` | Selects all in the control with the focus. |

### ImageFit

How the picture of an Image lies in a frame of other proportions.

| Value | What it means |
|---|---|
| `nativane.ImageFitContain` | All of it, as large as fits, in the middle. |
| `nativane.ImageFitCover` | It fills the frame, and what sticks out of the middle is cut off. |
| `nativane.ImageFitFill` | Stretched to the frame, out of its proportions. |

### TextStyle

What the text of a Label is: how it looks, and what screen readers say of it.

| Value | What it means |
|---|---|
| `nativane.TextStyleBody` | A text like any other. |
| `nativane.TextStyleHeading` | The heading of a section, of level 2. |
| `nativane.TextStyleTitle` | The title of a page, a heading of level 1. |
