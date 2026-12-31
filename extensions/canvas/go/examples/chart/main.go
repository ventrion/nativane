// What was sold in each month, of which the user chooses one.
package main

import (
	"fmt"
	"log"
	"slices"

	nativane "github.com/ventrion/nativane/bindings/go"
	canvas "github.com/ventrion/nativane/extensions/canvas/go"
)

// snippet: chart

// Month is a bar of the chart.
type Month struct {
	Name string
	Sold float64
}

// Words say what was sold.
func (m Month) Words() string { return fmt.Sprintf("%s: %g", m.Name, m.Sold) }

func draw(pen *canvas.Pen, months []Month) {
	wide := pen.Width() / float64(len(months))
	for i, month := range months {
		high := pen.Glide(month.Name, month.Sold, 0.2)
		x := float64(i) * wide
		bar := canvas.Rect{X: x, Y: 90 - high, Width: wide - 8, Height: high}
		color := canvas.Muted
		if pen.Part(month.Name, month.Words(), bar) {
			color = canvas.Accent
		}
		pen.Fill(color).RoundRect(bar, 3)
		pen.Fill(canvas.Text).Text(x, 94, month.Name)
	}
}

// end: chart

func words(months []Month, chosen string) string {
	for _, month := range months {
		if month.Name == chosen {
			return month.Words()
		}
	}
	return ""
}

func main() {
	err := nativane.NewApp("dev.nativane.Chart").Run(func(ui nativane.UI) error {
		months := nativane.NewState(ui, []Month{{"Jan", 40}, {"Feb", 65}, {"Mar", 82},
			{"Apr", 54}})
		chosen := nativane.NewState(ui, "Mar")

		// snippet: chart
		chart := canvas.New(ui, months, draw).
			ID("sales").
			BindValue(chosen).
			OnChange(chosen.Set).
			AccessibleLabel("Sold in a month").
			Width(268).
			Height(112)
		// end: chart

		halve := func() {
			months.Update(func(all []Month) []Month {
				halved := slices.Clone(all)
				for i := range halved {
					halved[i].Sold /= 2
				}
				return halved
			})
		}
		ui.Window().ID("main").Title("Sales").Child(
			ui.Column().Padding(16).Gap(12).Children(
				chart,
				ui.Label().ID("words").BindText(nativane.Combine(months, chosen, words)),
				ui.Button().ID("halve").Text("Halve").Primary(true).OnClick(halve),
			),
		)
		return nil
	})
	if err != nil {
		log.Fatal(err)
	}
}
