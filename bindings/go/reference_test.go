// The Go code of the skill for coding agents (skills/nativane): `cargo xtask
// gen` copies what stands between the markers into its reference. Here each
// part runs.

package nativane_test

import (
	"cmp"
	_ "embed"
	"errors"
	"fmt"
	"log"
	"strings"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/testsupport"
)

func settingsWindow(ui nativane.UI) nativane.Window {
	// snippet: Window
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
	// end: Window
	return window
}

func exampleColumn(ui nativane.UI) nativane.Child {
	// snippet: Column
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
	// end: Column
	return column
}

func exampleRow(ui nativane.UI) nativane.Child {
	// snippet: Row
	row := ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
		ui.TextInput().AccessibleLabel("Search").Grow(1),
		ui.Button().Text("Find"),
	)
	// end: Row
	return row
}

func exampleGrid(ui nativane.UI) nativane.Child {
	// snippet: Grid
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
	// end: Grid
	return form
}

func exampleScrollView(ui nativane.UI) nativane.Child {
	// snippet: ScrollView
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
	// end: ScrollView
	return column
}

func exampleTabs(ui nativane.UI) nativane.Child {
	// snippet: Tabs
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
	// end: Tabs
	return settings
}

func exampleTab(ui nativane.UI) nativane.Child {
	// snippet: Tab
	unread := nativane.NewState(ui, 3)
	text := nativane.Map(unread, func(count int) string { return fmt.Sprintf("Inbox (%d)", count) })
	// The key stays the same while the text changes. Without one, the text is the key.
	inbox := ui.Tab().Key("inbox").BindText(text).Child(ui.ScrollView().Child(ui.Column()))
	sent := ui.Tab().Text("Sent").Child(ui.Column())
	mail := ui.Tabs().Value("Sent").Children(inbox, sent)
	// end: Tab
	return mail
}

func exampleLabel(ui nativane.UI) nativane.Child {
	// snippet: Label
	// The heading of a page, for the eyes and for screen readers.
	title := ui.Label().Text("Downloads").Style(nativane.TextStyleTitle)
	files := nativane.NewState(ui, 3)
	text := nativane.Map(files, func(count int) string { return fmt.Sprint(count, " files") })
	status := ui.Label().ID("status").BindText(text)
	// end: Label
	return ui.Column().Children(title, status)
}

func exampleButton(ui nativane.UI) nativane.Child {
	// snippet: Button
	saved := nativane.NewState(ui, 0)
	isAllowed := nativane.Map(saved, func(count int) bool { return count < 3 })
	save := ui.Button().
		ID("save").
		Text("Save").
		BindEnabled(isAllowed).
		OnClick(func() { saved.Update(func(count int) int { return count + 1 }) })
	// end: Button
	return save
}

func exampleTextInput(ui nativane.UI) nativane.Child {
	// snippet: TextInput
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
	// end: TextInput
	return input
}

func exampleTextArea(ui nativane.UI) nativane.Child {
	// snippet: TextArea
	notes := nativane.NewState(ui, "Milk\nBread")
	area := ui.TextArea().
		ID("notes").
		AccessibleLabel("Notes").
		// Four lines high without this.
		Grow(1).
		BindValue(notes).
		OnChange(notes.Set)
	// end: TextArea
	return area
}

func exampleCheckbox(ui nativane.UI) nativane.Child {
	// snippet: Checkbox
	isAccepted := nativane.NewState(ui, false)
	terms := ui.Checkbox().
		ID("terms").
		Text("I accept the terms").
		BindChecked(isAccepted).
		OnChange(isAccepted.Set)
	// end: Checkbox
	return terms
}

func exampleSlider(ui nativane.UI) nativane.Child {
	// snippet: Slider
	volume := nativane.NewState(ui, 30.0)
	slider := ui.Slider().
		ID("volume").
		AccessibleLabel("Volume").
		Step(5).
		BindValue(volume).
		OnChange(volume.Set)
	// end: Slider
	return slider
}

func exampleProgressBar(ui nativane.UI) nativane.Child {
	// snippet: ProgressBar
	done := nativane.NewState(ui, 3.0)
	progress := ui.ProgressBar().
		ID("upload").
		AccessibleLabel("Upload").
		Maximum(8).
		BindValue(done)
	// end: ProgressBar
	return progress
}

//go:embed testdata/logo.png
var logoFile []byte

func exampleImage(ui nativane.UI) nativane.Child {
	// snippet: Image
	logo := ui.Image().
		ID("logo").
		AccessibleLabel("Logo of Example").
		Data(logoFile).
		Width(120)
	// end: Image
	return logo
}

func exampleToggle(ui nativane.UI) nativane.Child {
	// snippet: Toggle
	isDark := nativane.NewState(ui, false)
	dark := ui.Toggle().
		ID("dark").
		Text("Dark mode").
		BindChecked(isDark).
		OnChange(isDark.Set)
	// end: Toggle
	return dark
}

