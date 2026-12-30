// The Go program of the suite for bindings. What it does and prints is said in
// crates/nativane-conformance/src/bin/nativane-binding/main.rs, the same program
// in Rust, whose interfaces these are.
package main

import (
	"cmp"
	"errors"
	"fmt"
	"os"
	"runtime"
	"strconv"
	"strings"
	"sync/atomic"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	scenario := os.Args[len(os.Args)-1]
	if err := run(scenario); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

func run(scenario string) error {
	app := nativane.NewApp("dev.nativane.Binding")
	switch scenario {
	case "every":
		return app.Run(every)
	case "signals":
		return app.Run(signals)
	case "children":
		return app.Run(children)
	case "windows":
		return app.Run(windows)
	case "records":
		return app.Run(records)
	case "list":
		return app.Run(list)
	case "scrolling":
		return app.Run(scrolling)
	case "context_menu":
		return app.Run(contextMenu)
	case "clipboard":
		return app.Run(clipboard)
	case "quit":
		return app.Run(quit)
	case "errors":
		return app.Run(mistakes)
	case "no_window":
		return app.Run(noWindow)
	case "later_errors":
		return laterErrors(app)
	case "failing_handler":
		return failingHandler(app)
	case "content":
		return app.Run(content)
	case "post":
		return app.Run(post)
	case "flood":
		return app.Run(flood)
	}
	return fmt.Errorf("there is no scenario %q", scenario)
}

// button makes a button with its id as text. It writes its click to the log and
// then does action.
func button(ui nativane.UI, log eventLog, id string, action func()) nativane.Button {
	return ui.Button().ID(id).Text(id).OnClick(func() {
		log.event(id, "click")
		action()
	})
}

func signals(ui nativane.UI) error {
	log := newEventLog(ui)
	count := nativane.NewState(ui, 0)
	name := nativane.NewState(ui, "Ada")
	code := nativane.NewState(ui, "AB")
	isOn := nativane.NewState(ui, false)

	counted := nativane.Map(count, func(n int) string { return fmt.Sprint(n, " clicks") })
	summary := nativane.Combine(name, count, func(name string, n int) string {
		return fmt.Sprintf("%s: %d", name, n)
	})
	// Its text follows the signal, until the button `fix` sets one.
	shown := ui.Label().ID("counted").BindText(counted)
	copied := ui.Label().ID("copy")
	ui.Window().ID("main").Child(ui.Column().Children(
		shown,
		ui.Label().ID("summary").BindText(summary),
		// A number, insets, a length and an enum that follow.
		ui.Column().ID("bound").
			BindGap(nativane.Map(count, func(n int) float64 { return float64(n) })).
			BindPadding(nativane.Map(count, func(n int) nativane.Insets {
				return nativane.UniformInsets(float64(n))
			})).
			BindWidth(nativane.Map(count, func(n int) nativane.Length {
				return nativane.Length(200 + n)
			})).
			BindAlign(nativane.Map(isOn, func(isOn bool) nativane.Align {
				if isOn {
					return nativane.AlignCenter
				}
				return nativane.AlignStart
			})),
		// The handler of this one takes what was entered over into the state.
		ui.TextInput().ID("name").BindValue(name).OnChange(func(text string) {
			log.eventWith("name", "change", text)
			name.Set(text)
		}),
		// And the handler of this one corrects it.
		ui.TextInput().ID("code").BindValue(code).OnChange(func(text string) {
			log.eventWith("code", "change", text)
			code.Set(strings.ToUpper(text))
		}),
		ui.Checkbox().ID("on").Text("On").BindChecked(isOn).OnChange(func(value bool) {
			log.eventWith("on", "change", value)
			isOn.Set(value)
		}),
		// A truth value that follows.
		ui.Label().ID("hint").Text("On").BindVisible(isOn),
		ui.Button().ID("off").Text("Off").
			BindEnabled(nativane.Map(isOn, func(isOn bool) bool { return !isOn })),
		button(ui, log, "more", func() { count.Update(func(n int) int { return n + 1 }) }),
		button(ui, log, "reset", func() { count.Set(0) }),
		// A value ends the binding.
		button(ui, log, "fix", func() { shown.Text("fixed") }),
		button(ui, log, "take", func() { copied.Text(name.Get()) }),
		copied,
		log.label(),
	))
	return nil
}

func children(ui nativane.UI) error {
	log := newEventLog(ui)
	item := func(id string) nativane.Label { return ui.Label().ID(id).Text(id) }
	a, b, c, d, e := item("a"), item("b"), item("c"), item("d"), item("e")
	list := ui.Column().ID("list").Children(a, b).Child(c)
	other := ui.Row().ID("other").Children(e)
	own := ui.Button().ID("own").Text("own")
	own.OnClick(func() {
		log.event("own", "click")
		own.Destroy()
	})
	ui.Window().ID("main").Child(ui.Column().Children(
		list,
		other,
		button(ui, log, "insert", func() { list.Insert(1, d) }),
		// To another parent, and to the end of the same one.
		button(ui, log, "move", func() { other.Child(a) }),
		button(ui, log, "last", func() { list.Child(d) }),
		// What is taken out keeps its state, and can be a child again.
		button(ui, log, "detach", c.Detach),
		button(ui, log, "attach", func() { other.Insert(0, c) }),
		button(ui, log, "destroy", b.Destroy),
		button(ui, log, "clear", func() { list.Clear() }),
		own,
		log.label(),
	))
	return nil
}

func windows(ui nativane.UI) error {
	log := newEventLog(ui)
	second := nativane.NewState[*nativane.Window](ui, nil)
	input := ui.TextInput().ID("input").AccessibleLabel("Input")
	main := ui.Window().ID("main").Title("Main")
	main.OnCloseRequested(func() { log.event("main", "close_requested") }).
		Child(ui.Column().Children(
			button(ui, log, "open", func() {
				// With the first handler it stays when the user asks to close it.
				window := ui.Window().ID("second").Title("Second").
					OnCloseRequested(func() { log.event("second", "close_requested") }).
					OnClosed(func() { log.event("second", "closed") }).
					Child(ui.Label().ID("inside").Text("Inside"))
				second.Set(&window)
			}),
			button(ui, log, "shut", func() {
				if window := second.Get(); window != nil {
					window.Close()
				}
			}),
			button(ui, log, "focus", func() { input.Focus() }),
			// Closing the last window ends the application, without asking.
			button(ui, log, "end", main.Close),
			input,
			log.label(),
		))
	return nil
}

// records has a Table of records, with the name as the key. A click on a header
// sorts, the buttons change the records, and a Label counts them.
func records(ui nativane.UI) error {
	type file struct {
		name string
		size int
	}
	log := newEventLog(ui)
	files := nativane.NewRecords(ui, []file{{"b", 2}, {"a", 3}, {"c", 1}},
		func(f file) string { return f.name })
	chosen := nativane.NewState(ui, []string{})
	table := ui.Table().ID("files").AccessibleLabel("Files").Multiple(true).Height(200).Width(300)
	table.Children(
		ui.TableColumn().ID("name").Text("Name").Grow(1).OnClick(func() {
			log.event("name", "click")
			files.SortFunc(func(a, b file) int { return strings.Compare(a.name, b.name) })
		}),
		ui.TableColumn().ID("size").Text("Size").Width(90).OnClick(func() {
			log.event("size", "click")
			files.SortFunc(func(a, b file) int { return cmp.Compare(a.size, b.size) })
		}),
	)
	nativane.TableRecords(table, files, func(f file) []string {
		return []string{f.name, fmt.Sprint(f.size, " kB")}
	})
	table.BindSelection(chosen).OnChange(func(keys []string) {
		log.eventWith("files", "change", keys)
		chosen.Set(keys)
	}).OnSubmit(func() { log.event("files", "submit") })
	count := nativane.MapRecords(files, func(files []file) string {
		return fmt.Sprint(len(files), " files")
	})
	ui.Window().Child(ui.Column().Children(
		table,
		ui.Label().ID("count").BindText(count),
		button(ui, log, "change", func() { files.Update("b", func(f *file) { f.size = 5 }) }),
		button(ui, log, "add", func() { files.Put(file{"d", 0}) }),
		button(ui, log, "remove", func() { files.Remove("a") }),
		log.label(),
	))
	return nil
}

// list has a List of records, with the name as the key. The row of each has two Labels and
// a Button that doubles the size; further buttons change the records, and a Label counts
// them.
func list(ui nativane.UI) error {
	type file struct {
		name string
		size int
	}
	log := newEventLog(ui)
	files := nativane.NewRecords(ui, []file{{"b", 2}, {"a", 3}, {"c", 1}},
		func(f file) string { return f.name })
	list := ui.List().ID("files").AccessibleLabel("Files").RowHeight(30).Height(200).Width(300)
	nativane.ListRecords(list, files, func(item nativane.Signal[file]) nativane.Child {
		name := item.Get().name
		double := "double-" + name
		return ui.Row().Children(
			ui.Label().ID("name-"+name).BindText(nativane.Map(item, func(f file) string {
				return f.name
			})),
			ui.Label().ID("size-"+name).BindText(nativane.Map(item, func(f file) string {
				return fmt.Sprint(f.size, " kB")
			})),
			ui.Button().ID(double).Text("Double").OnClick(func() {
				log.event(double, "click")
				files.Update(item.Get().name, func(f *file) { f.size *= 2 })
			}),
		)
	})
	count := nativane.MapRecords(files, func(files []file) string {
		return fmt.Sprint(len(files), " files")
	})
	ui.Window().Child(ui.Column().Children(
		list,
		ui.Label().ID("count").BindText(count),
		button(ui, log, "sort", func() {
			files.SortFunc(func(a, b file) int { return strings.Compare(a.name, b.name) })
		}),
		button(ui, log, "add", func() { files.Put(file{"d", 0}) }),
		button(ui, log, "remove", func() { files.Remove("a") }),
		log.label(),
	))
	return nil
}

// scrolling has a view with more in it than it shows.
func scrolling(ui nativane.UI) error {
	log := newEventLog(ui)
	lines := ui.Column()
	label := func(index int) nativane.Label {
		line := ui.Label().ID(fmt.Sprint("line", index)).Height(50)
		lines.Child(line)
		return line
	}
	first := label(0)
	for index := 1; index < 19; index++ {
		label(index)
	}
	last := label(19)
	ui.Window().ID("main").Child(ui.Column().Children(
		button(ui, log, "end", func() { last.ScrollIntoView() }),
		button(ui, log, "start", func() { first.ScrollIntoView() }),
		ui.ScrollView().ID("view").Height(100).Child(lines),
		log.label(),
	))
	return nil
}

// contextMenu has a label with a context menu, which is replaced and taken away.
func contextMenu(ui nativane.UI) error {
	log := newEventLog(ui)
	menu := func(id string) nativane.Menu {
		item := ui.MenuItem().ID(id).Text(id)
		return ui.Menu().Child(item.OnClick(func() { log.event(id, "click") }))
	}
	label := ui.Label().ID("label").Text("Label").ContextMenu(menu("old"))
	ui.Window().ID("main").Child(ui.Column().Children(
		label,
		button(ui, log, "replace", func() { label.ContextMenu(menu("new")) }),
		button(ui, log, "remove", func() { label.RemoveContextMenu() }),
		log.label(),
	))
	return nil
}

// quit ends the application from inside, with a window whose handler would keep it.
// What is posted before that must not run.
func clipboard(ui nativane.UI) error {
	log := newEventLog(ui)
	text := nativane.NewState(ui, "")
	isBoth := nativane.NewState(ui, false)
	found := nativane.NewState(ui, "")
	paste := func() {
		ui.PasteText(func(text string) { found.Set(found.Get() + "[" + text + "]") })
	}
	ui.Window().ID("main").Title("Main").Child(ui.Column().Children(
		ui.TextArea().ID("text").AccessibleLabel("Text").BindValue(text).
			OnChange(func(value string) {
				text.Set(value)
				log.event("text", "change")
			}),
		ui.Checkbox().ID("both").Text("Both").BindChecked(isBoth).OnChange(func(checked bool) {
			isBoth.Set(checked)
			log.event("both", "change")
		}),
		button(ui, log, "copy", func() {
			ui.CopyText(text.Get())
			if isBoth.Get() {
				paste()
			}
		}),
		button(ui, log, "paste", paste),
		ui.Label().ID("found").BindText(found),
		log.label(),
	))
	return nil
}

func quit(ui nativane.UI) error {
	log := newEventLog(ui)
	ui.Window().ID("main").Title("Main").Child(ui.Column().Children(
		button(ui, log, "open", func() {
			ui.Window().ID("second").Title("Second").
				OnCloseRequested(func() { log.event("second", "close_requested") })
		}),
		button(ui, log, "quit", func() {
			ui.Post(func() { os.Exit(3) })
			ui.Quit()
		}),
		log.label(),
	))
	return nil
}

// mistakes has each in a line of its own and in this order.
func mistakes(ui nativane.UI) error {
	window := ui.Window()
	column := ui.Column()
	window.Child(column)
	gone := ui.Button()
	gone.Destroy()
	count := nativane.NewState(ui, 0)
	other := nativane.NewState(ui, 0)

	ui.Checkbox().Width(-4)
	ui.TextInput().Height(-3)
	ui.Label().MinWidth(-2)
	ui.Row().Gap(-8)
	column.Padding(-1)
	gone.Text("too late")
	window.Child(ui.Label())
	// A function that computes must not set a state.
	nativane.Map(count, func(n int) int {
		other.Set(1)
		return n
	})
	return errors.New("the application's own error")
}

// noWindow is an interface that would never end.
func noWindow(ui nativane.UI) error {
	ui.Label().Text("Alone")
	return nil
}

// laterErrors has mistakes that are made while the application runs. The handler
// for errors adds each as a line to the text of the label `errors`.
func laterErrors(app *nativane.App) error {
	var text *nativane.State[string]
	var column nativane.Column
	app.OnError(func(err *nativane.Error) {
		text.Update(func(all string) string { return all + err.Error() + "\n" })
		// A mistake of the handler itself is printed, and not given to it.
		if err.Method == "Width" {
			column.Padding(-1)
		}
	})
	return app.Run(func(ui nativane.UI) error {
		log := newEventLog(ui)
		text = nativane.NewState(ui, "")
		column = ui.Column()
		isWrong := nativane.NewState(ui, false)
		gone := ui.Button()
		gone.Destroy()
		// The mistake of a later value of a signal.
		row := ui.Row().BindGap(nativane.Map(isWrong, func(isWrong bool) float64 {
			if isWrong {
				return -1
			}
			return 2
		}))
		status := ui.Label().ID("status").Text("started")
		ui.Window().ID("main").Child(column.Children(
			button(ui, log, "wrong", func() { column.Gap(-1) }),
			button(ui, log, "gone", func() { gone.Text("x") }),
			button(ui, log, "signal", func() { isWrong.Set(true) }),
			// The handler for errors makes a mistake when it gets this one.
			button(ui, log, "inner", func() { status.Width(-1) }),
			button(ui, log, "more", func() { status.Text("still here") }),
			row,
			status,
			ui.Label().ID("errors").BindText(text),
			log.label(),
		))
		return nil
	})
}

// failingHandler has a handler that panics.
func failingHandler(app *nativane.App) error {
	var text *nativane.State[string]
	app.OnError(func(err *nativane.Error) {
		text.Update(func(all string) string { return all + err.Error() + "\n" })
	})
	return app.Run(func(ui nativane.UI) error {
		log := newEventLog(ui)
		text = nativane.NewState(ui, "")
		did := ui.Label().ID("did")
		status := ui.Label().ID("status").Text("started")
		ui.Window().ID("main").Child(ui.Column().Children(
			button(ui, log, "fail", func() {
				did.Text("before")
				panic("the handler fails")
			}),
			button(ui, log, "more", func() { status.Text("still here") }),
			did,
			status,
			ui.Label().ID("errors").BindText(text),
			log.label(),
		))
		return nil
	})
}

// post has another goroutine hand two texts to that of the application, which
// appends each to the state that `done` shows.
func post(ui nativane.UI) error {
	log := newEventLog(ui)
	done := nativane.NewState(ui, "")
	ui.Window().ID("main").Child(ui.Column().Children(
		button(ui, log, "start", func() {
			go func() {
				for _, part := range []string{"one ", "two"} {
					ui.Post(func() {
						done.Update(func(all string) string { return all + part })
					})
				}
			}()
		}),
		ui.Label().ID("done").BindText(done),
		log.label(),
	))
	return nil
}

// flood has two buttons. `some` posts 500 functions, each of which keeps the
// application busy for 100 microseconds and adds one to the number that `done`
// shows. `start` has four goroutines post such functions without a pause, and
// returns when 1,100 are waiting. The 1,000th that runs ends the application.
func flood(ui nativane.UI) error {
	log := newEventLog(ui)
	done := nativane.NewState(ui, 0)
	var waiting atomic.Int32
	// Only the goroutine of the application uses it.
	ran := 0
	work := func() {
		for start := time.Now(); time.Since(start) < 100*time.Microsecond; {
		}
	}
	piece := func() {
		work()
		waiting.Add(-1)
		ran++
		if ran == 1_000 {
			ui.Quit()
		}
	}
	post := func() {
		for {
			if waiting.Load() >= 20_000 {
				runtime.Gosched()
				continue
			}
			waiting.Add(1)
			if !ui.Post(piece) {
				return
			}
		}
	}
	ui.Window().ID("main").Child(ui.Column().Children(
		button(ui, log, "some", func() {
			for range 500 {
				ui.Post(func() {
					work()
					done.Update(func(number int) int { return number + 1 })
				})
			}
		}),
		button(ui, log, "start", func() {
			for range 4 {
				go post()
			}
			for waiting.Load() < 1_100 {
				runtime.Gosched()
			}
		}),
		ui.Label().ID("done").BindText(nativane.Map(done, strconv.Itoa)),
		log.label(),
	))
	return nil
}
