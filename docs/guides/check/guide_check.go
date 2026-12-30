// The program of the guide "Check an application": it splits a bill. This is how
// it is after the guide has repaired guide_check_first.
package main

import (
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// number is 0 for a text that is not one.
func number(text string) float64 {
	value, _ := strconv.ParseFloat(text, 64)
	return value
}

func main() {
	if err := nativane.NewApp("dev.nativane.GuideCheck").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	amount := nativane.NewState(ui, "40")
	people := nativane.NewState(ui, "2")
	hasTip := nativane.NewState(ui, false)

	// snippet: share
	// The tip is an input of the signal, so a click on it computes anew.
	each := nativane.Combine(amount, people, func(amount, people string) float64 {
		return number(amount) / number(people)
	})
	share := nativane.Combine(each, hasTip, func(share float64, hasTip bool) string {
		if hasTip {
			share *= 1.1
		}
		return fmt.Sprintf("Each pays %.2f", share)
	})
	// end: share

	// snippet: amount
	amountField := ui.TextInput().
		ID("amount").
		AccessibleLabel("Amount").
		Grow(1).
		BindValue(amount).
		OnChange(amount.Set)
	// end: amount
	peopleField := ui.Select().
		ID("people").
		AccessibleLabel("People").
		Options("1", "2", "3", "4").
		BindValue(people).
		OnChange(people.Set)
	tip := ui.Checkbox().
		ID("tip").
		Text("Add 10% tip").
		BindChecked(hasTip).
		OnChange(hasTip.Set)

	ui.Window().ID("main").Title("Split the bill").Width(360).Child(
		ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Label().Text("Amount"), amountField,
			),
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Label().Text("People"), peopleField,
			),
			tip,
			ui.Label().ID("share").BindText(share),
		),
	)
	return nil
}
