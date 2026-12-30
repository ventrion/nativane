// The first try of the program of the guide "Check an application", which splits
// a bill. It has two faults on purpose, which the guide finds.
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
	// A fault: the tip is only read here, so a click on it computes nothing.
	share := nativane.Combine(amount, people, func(amount, people string) string {
		share := number(amount) / number(people)
		if hasTip.Get() {
			share *= 1.1
		}
		return fmt.Sprintf("Each pays %.2f", share)
	})
	// end: share

	// snippet: amount
	// A fault: the label beside the field does not name it.
	amountField := ui.TextInput().
		ID("amount").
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
