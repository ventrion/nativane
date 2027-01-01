// A rating with stars.
package main

import (
	"fmt"
	"log"
	"math"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
	canvas "github.com/ventrion/nativane/extensions/canvas/go"
)

func corner(star, n int) canvas.Point {
	angle := float64(n*36-90) * math.Pi / 180
	radius := 10.5
	if n%2 == 1 {
		radius = 4.8
	}
	return canvas.Point{X: float64(28*star+12) + radius*math.Cos(angle),
		Y: 12.6 + radius*math.Sin(angle)}
}

func inWords(stars int) string {
	if stars == 1 {
		return "1 star"
	}
	return fmt.Sprintf("%d stars", stars)
}

func draw(pen *canvas.Pen, rating int) {
	filled := pen.Glide("filled", float64(rating), 0.2)
	for star := range 5 {
		frame := canvas.Rect{X: float64(28 * star), Width: 28, Height: 26}
		pen.Part(strconv.Itoa(star+1), inWords(star+1), frame)
		points := make([]canvas.Point, 10)
		for n := range points {
			points[n] = corner(star, n)
		}
		full := min(max(filled-float64(star), 0), 1)
		pen.Fill(canvas.Accent.Opacity(full)).Polygon(points)
		pen.Stroke(canvas.Accent, 1.5).Polygon(points)
	}
}

func main() {
	err := nativane.NewApp("dev.nativane.Stars").Run(func(ui nativane.UI) error {
		rating := nativane.NewState(ui, 3)
		isOpen := nativane.NewState(ui, true)
		stars := canvas.New(ui, rating, draw).
			ID("rating").
			BindValue(nativane.Map(rating, strconv.Itoa)).
			OnChange(func(key string) {
				// No star is chosen where the key is no number.
				chosen, _ := strconv.Atoi(key)
				rating.Set(chosen)
			}).
			AccessibleLabel("Rating").
			BindEnabled(isOpen).
			Width(140).
			Height(26)

		ui.Window().ID("main").Title("Stars").Width(240).Child(
			ui.Column().Padding(16).Gap(12).Children(
				stars,
				ui.Label().ID("words").BindText(nativane.Map(rating, inWords)),
				ui.Button().ID("none").Text("None").OnClick(func() { rating.Set(0) }),
				ui.Checkbox().ID("open").Text("Open").BindChecked(isOpen).OnChange(isOpen.Set),
			),
		)
		return nil
	})
	if err != nil {
		log.Fatal(err)
	}
}
