// The program of the guide "A list with controls in its rows": a shopping list.
package main

import (
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// snippet: record
type Item struct {
	Key, Name string
	IsBought  bool
}

func item(number int, name string) Item {
	return Item{Key: strconv.Itoa(number), Name: name}
}

// end: record

func main() {
	if err := nativane.NewApp("dev.nativane.GuideList").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	// snippet: records
	first := []Item{item(1, "Bread"), item(2, "Milk"), item(3, "Apples")}
	items := nativane.NewRecords(ui, first, func(item Item) string { return item.Key })
	left := nativane.MapRecords(items, func(all []Item) string {
		count := 0
		for _, item := range all {
			if !item.IsBought {
				count++
			}
		}
		return fmt.Sprint(count, " to buy")
	})
	// end: records

	// snippet: list
	// The key of the row whose name field gets the focus when it is built.
	wanted := ""
	list := ui.List().ID("items").AccessibleLabel("Shopping list").Grow(1)
	nativane.ListRecords(list, items, func(record nativane.Signal[Item]) nativane.Child {
		return row(ui, items, record, &wanted)
	})
	// end: list

	// snippet: add
	made := nativane.NewState(ui, 3)
	add := ui.Button().ID("add").Text("Add item").OnClick(func() {
		number := made.Get() + 1
		made.Set(number)
		// First say who gets the focus, then add the record and show its row.
		wanted = strconv.Itoa(number)
		items.Put(item(number, ""))
		list.ScrollTo(strconv.Itoa(number))
	})
	// end: add

	// snippet: window
	ui.Window().ID("main").Title("Shopping").Width(360).Height(320).Child(
		ui.Column().Padding(12).Gap(8).Align(nativane.AlignStretch).Children(
			list,
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Label().ID("left").BindText(left).Grow(1),
				add,
			),
		),
	)
	// end: window
	return nil
}

// snippet: row
// row builds the row of one record. It runs when the row comes into view.
func row(
	ui nativane.UI, items *nativane.Records[Item], record nativane.Signal[Item], wanted *string,
) nativane.Child {
	// The key of a record never changes, so it can be read once.
	key := record.Get().Key
	bought := ui.Checkbox().
		ID("bought-" + key).
		AccessibleLabel("Bought").
		BindChecked(nativane.Map(record, func(item Item) bool { return item.IsBought })).
		OnChange(func(isBought bool) {
			items.Update(key, func(item *Item) { item.IsBought = isBought })
		})
	name := ui.TextInput().
		ID("name-" + key).
		AccessibleLabel("Name").
		Grow(1).
		BindValue(nativane.Map(record, func(item Item) string { return item.Name })).
		OnChange(func(text string) {
			items.Update(key, func(item *Item) { item.Name = text })
		})
	// snippet: focus
	if *wanted == key {
		*wanted = ""
		name.Focus()
	}
	// end: focus
	remove := ui.Button().ID("remove-" + key).Text("Remove").
		OnClick(func() { items.Remove(key) })
	return ui.Row().Gap(8).Align(nativane.AlignCenter).Children(bought, name, remove)
}

// end: row
