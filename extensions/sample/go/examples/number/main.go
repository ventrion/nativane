// A number that the application and its user change.

// snippet: program
package main

import (
	"fmt"
	"log"

	nativane "github.com/ventrion/nativane/bindings/go"
	sample "github.com/ventrion/nativane/extensions/sample/go"
)

func main() {
	err := nativane.NewApp("dev.nativane.Sample").Run(func(ui nativane.UI) error {
		amount := nativane.NewState(ui, 3.0)
		number := sample.NewStepper(ui).
			ID("number").
			AccessibleLabel("Number").
			BindAmount(amount).
			OnChange(amount.Set)
		text := nativane.Map(amount, func(now float64) string {
			return fmt.Sprint("The number is ", now)
		})

		ui.Window().ID("main").Title("Sample").Width(280).Child(
			ui.Column().Padding(16).Gap(12).Children(
				number,
				ui.Label().ID("shown").BindText(text),
				ui.Button().ID("ten").Text("Ten").OnClick(func() { amount.Set(10) }),
				ui.Button().ID("reset").Text("Reset").OnClick(func() { number.Reset() }),
			),
		)
		return nil
	})
	if err != nil {
		log.Fatal(err)
	}
}

// end: program
