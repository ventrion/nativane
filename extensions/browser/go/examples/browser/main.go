// A small browser: an address, a page, and what the user does there. "Notes" shows HTML of
// the application instead, which sends what is typed in it.
package main

import (
	"fmt"
	"log"
	"os"
	"unicode/utf8"

	nativane "github.com/ventrion/nativane/bindings/go"
	browser "github.com/ventrion/nativane/extensions/browser/go"
)

// snippet: program

const notes = `<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>`

func main() {
	if err := nativane.NewApp("dev.nativane.Browser").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	// Without an address on the command line it begins with the notes.
	var first string
	if len(os.Args) > 1 {
		first = os.Args[1]
	}
	address := nativane.NewState(ui, first)
	typed := nativane.NewState(ui, first)
	title := nativane.NewState(ui, "")
	problem := nativane.NewState(ui, "")

	page := browser.New(ui).
		ID("page").
		AccessibleLabel("Page").
		BindAddress(address).
		Grow(1)
	if first == "" {
		page.Html(notes)
	}
	page.OnAddress(func(now string) {
		address.Set(now)
		typed.Set(now)
		problem.Set("")
	}).
		OnTitle(title.Set).
		OnError(problem.Set).
		// It opens no window; here the page takes the place of the one before.
		OnNewWindow(address.Set).
		OnMessage(func(note string) {
			page.Send(fmt.Sprintf("%d characters", utf8.RuneCountInString(note)))
		})

	enter := ui.TextInput().
		ID("address").
		AccessibleLabel("Address").
		BindValue(typed).
		OnChange(typed.Set).
		OnSubmit(func() {
			problem.Set("")
			if typed.Get() == address.Get() {
				page.Reload()
			} else {
				address.Set(typed.Get())
			}
		}).
		Grow(1)
	button := func(id, text string, click func()) nativane.Button {
		return ui.Button().ID(id).Text(text).OnClick(click)
	}
	bar := ui.Row().Gap(8).Children(
		button("back", "Back", func() { page.Back() }),
		button("forward", "Forward", func() { page.Forward() }),
		button("reload", "Reload", func() { page.Reload() }),
		enter,
		button("notes", "Notes", func() {
			typed.Set("")
			address.Set("")
			page.Html(notes)
		}),
	)
	status := ui.Label().ID("problem").BindText(problem)
	ui.Window().ID("main").BindTitle(title).Width(720).Height(520).Child(
		ui.Column().Padding(12).Gap(8).Children(bar, page, status),
	)
	return nil
}

// end: program
