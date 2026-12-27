package main

import (
	"fmt"
	"log"
	"slices"
	"strconv"
	"strings"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// expense is one row of the list. Amounts are in cents.
type expense struct {
	number int
	what   string
	cents  int64
	shared bool
}

// undoEntry remembers where a deleted expense stood.
type undoEntry struct {
	index int
	item  expense
}

// fxState is the exchange rate. rate is in hundredths of a dollar per unit,
// 0 while there is none.
type fxState struct {
	fetching bool
	rate     int64
}

func main() {
	if err := nativane.NewApp("dev.example.TripExpenses").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	expenses := nativane.NewState(ui, []expense{})
	undos := nativane.NewState(ui, []undoEntry{})
	people := nativane.NewState(ui, 2)
	whatDraft := nativane.NewState(ui, "")
	amountDraft := nativane.NewState(ui, "")
	warning := nativane.NewState(ui, false)
	fx := nativane.NewState(ui, fxState{})

	nextNumber := 0
	rows := map[int]nativane.Row{}

	list := ui.Column().ID("list").Gap(4).Align(nativane.AlignStretch)

	canAdd := func(what, amount string) bool {
		_, ok := parseCents(amount)
		return strings.TrimSpace(what) != "" && ok
	}
	canAddSignal := nativane.Combine(whatDraft, amountDraft, canAdd)
	hasUndo := nativane.Map(undos, func(u []undoEntry) bool { return len(u) > 0 })
	notFetching := nativane.Map(fx, func(f fxState) bool { return !f.fetching })
	canFewer := nativane.Map(people, func(p int) bool { return p > 1 })
	canMore := nativane.Map(people, func(p int) bool { return p < 9 })

	totalText := nativane.Map(expenses, func(es []expense) string {
		return "Total: " + formatCents(sumCents(es, false))
	})
	eachText := nativane.Combine(expenses, people, func(es []expense, p int) string {
		return "Each pays: " + formatCents(roundedShare(sumCents(es, true), int64(p)))
	})
	peopleText := nativane.Map(people, func(p int) string { return fmt.Sprint("People: ", p) })
	warningText := nativane.Map(expenses, func(es []expense) string {
		if len(es) == 1 {
			return "Close again to discard 1 expense"
		}
		return fmt.Sprint("Close again to discard ", len(es), " expenses")
	})
	dollarsText := nativane.Combine(expenses, fx, func(es []expense, f fxState) string {
		if f.fetching {
			return "Fetching the rate ..."
		}
		if f.rate == 0 {
			return ""
		}
		// Round half a cent up: (t * rate + 50) / 100 with t in cents.
		usd := (sumCents(es, false)*f.rate + 50) / 100
		return formatCents(usd) + " USD"
	})

	var makeRow func(item expense) nativane.Row

	setShared := func(number int, shared bool) {
		expenses.Update(func(es []expense) []expense {
			es = slices.Clone(es)
			for i := range es {
				if es[i].number == number {
					es[i].shared = shared
				}
			}
			return es
		})
	}

	remove := func(number int) {
		es := expenses.Get()
		index := slices.IndexFunc(es, func(e expense) bool { return e.number == number })
		if index < 0 {
			return
		}
		item := es[index]
		expenses.Set(slices.Delete(slices.Clone(es), index, index+1))
		undos.Update(func(u []undoEntry) []undoEntry {
			return append(slices.Clone(u), undoEntry{index: index, item: item})
		})
		rows[number].Destroy()
		delete(rows, number)
		warning.Set(false)
	}

	makeRow = func(item expense) nativane.Row {
		n := item.number
		node := ui.Row().ID(fmt.Sprint("row-", n)).Gap(8).Align(nativane.AlignCenter)
		text := ui.Label().ID(fmt.Sprint("text-", n)).Grow(1).
			Text(item.what + ": " + formatCents(item.cents))
		shared := ui.Checkbox().ID(fmt.Sprint("shared-", n)).Text("Shared").
			Checked(item.shared).
			OnChange(func(v bool) { setShared(n, v) })
		del := ui.Button().ID(fmt.Sprint("delete-", n)).Text("Delete").
			OnClick(func() { remove(n) })
		return node.Children(text, shared, del)
	}

	whatInput := ui.TextInput().
		ID("what").
		AccessibleLabel("What was paid").
		Placeholder("What was paid").
		Grow(1).
		BindValue(whatDraft).
		OnChange(whatDraft.Set).
		Focus()

	add := func() {
		if !canAdd(whatDraft.Get(), amountDraft.Get()) {
			return
		}
		cents, _ := parseCents(amountDraft.Get())
		nextNumber++
		item := expense{
			number: nextNumber,
			what:   strings.TrimSpace(whatDraft.Get()),
			cents:  cents,
			shared: true,
		}
		expenses.Update(func(es []expense) []expense {
			return append(slices.Clone(es), item)
		})
		row := makeRow(item)
		rows[item.number] = row
		list.Child(row)
		whatDraft.Set("")
		amountDraft.Set("")
		warning.Set(false)
		whatInput.Focus()
	}

	undo := func() {
		u := undos.Get()
		if len(u) == 0 {
			return
		}
		top := u[len(u)-1]
		undos.Set(slices.Clone(u[:len(u)-1]))
		es := expenses.Get()
		index := min(top.index, len(es))
		expenses.Set(slices.Insert(slices.Clone(es), index, top.item))
		row := makeRow(top.item)
		rows[top.item.number] = row
		list.Insert(index, row)
		warning.Set(false)
	}

	fetchRate := func() {
		fx.Set(fxState{fetching: true})
		go func() {
			time.Sleep(2 * time.Second)
			ui.Post(func() { fx.Set(fxState{rate: 110}) })
		}()
	}

	amountInput := ui.TextInput().
		ID("amount").
		AccessibleLabel("Amount").
		Placeholder("Amount").
		Width(120).
		BindValue(amountDraft).
		OnChange(amountDraft.Set).
		OnSubmit(add)
	addButton := ui.Button().ID("add").Text("Add").BindEnabled(canAddSignal).OnClick(add)

	total := ui.Label().ID("total").Grow(1).BindText(totalText)
	undoButton := ui.Button().ID("undo").Text("Undo delete").BindEnabled(hasUndo).OnClick(undo)

	fewer := ui.Button().ID("fewer").Text("Fewer").BindEnabled(canFewer).
		OnClick(func() { people.Update(func(p int) int { return p - 1 }) })
	peopleLabel := ui.Label().ID("people").BindText(peopleText)
	more := ui.Button().ID("more").Text("More").BindEnabled(canMore).
		OnClick(func() { people.Update(func(p int) int { return p + 1 }) })

	each := ui.Label().ID("each").Grow(1).BindText(eachText)
	convert := ui.Button().ID("convert").Text("In dollars").BindEnabled(notFetching).
		OnClick(fetchRate)
	dollars := ui.Label().ID("dollars").BindText(dollarsText)

	warn := ui.Label().ID("warning").Grow(1).BindText(warningText).BindVisible(warning)
	quit := ui.Button().ID("quit").Text("Quit").OnClick(ui.Quit)

	window := ui.Window().ID("main").Title("Trip expenses").Width(520)
	window.OnCloseRequested(func() {
		if len(expenses.Get()) == 0 || warning.Get() {
			window.Close()
			return
		}
		warning.Set(true)
	})
	window.Child(ui.Column().Padding(16).Gap(10).Align(nativane.AlignStretch).Children(
		ui.Row().Gap(8).Align(nativane.AlignCenter).Children(whatInput, amountInput, addButton),
		list,
		ui.Row().Gap(8).Align(nativane.AlignCenter).Children(total, undoButton),
		ui.Row().Gap(8).Align(nativane.AlignCenter).Justify(nativane.JustifyCenter).
			Children(fewer, peopleLabel, more),
		ui.Row().Gap(8).Align(nativane.AlignCenter).Children(each, convert, dollars),
		ui.Row().Gap(8).Align(nativane.AlignCenter).Children(warn, quit),
	))
	return nil
}

// parseCents reads an amount such as "12", "12.5" or "0.01" into cents. It
// accepts only a plain number with at most two decimals that is greater than 0.
func parseCents(text string) (int64, bool) {
	whole, fraction, hasPoint := strings.Cut(text, ".")
	if !allDigits(whole) {
		return 0, false
	}
	var cents int64
	if hasPoint {
		if len(fraction) < 1 || len(fraction) > 2 || !allDigits(fraction) {
			return 0, false
		}
		if len(fraction) == 1 {
			fraction += "0"
		}
		value, err := strconv.ParseInt(fraction, 10, 64)
		if err != nil {
			return 0, false
		}
		cents = value
	}
	units, err := strconv.ParseInt(whole, 10, 64)
	if err != nil || units > 1_000_000_000_000 {
		return 0, false
	}
	cents += units * 100
	if cents <= 0 {
		return 0, false
	}
	return cents, true
}

func allDigits(text string) bool {
	if text == "" {
		return false
	}
	for _, c := range text {
		if c < '0' || c > '9' {
			return false
		}
	}
	return true
}

// formatCents writes cents as dollars with two decimals.
func formatCents(cents int64) string {
	return fmt.Sprintf("%d.%02d", cents/100, cents%100)
}

// sumCents adds the expenses, or only the shared ones.
func sumCents(es []expense, sharedOnly bool) int64 {
	var sum int64
	for _, e := range es {
		if sharedOnly && !e.shared {
			continue
		}
		sum += e.cents
	}
	return sum
}

// roundedShare divides sum by people, rounding half a cent up.
func roundedShare(sum, people int64) int64 {
	return (2*sum + people) / (2 * people)
}