func exampleDialog(ui nativane.UI, window nativane.Window) nativane.Child {
	// snippet: Dialog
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
	// end: Dialog
	return button
}

func exampleMessage(ui nativane.UI, window nativane.Window) {
	save := func() { fmt.Println("saved") }
	// snippet: Message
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
	// end: Message
}

func exampleOpenDialog(ui nativane.UI, window nativane.Window) nativane.Button {
	load := func(path string) { fmt.Println(path) }
	// snippet: OpenDialog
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
	// end: OpenDialog
	return button
}

func exampleSaveDialog(ui nativane.UI, window nativane.Window) {
	save := func(path string) { fmt.Println(path) }
	// snippet: SaveDialog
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
	// end: SaveDialog
}

func exampleMenu(ui nativane.UI, window nativane.Window, isChanged *nativane.State[bool]) {
	save := func() { isChanged.Set(false) }
	// snippet: Menu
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
	// end: Menu
}

func exampleMenuItem(ui nativane.UI) nativane.MenuItem {
	// snippet: MenuItem
	wraps := nativane.NewState(ui, true)
	item := ui.MenuItem().
		Text("Wrap lines").
		BindChecked(wraps).
		// BindChecked shows a mark and nothing else: the handler changes it.
		OnClick(func() { wraps.Set(!wraps.Get()) })
	// end: MenuItem
	return item
}

func exampleSelect(ui nativane.UI) nativane.Child {
	// snippet: Select
	paper := nativane.NewState(ui, "A4")
	format := ui.Select().
		ID("format").
		AccessibleLabel("Paper").
		Options("A4", "Letter", "Legal").
		BindValue(paper).
		OnChange(paper.Set)
	// end: Select
	return format
}

func exampleRadioGroup(ui nativane.UI) nativane.Child {
	// snippet: RadioGroup
	sides := nativane.NewState(ui, "One")
	printed := ui.RadioGroup().
		ID("sides").
		AccessibleLabel("Sides").
		Options("One", "Both").
		BindValue(sides).
		OnChange(sides.Set)
	// end: RadioGroup
	return printed
}

type File struct {
	Path, Name string
	Size       int
}

func readFolder() []File {
	return []File{{"src/main.rs", "main.rs", 12}, {"src/lib.rs", "lib.rs", 4}}
}

var opened []string

func open(paths []string) { opened = paths }

func exampleTable(ui nativane.UI) nativane.Child {
	// snippet: Table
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
	// end: Table
	ui.Label().BindText(count)
	return table
}

func exampleSortedTable(ui nativane.UI) nativane.Child {
	// snippet: TableColumn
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
	// end: TableColumn
	table := ui.Table().AccessibleLabel("Sorted files").Children(name, size)
	return nativane.TableRecords(table, files, func(f File) []string {
		return []string{f.Name, fmt.Sprint(f.Size, " kB")}
	})
}

type Task struct {
	Key    string
	Title  string
	IsDone bool
}

func readTasks() []Task {
	return []Task{{Key: "1", Title: "Buy milk"}, {Key: "2", Title: "Call Ada"}}
}

func exampleList(ui nativane.UI) nativane.Child {
	// snippet: List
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
	// end: List
	return list
}

func exampleSeparator(ui nativane.UI) nativane.Child {
	// snippet: Separator
	line := ui.Separator().ID("line")
	// end: Separator
	return line
}

func exampleStates(ui nativane.UI) nativane.Child {
	// snippet: states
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
	// end: states
	return column
}

func exampleChildren(ui nativane.UI) nativane.Child {
	// snippet: children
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
	// end: children
	return list
}

func TestReferenceKinds(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		settingsWindow(ui)
		below := ui.Window()
		below.Child(exampleDialog(ui, below))
		exampleMessage(ui, below)
		exampleOpenDialog(ui, below).Destroy()
		exampleSaveDialog(ui, below)
		exampleMenu(ui, below, nativane.NewState(ui, true))
		below.Child(ui.Menu().Child(exampleMenuItem(ui)))
		window(ui,
			exampleColumn(ui), exampleRow(ui), exampleGrid(ui), exampleScrollView(ui), exampleTabs(ui),
			exampleTab(ui), exampleLabel(ui),
			exampleButton(ui), exampleTextInput(ui), exampleTextArea(ui), exampleCheckbox(ui), exampleToggle(ui),
			exampleSlider(ui), exampleProgressBar(ui), exampleImage(ui), exampleSelect(ui), exampleRadioGroup(ui), exampleTable(ui), exampleSortedTable(ui),
			exampleList(ui),
			exampleSeparator(ui),
			exampleStates(ui), exampleChildren(ui),
		)
		return nil
	})
	for _, err := range told {
		t.Error(err)
	}
}

