// The program of the guide "A control of your own": a rating with stars that the
// application draws itself. The control is in C, in a file for each platform.
package main

import (
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	if err := nativane.NewApp("dev.nativane.GuideOwnControl").Run(build); err != nil {
		log.Fatal(err)
	}
}

// inWords is what a number of stars is called.
func inWords(stars int) string {
	switch stars {
	case 0:
		return "No stars"
	case 1:
		return "1 star"
	}
	return fmt.Sprint(stars, " stars")
}

func build(ui nativane.UI) error {
	// snippet: rating
	rating := nativane.NewState(ui, 3)
	// The control has changed by itself when it calls this.
	stars := NewStars("Rating", rating.Set)
	// end: rating

	// snippet: host
	isLocked := nativane.NewState(ui, false)
	host := ui.NativeHost().
		ID("stars").
		BindEnabled(nativane.Map(isLocked, func(isLocked bool) bool { return !isLocked }))
	content(host, stars)
	// Every change gets to the control through these, wherever it comes from.
	nativane.Follow(host, rating, stars.Show)
	nativane.Follow(host, isLocked, func(isLocked bool) { stars.Enable(!isLocked) })
	// end: host

	// snippet: agent
	// What the user can do with the mouse and the keys, an agent does with these.
	choose := func(text string) {
		if value, err := strconv.Atoi(text); err == nil && value >= 0 && value <= 5 {
			rating.Set(value)
		}
	}
	parts := func() []nativane.Part {
		all := make([]nativane.Part, 5)
		for i := range all {
			frame := nativane.Rect{X: float64(i) * 28, Width: 24, Height: 24}
			all[i] = nativane.Part{Name: strconv.Itoa(i + 1), Text: inWords(i + 1), Frame: frame}
		}
		return all
	}
	host.KindName("Rating").
		BindValue(nativane.Map(rating, strconv.Itoa)).
		OnSetValue(choose).
		Parts(parts).
		OnClickPart(choose)
	// end: agent

	lock := ui.Checkbox().ID("locked").Text("Keep this rating").
		BindChecked(isLocked).
		OnChange(isLocked.Set)
	ui.Window().ID("main").Title("Rate a film").Width(320).Child(ui.Column().
		Padding(16).
		Gap(12).
		Child(ui.Label().Text("Metropolis (1927)")).
		Child(ui.Row().Gap(12).Align(nativane.AlignCenter).
			Child(host).
			Child(ui.Label().ID("rating").BindText(nativane.Map(rating, inWords)))).
		Child(lock).
		Child(ui.Button().ID("clear").Text("Clear").OnClick(func() { rating.Set(0) })))
	return nil
}
