// The page of the example, which knows nothing of where it is shown.
package main

import nativane "github.com/ventrion/nativane/bindings/go"

// snippet: page
func appearance(ui nativane.UI) nativane.Window {
	name := nativane.NewState(ui, "Default")
	saved := nativane.NewState(ui, "Not saved yet")
	return ui.Window().ID("main").Title("Appearance").Child(
		ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
			ui.Label().Text("Name of the profile"),
			ui.TextInput().ID("name").AccessibleLabel("Name of the profile").
				BindValue(name).OnChange(name.Set),
			ui.Checkbox().ID("compact").Text("Compact lists"),
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Button().ID("save").Text("Save").Primary(true).OnClick(func() {
					saved.Set("Saved as " + name.Get())
				}),
				ui.Label().ID("saved").BindText(saved),
			),
		),
	)
}

// end: page
