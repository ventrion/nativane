// Package wrong does not compile. Each line that ends with `wrong` is an error,
// and no other one, as a test checks.
package wrong

import nativane "github.com/ventrion/nativane/bindings/go"

type child struct{}

func (child) Handle() uint64 { return 0 }

func mistakes(ui nativane.UI) error {
	count := nativane.NewState(ui, 0)
	name := nativane.NewState(ui, "")
	words := 3
	label := ui.Label().Text("a").BindText(name).Width(3).Width(3.5).Width(nativane.Auto)

	// Names.
	ui.Slider()                  // wrong
	label.Caption("a")           // wrong
	label.Gap(1)                 // wrong
	ui.Window().Width(1).Grow(1) // wrong
	_ = nativane.AlignLeft       // wrong

	// Events.
	label.OnClick(func() {})                         // wrong
	ui.Button().OnClick(func(string) {})             // wrong
	ui.Button().OnClick(func() bool { return true }) // wrong
	ui.TextInput().OnChange(func(bool) {})           // wrong
	ui.Checkbox().OnChange(name.Set)                 // wrong

	// Children.
	label.Child(ui.Label())            // wrong
	ui.Column().Child(ui.Window())     // wrong
	ui.Column().Child(child{})         // wrong
	ui.Column().Child("a")             // wrong
	ui.Window().Children(label, label) // wrong
	ui.Window().Detach()               // wrong
	label.Focus()                      // wrong
	label.Close()                      // wrong
	ui.Window().ScrollIntoView()       // wrong

	// Values.
	label.Text(1)                          // wrong
	label.Text(name)                       // wrong
	label.Visible(1)                       // wrong
	label.Visible("false")                 // wrong
	label.Width("3")                       // wrong
	label.Width(words)                     // wrong
	ui.Column().Gap(nativane.Auto)         // wrong
	ui.Select().Options([]string{"A4"})    // wrong
	ui.Select().Options("A4", 5)           // wrong
	ui.Column().Padding(1, 2)              // wrong
	ui.Column().Align("center")            // wrong
	ui.Column().Align(nativane.JustifyEnd) // wrong
	label.AlignSelf(nativane.AlignEnd)     // wrong

	// Signals.
	label.BindText(count)                                          // wrong
	label.BindText("a")                                            // wrong
	label.BindVisible(name)                                        // wrong
	ui.Column().BindGap(count)                                     // wrong
	count.Set("a")                                                 // wrong
	count.Update(func(n *int) { *n++ })                            // wrong
	nativane.Map(count, func(text string) string { return text })  // wrong
	nativane.Combine(count, name, func(a, b int) int { return a }) // wrong
	nativane.Map(count, func(n int) int { return n }).Set(1)       // wrong
	return nil
}

func build() {
	_ = nativane.NewApp("a.b").Run(func(ui nativane.UI) {}) // wrong
	nativane.NewApp("a.b").OnError(func(err error) {})      // wrong
	_ = nativane.NewApp("a.b").Run(mistakes)
}
