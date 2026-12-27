// A list of tasks: add one with Enter, tick it off, remove it, count the open
// ones, and show only those.
package main

// snippet: tasks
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

// snippet: row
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

// end: row
// end: tasks
