// The program of the guide "A document": a small text editor.
package main

import (
	"log"
	"os"
	"path/filepath"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// snippet: document

// document is what the application knows.
type document struct {
	ui     nativane.UI
	window nativane.Window
	text   *nativane.State[string]
	// The path of the file, or empty before there is one.
	path      *nativane.State[string]
	isChanged *nativane.State[bool]
}

// end: document

func main() {
	if err := nativane.NewApp("dev.nativane.GuideDocument").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	doc := &document{
		ui:        ui,
		window:    ui.Window().ID("main").Width(480).Height(320),
		text:      nativane.NewState(ui, ""),
		path:      nativane.NewState(ui, ""),
		isChanged: nativane.NewState(ui, false),
	}

	// snippet: window
	text := ui.TextArea().ID("text").AccessibleLabel("Text").Grow(1).
		BindValue(doc.text).
		OnChange(func(text string) {
			doc.text.Set(text)
			doc.isChanged.Set(true)
		}).
		Focus()
	title := nativane.Combine(doc.path, doc.isChanged, func(path string, isChanged bool) string {
		name := "Untitled"
		if path != "" {
			name = filepath.Base(path)
		}
		if isChanged {
			name += " (changed)"
		}
		return name
	})
	content := ui.Column().Padding(8).Align(nativane.AlignStretch).Child(text)
	doc.window.BindTitle(title).Child(content)
	// end: window

	// snippet: menu
	item := func(id, text, keys string, then func()) nativane.MenuItem {
		return ui.MenuItem().ID(id).Text(text).Shortcut(keys).OnClick(then)
	}
	doc.window.Child(ui.Menu().Text("File").Children(
		item("menu-new", "New", "Ctrl+N", func() { doc.leave(doc.clear) }),
		item("menu-open", "Open…", "Ctrl+O", func() { doc.leave(doc.open) }),
		item("menu-save", "Save", "Ctrl+S", func() { doc.save(func() {}) }),
		ui.Separator(),
		ui.MenuItem().ID("menu-quit").Role(nativane.MenuRoleQuit),
	))
	// end: menu

	// snippet: close
	// The button of the window and "Quit" both ask here.
	doc.window.OnCloseRequested(func() { doc.leave(doc.window.Close) })
	// end: close
	return nil
}

// snippet: leave

// leave asks what to do with changes, if there are any, and then goes on.
func (d *document) leave(then func()) {
	if !d.isChanged.Get() {
		then()
		return
	}
	d.ui.Message().ID("unsaved").Title("Save the changes?").Text("They are lost otherwise.").
		Confirm("Save").OnConfirm(func() { d.save(then) }).
		Reject("Don't save").OnReject(then).
		Cancel("Cancel").
		Open(d.window)
}

func (d *document) clear() { d.show("", "") }

// end: leave

// snippet: save
func (d *document) save(then func()) {
	if path := d.path.Get(); path != "" {
		d.write(path, then)
		return
	}
	d.ui.SaveDialog().ID("save-dialog").FileName("note.txt").Extensions("txt").
		OnConfirm(func(path string) { d.write(path, then) }).
		Open(d.window)
}

func (d *document) write(path string, then func()) {
	if err := os.WriteFile(path, []byte(d.text.Get()), 0o644); err != nil {
		d.tell("Cannot save the file", err.Error())
		return
	}
	d.path.Set(path)
	d.isChanged.Set(false)
	then()
}

// end: save

// snippet: open
func (d *document) open() {
	d.ui.OpenDialog().ID("open-dialog").Extensions("txt").
		OnConfirm(func(paths []string) { d.read(paths[0]) }).
		Open(d.window)
}

func (d *document) read(path string) {
	text, err := os.ReadFile(path)
	if err != nil {
		d.tell("Cannot open the file", err.Error())
		return
	}
	d.show(string(text), path)
}

func (d *document) show(text, path string) {
	d.text.Set(text)
	d.path.Set(path)
	d.isChanged.Set(false)
}

func (d *document) tell(title, text string) {
	d.ui.Message().ID("error").Title(title).Text(text).Open(d.window)
}

// end: open