// TestReferenceRecords has the example of the proposal, as it stands there.
func TestReferenceRecords(t *testing.T) {
	run(t, func(ui nativane.UI) []func() {
		// snippet: records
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
		// end: records
		window(ui, table, status)
		// If the rows are not there yet, the step runs again.
		shows := func(rows string) bool {
			found := testsupport.Rows(table.Handle())
			if !shownByNow(strings.HasSuffix(found, rows)) {
				return false
			}
			if !strings.HasSuffix(found, rows) {
				t.Errorf("%s does not end with %s", found, rows)
			}
			return true
		}
		return []func(){
			func() {},
			func() {
				if !shows("in view, src/main.rs=main.rs|14 kB, src/lib.rs=lib.rs|4 kB") {
					return
				}
				perform(t, table, "select src/main.rs")
			},
			// The header of the column "Name".
			func() {
				if err := testsupport.Perform(testsupport.Child(table.Handle(), 0), "click"); err != nil {
					t.Error(err)
				}
			},
			func() {
				if !shows("in view, src/lib.rs=lib.rs|4 kB, *src/main.rs=main.rs|14 kB") {
					return
				}
				expect(t, status, "text", `String("14 kB selected")`)
				opened = nil
				perform(t, table, "submit")
			},
			func() { equal(t, strings.Join(opened, " "), "src/main.rs") },
		}
	})
}

func TestReferenceListRecords(t *testing.T) {
	run(t, func(ui nativane.UI) []func() {
		// snippet: list-records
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
		// end: list-records
		window(ui, list, ui.Label().BindText(open))
		return nil
	})
}

func TestReferenceWindowStaysOpenTheFirstTime(t *testing.T) {
	isClosed := false
	run(t, func(ui nativane.UI) []func() {
		settings := settingsWindow(ui)
		closeIt := func() {
			if err := testsupport.Perform(settings.Handle(), "close"); err != nil {
				t.Error(err)
			}
		}
		return []func(){
			closeIt,
			func() { isClosed = testsupport.Property(settings.Handle(), "title") == "" },
		}
	})
	if isClosed {
		t.Error("the window is gone")
	}
}

func TestReferenceThreads(t *testing.T) {
	last := ""
	onMain(func() {
		err := nativane.NewApp("dev.nativane.Reference").Run(func(ui nativane.UI) error {
			// snippet: threads
			status := nativane.NewState(ui, "Loading ...")
			ui.Label().BindText(status)
			go func() {
				// Post runs the function on the goroutine of the application. It
				// returns false once that has ended: then stop working.
				ui.Post(func() { status.Set("Done") })
			}()
			// end: threads
			seen := nativane.Map(status, func(text string) string {
				last = text
				if text == "Done" {
					ui.Quit()
				}
				return text
			})
			ui.Window().Child(ui.Label().BindText(seen))
			return nil
		})
		if err != nil {
			t.Error(err)
		}
	})
	if last != "Done" {
		t.Error(last)
	}
}

func TestReferenceErrors(t *testing.T) {
	var result error
	onMain(func() {
		// snippet: errors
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
		// end: errors
		result = err
	})
	var wrong *nativane.BuildError
	if !errors.As(result, &wrong) || len(wrong.Errors) != 2 {
		t.Error(result)
	}
}

func TestReferenceClipboard(t *testing.T) {
	found := ""
	onMain(func() {
		err := nativane.NewApp("dev.nativane.Reference").Run(func(ui nativane.UI) error {
			// snippet: clipboard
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
			// end: clipboard
			ui.Window().Child(ui.Row().Children(copyLink, paste))
			buttons := []nativane.Button{copyLink, paste}
			var next func()
			next = func() {
				if len(buttons) > 0 {
					// Refused until the button is shown.
					if testsupport.Perform(buttons[0].Handle(), "click") == nil {
						buttons = buttons[1:]
					}
				} else if found = address.Get(); found != "" {
					ui.Quit()
					return
				}
				ui.Post(next)
			}
			ui.Post(next)
			return nil
		})
		if err != nil {
			t.Error(err)
		}
	})
	if found != "https://nativane.dev" {
		t.Error(found)
	}
}

func TestReferenceQuit(t *testing.T) {
	closed := 0
	onMain(func() {
		err := nativane.NewApp("dev.nativane.Reference").Run(func(ui nativane.UI) error {
			// snippet: quit
			quit := ui.Button().Text("Quit").OnClick(ui.Quit)
			// end: quit
			ui.Window().OnClosed(func() { closed++ }).Child(quit)
			ui.Window().OnClosed(func() { closed++ })
			// Refused until the button is shown.
			var click func()
			click = func() {
				if testsupport.Perform(quit.Handle(), "click") != nil {
					ui.Post(click)
				}
			}
			ui.Post(click)
			return nil
		})
		if err != nil {
			t.Error(err)
		}
	})
	if closed != 2 {
		t.Error(closed)
	}
}
