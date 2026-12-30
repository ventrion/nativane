// The program of the guide "Show 3D": a crystal that the graphics card draws, and nodes that
// turn and paint it. What draws it is in C, in a file for each platform.
package main

import (
	"fmt"
	"log"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	if err := nativane.NewApp("dev.nativane.Guide3d").Run(build); err != nil {
		log.Fatal(err)
	}
}

var colors = map[string][3]float32{
	"Amber": {1.0, 0.62, 0.16},
	"Sea":   {0.13, 0.62, 0.8},
	"Rose":  {0.9, 0.3, 0.45},
}

func build(ui nativane.UI) error {
	// snippet: angle
	angle := nativane.NewState(ui, 20.0)
	// The user has turned it, or it has turned by itself.
	solid := NewSolid("Crystal", angle.Set)
	// end: angle

	// snippet: host
	turns := nativane.NewState(ui, false)
	color := nativane.NewState(ui, "Amber")
	host := ui.NativeHost().ID("solid").MinWidth(240).MinHeight(240).Grow(1)
	content(host, solid)
	nativane.Follow(host, angle, solid.Show)
	nativane.Follow(host, color, func(name string) { solid.Paint(colors[name]) })
	nativane.Follow(host, turns, solid.Turn)
	// end: host

	inWords := func(degrees float64) string { return fmt.Sprintf("Turned by %.0f°", degrees) }
	controls := ui.Column().Gap(12).Width(180).
		Child(ui.Label().ID("degrees").BindText(nativane.Map(angle, inWords))).
		Child(ui.Slider().ID("angle").AccessibleLabel("Angle").
			Maximum(360).
			BindValue(angle).
			OnChange(angle.Set)).
		Child(ui.Checkbox().ID("turns").Text("Turn by itself").
			BindChecked(turns).
			OnChange(turns.Set)).
		Child(ui.Select().ID("color").AccessibleLabel("Color").
			Options("Amber", "Sea", "Rose").
			BindValue(color).
			OnChange(color.Set))
	ui.Window().ID("main").Title("A crystal").Child(ui.Row().
		Padding(16).
		Gap(16).
		Align(nativane.AlignStretch).
		Child(host).
		Child(controls))
	return nil
}
