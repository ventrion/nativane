// The program of the guide "Many records": the stock of a warehouse.
package main

import (
	"cmp"
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// snippet: record
type Item struct {
	Key, Name string
	Count     int
}

// stock makes 10,000 items with made-up names and counts.
func stock() []Item {
	kinds := []string{"Bolt", "Nut", "Washer", "Screw", "Hinge"}
	items := make([]Item, 10_000)
	for n := range items {
		name := fmt.Sprintf("%s %05d", kinds[n%5], n)
		items[n] = Item{Key: strconv.Itoa(n), Name: name, Count: n * 37 % 500}
	}
	return items
}

// end: record

func main() {
	if err := nativane.NewApp("dev.nativane.GuideRecords").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	// snippet: table
	items := nativane.NewRecords(ui, stock(), func(item Item) string { return item.Key })
	byName := ui.TableColumn().ID("by-name").Text("Name").Grow(1)
	byCount := ui.TableColumn().ID("by-count").Text("Count").Width(90).
		TextAlign(nativane.TextAlignEnd)
	table := ui.Table().ID("stock").AccessibleLabel("Stock").Multiple(true).Grow(1).
		Children(byName, byCount)
	nativane.TableRecords(table, items, func(item Item) []string {
		return []string{item.Name, strconv.Itoa(item.Count)}
	})
	// end: table

	// snippet: sort
	sortBy(items, byName, byCount, func(a, b Item) int { return cmp.Compare(a.Name, b.Name) })
	sortBy(items, byCount, byName, func(a, b Item) int { return cmp.Compare(a.Count, b.Count) })
	// end: sort

	// snippet: selection
	chosen := nativane.NewState(ui, []string{})
	table.BindSelection(chosen).OnChange(chosen.Set)
	restock := ui.Button().ID("restock").Text("Add 100").
		BindEnabled(nativane.Map(chosen, func(keys []string) bool { return len(keys) > 0 })).
		OnClick(func() {
			for _, key := range chosen.Get() {
				items.Update(key, func(item *Item) { item.Count += 100 })
			}
		})
	marked := ui.Label().ID("chosen").Grow(1).
		BindText(nativane.Map(chosen, func(keys []string) string {
			return fmt.Sprint(len(keys), " chosen")
		}))
	// end: selection

	// snippet: all
	total := nativane.MapRecords(items, func(all []Item) string {
		pieces := 0
		for _, item := range all {
			pieces += item.Count
		}
		return fmt.Sprintf("%d items, %d pieces", len(all), pieces)
	})
	ends := nativane.NewState(ui, "")
	report := ui.Button().ID("report").Text("Report").OnClick(func() {
		if all := items.All(); len(all) > 0 {
			ends.Set("From " + all[0].Name + " to " + all[len(all)-1].Name)
		}
	})
	// end: all

	// snippet: window
	buttons := ui.Row().Gap(8).Align(nativane.AlignCenter).Children(restock, marked, report)
	ui.Window().ID("main").Title("Stock").Width(420).Height(420).Child(
		ui.Column().Padding(12).Gap(8).Align(nativane.AlignStretch).Children(
			table,
			buttons,
			ui.Label().ID("total").BindText(total),
			ui.Label().ID("ends").BindText(ends),
		),
	)
	// end: window
	return nil
}

// snippet: sort-by

// sortBy has a click on the header of column sort the records and move the arrow.
func sortBy(items *nativane.Records[Item], column, other nativane.TableColumn,
	order func(a, b Item) int,
) {
	column.OnClick(func() {
		items.SortFunc(order)
		column.Sort(nativane.SortOrderAscending)
		other.Sort(nativane.SortOrderNone)
	})
}

// end: sort-by
