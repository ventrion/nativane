// A counter.
package main

import (
	"fmt"
	"log"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	err := nativane.NewApp("dev.nativane.Counter").Run(func(ui nativane.UI) error {
		count := nativane.NewState(ui, 0)
		text := nativane.Map(count, func(n int) string { return fmt.Sprint("Count: ", n) })

		ui.Window().ID("main").Title("Counter").Width(280).Child(
			ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
				ui.Label().ID("count").BindText(text),
				ui.Row().Gap(8).Justify(nativane.JustifyEnd).Children(
					ui.Button().ID("reset").Text("Reset").OnClick(func() { count.Set(0) }),
					ui.Button().ID("increment").Text("Increment").OnClick(func() {
						count.Update(func(n int) int { return n + 1 })
					}),
				),
			),
		)
		return nil
	})
	if err != nil {
		log.Fatal(err)
	}
}
