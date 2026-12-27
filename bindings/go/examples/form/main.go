// A form: the state follows what the user enters, and the interface follows the
// state.
package main

import (
	"log"
	"strings"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	if err := nativane.NewApp("dev.nativane.Form").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	name := nativane.NewState(ui, "")
	accepted := nativane.NewState(ui, false)
	result := nativane.NewState(ui, "")

	// Enter in the text field does the same as the button.
	submit := func() {
		if isComplete(name.Get(), accepted.Get()) {
			result.Set("Welcome, " + strings.TrimSpace(name.Get()) + "!")
		}
	}

	ui.Window().ID("main").Title("Sign up").Width(320).Child(
		ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
			nameField(ui, name).OnSubmit(submit),
			terms(ui, accepted),
			ui.Button().
				ID("submit").
				Text("Sign up").
				AlignSelf(nativane.AlignSelfEnd).
				BindEnabled(nativane.Combine(name, accepted, isComplete)).
				OnClick(submit),
			ui.Label().ID("result").BindText(result),
		),
	)
	return nil
}

func isComplete(name string, accepted bool) bool {
	return strings.TrimSpace(name) != "" && accepted
}

func nameField(ui nativane.UI, name *nativane.State[string]) nativane.TextInput {
	return ui.TextInput().
		ID("name").
		AccessibleLabel("Name").
		Placeholder("Your name").
		BindValue(name).
		OnChange(name.Set).
		Focus()
}

func terms(ui nativane.UI, accepted *nativane.State[bool]) nativane.Child {
	return ui.Checkbox().
		ID("terms").
		Text("I accept the terms").
		BindChecked(accepted).
		OnChange(accepted.Set)
}
