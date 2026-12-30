// The program of the guide "A form": signing up for a course.
package main

import (
	"log"
	"strings"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// snippet: main
func main() {
	if err := nativane.NewApp("dev.nativane.GuideForm").Run(build); err != nil {
		log.Fatal(err)
	}
}

// end: main

func build(ui nativane.UI) error {
	// snippet: state
	name := nativane.NewState(ui, "")
	email := nativane.NewState(ui, "")
	course := nativane.NewState(ui, "")
	// Whether the button was pressed. Before that, nothing is missing yet.
	isSent := nativane.NewState(ui, false)
	result := nativane.NewState(ui, "")
	// end: state

	// snippet: window
	form := ui.Grid().Columns(2).Gap(8).Align(nativane.AlignCenter)
	column := ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch)
	window := ui.Window().ID("main").Title("Sign up").Width(360)
	window.Child(column.Child(form))
	// end: window

	// snippet: fields
	nameField := textField(ui, "name", "Name", name).Focus()
	emailField := textField(ui, "email", "Email", email)
	courseField := ui.Select().
		ID("course").
		AccessibleLabel("Course").
		Options("Cooking", "Drawing", "Gardening").
		Grow(1).
		BindValue(course).
		OnChange(course.Set)
	// end: fields

	// snippet: missing
	noName := nativane.Combine(isSent, name, func(sent bool, name string) bool {
		return sent && strings.TrimSpace(name) == ""
	})
	noEmail := nativane.Combine(isSent, email, func(sent bool, email string) bool {
		return sent && !strings.Contains(email, "@")
	})
	noCourse := nativane.Combine(isSent, course, func(sent bool, course string) bool {
		return sent && course == ""
	})

	addRow(ui, form, "Name", nameField)
	nameField.BindAccessibleDescription(
		addHint(ui, form, "name-hint", "Enter your name.", noName))
	addRow(ui, form, "Email", emailField)
	emailField.BindAccessibleDescription(
		addHint(ui, form, "email-hint", "Enter an email address.", noEmail))
	addRow(ui, form, "Course", courseField)
	courseField.BindAccessibleDescription(
		addHint(ui, form, "course-hint", "Choose a course.", noCourse))
	// end: missing

	// snippet: send
	send := func() {
		isSent.Set(true)
		result.Set("")
		switch {
		case strings.TrimSpace(name.Get()) == "":
			nameField.Focus()
		case !strings.Contains(email.Get(), "@"):
			emailField.Focus()
		case course.Get() == "":
			courseField.Focus()
		default:
			result.Set("Thank you, " + strings.TrimSpace(name.Get()) +
				". Your course: " + course.Get() + ".")
		}
	}
	button := ui.Button().
		ID("send").
		Text("Sign up").
		Primary(true).
		AlignSelf(nativane.AlignSelfEnd).
		OnClick(send)
	column.Child(button).Child(ui.Label().ID("result").BindText(result))
	// end: send
	return nil
}

// snippet: rows

// addRow adds a label and its field: one row of the grid.
func addRow(ui nativane.UI, form nativane.Grid, label string, field nativane.Child) {
	form.Child(ui.Label().Text(label)).Child(field)
}

// addHint adds a row below a field that says what is missing there. It returns
// what a screen reader is to read with the field: the same line, while it is
// shown.
func addHint(ui nativane.UI, form nativane.Grid, id, text string,
	isMissing nativane.Signal[bool]) nativane.Signal[string] {
	hint := ui.Label().ID(id).Text(text).ColumnSpan(2)
	form.Child(hint.BindVisible(isMissing))
	return nativane.Map(isMissing, func(missing bool) string {
		if missing {
			return text
		}
		return ""
	})
}

// end: rows

// snippet: text-field
func textField(ui nativane.UI, id, label string, value *nativane.State[string]) nativane.TextInput {
	return ui.TextInput().
		ID(id).
		AccessibleLabel(label).
		Grow(1).
		BindValue(value).
		OnChange(value.Set)
}

// end: text-field
