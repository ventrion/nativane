// Package wrong does not compile. Each line that ends with `wrong` is an error,
// and no other one, as a test checks.
package wrong

import (
	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/internal/extensiontest"
)

type child struct{}

func (child) Handle() uint64 { return 0 }

func mistakes(ui nativane.UI) error {
	count := nativane.NewState(ui, 0)
	name := nativane.NewState(ui, "")
	number := 3
	label := ui.Label().Text("a").BindText(name).Width(3).Width(3.5).Width(nativane.Auto)

	// Names.
	ui.Gauge()                   // wrong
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

	ui.PasteText(count.Set) // wrong
	ui.CopyText(number)     // wrong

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
	ui.Window().ContextMenu(ui.Menu()) // wrong
	label.ContextMenu(label)           // wrong
	label.Names(ui.Window())           // wrong
	label.Names("city")                // wrong

	// Values.
	label.Text(1)                          // wrong
	label.Text(name)                       // wrong
	label.Visible(1)                       // wrong
	label.Visible("false")                 // wrong
	label.Width("3")                       // wrong
	label.Width(number)                    // wrong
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

	// Follow.
	host := ui.NativeHost()
	nativane.Follow(host, count, func(n int) {}).Grow(1)
	nativane.Follow(host, count, func(text string) {})         // wrong
	nativane.Follow(host, count, func(n int) int { return n }) // wrong
	nativane.Follow(host, 5, func(n int) {})                   // wrong
	nativane.Follow(ui.Label(), count, func(n int) {})         // wrong

	// Records.
	words := nativane.NewRecords(ui, []string{"a"}, func(word string) string { return word })
	nativane.NewRecords(ui, []int{1}, func(n int) int { return n })             // wrong
	nativane.NewRecords(ui, []int{1}, func(word string) string { return word }) // wrong
	words.Selected(nativane.NewState(ui, []string{"a"}))
	words.Selected(nativane.NewState(ui, "a"))                                           // wrong
	words.Selected([]string{"a"})                                                        // wrong
	words.Put(1)                                                                         // wrong
	words.Get(1)                                                                         // wrong
	words.Update("a", func(word string) string { return word })                          // wrong
	words.SortFunc(func(a, b string) bool { return a < b })                              // wrong
	label.BindText(words)                                                                // wrong
	nativane.Map(words, func(words []string) int { return len(words) })                  // wrong
	nativane.TableRecords(ui.Table(), words, func(word string) string { return word })   // wrong
	nativane.TableRecords(ui.Table(), words, func(n int) []string { return nil })        // wrong
	nativane.TableRecords(ui.Column(), words, func(word string) []string { return nil }) // wrong
	ui.Table().ScrollTo(1)                                                               // wrong

	// The rows of a List.
	row := func(word nativane.Signal[string]) nativane.Child { return ui.Label().BindText(word) }
	nativane.ListRecords(ui.List(), words, row).ScrollTo("a")
	nativane.ListRecords(ui.Table(), words, row)                                            // wrong
	nativane.ListRecords(ui.List(), words, func(word string) nativane.Child { return nil }) // wrong
	nativane.ListRecords(ui.List(), words, func(nativane.Signal[int]) nativane.Child {      // wrong
		return nil
	})
	nativane.ListRecords(ui.List(), words, func(nativane.Signal[string]) {})               // wrong
	nativane.ListRecords(ui.List(), words, func(nativane.Signal[string]) nativane.Window { // wrong
		return ui.Window()
	})
	nativane.ListRecords(ui.List(), []string{"a"}, row) // wrong
	ui.List().ScrollTo(1)                               // wrong
	return nil
}

// The handle of an extension has what every host has, and returns itself.
func extensions(ui nativane.UI) {
	name := nativane.NewState(ui, "")
	stepper := extensiontest.NewStepper(ui)
	stepper.Width(1).Focus().Amount(2).Reset().Visible(true).OnChange(func(float64) {})
	stepper.Amount("1")                      // wrong
	stepper.BindAmount(name)                 // wrong
	stepper.OnChange(func(int) {})           // wrong
	stepper.Width(1).Content(nil)            // wrong
	stepper.KindName("a")                    // wrong
	nativane.Follow(ui.Label(), name, print) // wrong
}

func build() {
	_ = nativane.NewApp("a.b").Run(func(ui nativane.UI) {}) // wrong
	nativane.NewApp("a.b").OnError(func(err error) {})      // wrong
	_ = nativane.NewApp("a.b").Run(mistakes)
}
