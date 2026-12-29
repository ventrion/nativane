package main

import (
	"cmp"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	nativane "github.com/ventrion/nativane/bindings/go"
)

type Packet struct {
	N     int
	Key   string
	Name  string
	Kind  string
	Seeds int
}

type sortCol int

const (
	sortByName sortCol = iota
	sortByKind
	sortBySeeds
)

func main() {
	app := nativane.NewApp("org.example.SeedBox")
	app.OnError(func(err *nativane.Error) {
		log.Print(err)
	})
	if err := app.Run(build); err != nil {
		log.Fatal(err)
	}
}

func isValidSeeds(s string) (int, bool) {
	if s == "" {
		return 0, false
	}
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return 0, false
		}
	}
	n, err := strconv.Atoi(s)
	if err != nil || n < 1 || n > 9999 {
		return 0, false
	}
	return n, true
}

func isValidCount(s string, max int) (int, bool) {
	if s == "" {
		return 0, false
	}
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return 0, false
		}
	}
	n, err := strconv.Atoi(s)
	if err != nil || n < 0 || n > max {
		return 0, false
	}
	return n, true
}

func compareNames(a, b string) int {
	if c := cmp.Compare(strings.ToLower(a), strings.ToLower(b)); c != 0 {
		return c
	}
	return cmp.Compare(a, b)
}

func germinationRate(kind string) int {
	switch kind {
	case "Vegetable":
		return 90
	case "Herb":
		return 80
	case "Flower":
		return 70
	default:
		return 0
	}
}

func build(ui nativane.UI) error {
	dirty := nativane.NewState(ui, false)
	title := nativane.Map(dirty, func(d bool) string {
		if d {
			return "Seed box *"
		}
		return "Seed box"
	})

	nextN := 1
	records := nativane.NewRecords(ui, []Packet{}, func(p Packet) string { return p.Key })
	allPackets := nativane.MapRecords(records, slices.Clone)
	selectedKeys := nativane.NewState(ui, []string{})

	// Sorting state
	curSortCol := sortByName
	curSortAsc := true

	colName := ui.TableColumn().ID("col-name").Text("Name").Grow(1).Sort(nativane.SortOrderAscending)
	colKind := ui.TableColumn().ID("col-kind").Text("Kind").Width(110)
	colSeeds := ui.TableColumn().ID("col-seeds").Text("Seeds").Width(80).TextAlign(nativane.TextAlignEnd)

	applySort := func() {
		records.SortFunc(func(a, b Packet) int {
			var c int
			switch curSortCol {
			case sortByName:
				c = compareNames(a.Name, b.Name)
			case sortByKind:
				c = cmp.Compare(strings.ToLower(a.Kind), strings.ToLower(b.Kind))
			case sortBySeeds:
				c = cmp.Compare(a.Seeds, b.Seeds)
			}
			if c != 0 {
				if !curSortAsc {
					return -c
				}
				return c
			}
			// Equal packets stand by name, A to Z.
			if nc := compareNames(a.Name, b.Name); nc != 0 {
				return nc
			}
			return cmp.Compare(a.N, b.N)
		})

		colName.Sort(nativane.SortOrderNone)
		colKind.Sort(nativane.SortOrderNone)
		colSeeds.Sort(nativane.SortOrderNone)
		order := nativane.SortOrderAscending
		if !curSortAsc {
			order = nativane.SortOrderDescending
		}
		switch curSortCol {
		case sortByName:
			colName.Sort(order)
		case sortByKind:
			colKind.Sort(order)
		case sortBySeeds:
			colSeeds.Sort(order)
		}
	}

	clickSort := func(col sortCol) {
		if curSortCol == col {
			curSortAsc = !curSortAsc
		} else {
			curSortCol = col
			curSortAsc = true
		}
		applySort()
	}
	colName.OnClick(func() { clickSort(sortByName) })
	colKind.OnClick(func() { clickSort(sortByKind) })
	colSeeds.OnClick(func() { clickSort(sortBySeeds) })

	table := ui.Table().
		ID("packets").
		AccessibleLabel("Packets").
		Grow(1).
		MinHeight(150).
		Children(colName, colKind, colSeeds).
		BindSelection(selectedKeys).
		OnChange(selectedKeys.Set)

	nativane.TableRecords(table, records, func(p Packet) []string {
		return []string{p.Name, p.Kind, fmt.Sprint(p.Seeds)}
	})

	// Form states
	draftName := nativane.NewState(ui, "")
	draftKind := nativane.NewState(ui, "Vegetable")
	draftSeeds := nativane.NewState(ui, "")

	canAdd := nativane.Combine(draftName, draftSeeds, func(n, s string) bool {
		if strings.TrimSpace(n) == "" || strings.Contains(n, ";") {
			return false
		}
		_, ok := isValidSeeds(s)
		return ok
	})

	nameInput := ui.TextInput().
		ID("name").
		AccessibleLabel("Name").
		Grow(1).
		BindValue(draftName).
		OnChange(draftName.Set)
	kindSelect := ui.Select().
		ID("kind").
		AccessibleLabel("Kind").
		Options("Vegetable", "Herb", "Flower").
		Grow(1).
		BindValue(draftKind).
		OnChange(draftKind.Set)
	seedsInput := ui.TextInput().
		ID("seeds").
		AccessibleLabel("Seeds").
		Grow(1).
		BindValue(draftSeeds).
		OnChange(draftSeeds.Set)

	doAdd := func() {
		if !canAdd.Get() {
			return
		}
		n := nextN
		nextN++
		seeds, _ := isValidSeeds(draftSeeds.Get())
		pkt := Packet{
			N:     n,
			Key:   fmt.Sprint(n),
			Name:  strings.TrimSpace(draftName.Get()),
			Kind:  draftKind.Get(),
			Seeds: seeds,
		}
		records.Put(pkt)
		applySort()
		draftName.Set("")
		draftSeeds.Set("")
		nameInput.Focus()
		dirty.Set(true)
	}
	nameInput.OnSubmit(doAdd)
	seedsInput.OnSubmit(doAdd)

	addBtn := ui.Button().
		ID("add").
		Text("Add").
		BindEnabled(canAdd).
		OnClick(doAdd)

	// Germination test
	isTesting := nativane.NewState(ui, false)
	progressVal := nativane.NewState(ui, 0.0)
	resultText := nativane.NewState(ui, "")
	testGen := 0

	hasSelection := nativane.Map(selectedKeys, func(keys []string) bool {
		if len(keys) == 0 {
			return false
		}
		_, ok := records.Get(keys[0])
		return ok
	})

	canTest := nativane.Combine(hasSelection, isTesting, func(sel, testing bool) bool {
		return sel && !testing
	})

	testBtn := ui.Button().
		ID("test").
		Text("Germination test").
		BindEnabled(canTest).
		OnClick(func() {
			keys := selectedKeys.Get()
			if len(keys) == 0 {
				return
			}
			pkt, ok := records.Get(keys[0])
			if !ok {
				return
			}
			testGen++
			myGen := testGen
			isTesting.Set(true)
			progressVal.Set(0)
			resultText.Set(fmt.Sprintf("Testing %s ...", pkt.Name))
			go func(name, kind string) {
				for i := 1; i <= 10; i++ {
					time.Sleep(200 * time.Millisecond)
					step := float64(i * 10)
					ok := ui.Post(func() {
						if testGen != myGen {
							return
						}
						progressVal.Set(step)
						if i == 10 {
							resultText.Set(fmt.Sprintf("%s: %d %% germinate", name, germinationRate(kind)))
							isTesting.Set(false)
						}
					})
					if !ok {
						return
					}
				}
			}(pkt.Name, pkt.Kind)
		})

	progressBar := ui.ProgressBar().
		ID("progress").
		AccessibleLabel("Germination progress").
		Maximum(100).
		Grow(1).
		BindValue(progressVal)

	resultLabel := ui.Label().
		ID("result").
		BindText(resultText)

	// Plan state
	planOrder := nativane.NewState(ui, []int{})
	planCounts := map[int]*nativane.State[int]{}
	planRows := map[int]nativane.Row{}
	planList := ui.Column().Gap(4).Align(nativane.AlignStretch)

	removeFromPlan := func(n int) {
		if row, ok := planRows[n]; ok {
			row.Destroy()
			delete(planRows, n)
		}
		delete(planCounts, n)
		planOrder.Update(func(order []int) []int {
			out := make([]int, 0, len(order))
			for _, id := range order {
				if id != n {
					out = append(out, id)
				}
			}
			return out
		})
	}

	addPlanRow := func(pkt Packet, initialCount int) {
		n := pkt.N
		countState := nativane.NewState(ui, initialCount)
		planCounts[n] = countState

		lblText := nativane.Map(countState, func(c int) string {
			return fmt.Sprintf("%s: %d", pkt.Name, c)
		})
		canLess := nativane.Map(countState, func(c int) bool {
			return c > 1
		})
		canMore := nativane.Map(countState, func(c int) bool {
			return c < pkt.Seeds
		})

		row := ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
			ui.Label().ID(fmt.Sprintf("plan-%d", n)).Grow(1).BindText(lblText),
			ui.Button().ID(fmt.Sprintf("less-%d", n)).Text("-").BindEnabled(canLess).OnClick(func() {
				countState.Update(func(c int) int { return c - 1 })
				dirty.Set(true)
			}),
			ui.Button().ID(fmt.Sprintf("more-%d", n)).Text("+").BindEnabled(canMore).OnClick(func() {
				countState.Update(func(c int) int { return c + 1 })
				dirty.Set(true)
			}),
			ui.Button().ID(fmt.Sprintf("drop-%d", n)).Text("Remove from plan").OnClick(func() {
				removeFromPlan(n)
				dirty.Set(true)
			}),
		)
		planRows[n] = row
		planList.Child(row)
		planOrder.Update(func(order []int) []int {
			return append(slices.Clone(order), n)
		})
	}

	canAddToPlan := nativane.Combine(selectedKeys, planOrder, func(keys []string, order []int) bool {
		if len(keys) == 0 {
			return false
		}
		pkt, ok := records.Get(keys[0])
		if !ok {
			return false
		}
		return !slices.Contains(order, pkt.N)
	})

	doAddToPlan := func() {
		keys := selectedKeys.Get()
		if len(keys) == 0 {
			return
		}
		pkt, ok := records.Get(keys[0])
		if !ok {
			return
		}
		if _, exists := planCounts[pkt.N]; exists {
			return
		}
		addPlanRow(pkt, 1)
		dirty.Set(true)
	}

	doRemovePacket := func() {
		keys := selectedKeys.Get()
		if len(keys) == 0 {
			return
		}
		pkt, ok := records.Get(keys[0])
		if !ok {
			return
		}
		records.Remove(pkt.Key)
		selectedKeys.Set([]string{})
		if _, inPlan := planCounts[pkt.N]; inPlan {
			removeFromPlan(pkt.N)
		}
		dirty.Set(true)
	}

	table.ContextMenu(ui.Menu().Children(
		ui.MenuItem().ID("ctx-plan").Text("Add to plan").BindEnabled(canAddToPlan).OnClick(doAddToPlan),
		ui.MenuItem().ID("ctx-remove").Text("Remove").BindEnabled(hasSelection).OnClick(doRemovePacket),
	))

	// Notes, Copy, Paste, Status
	notesState := nativane.NewState(ui, "")
	statusText := nativane.NewState(ui, "")

	hasPlan := nativane.Map(planOrder, func(order []int) bool {
		return len(order) > 0
	})

	notesArea := ui.TextArea().
		ID("notes").
		AccessibleLabel("Notes").
		Grow(1).
		BindValue(notesState).
		OnChange(func(v string) {
			notesState.Set(v)
			dirty.Set(true)
		})

	copyBtn := ui.Button().
		ID("copy").
		Text("Copy plan").
		BindEnabled(hasPlan).
		OnClick(func() {
			order := planOrder.Get()
			lines := make([]string, 0, len(order))
			for _, n := range order {
				pkt, ok := records.Get(fmt.Sprint(n))
				if !ok {
					continue
				}
				c := planCounts[n].Get()
				lines = append(lines, fmt.Sprintf("%s: %d", pkt.Name, c))
			}
			ui.CopyText(strings.Join(lines, "\n"))
			statusText.Set("Copied")
		})

	pasteBtn := ui.Button().
		ID("paste").
		Text("Paste into notes").
		OnClick(func() {
			ui.PasteText(func(text string) {
				if text == "" {
					return
				}
				cur := notesState.Get()
				if cur == "" {
					notesState.Set(text)
				} else {
					notesState.Set(cur + "\n" + text)
				}
				dirty.Set(true)
			})
		})

	// Window
	window := ui.Window().
		ID("main").
		BindTitle(title).
		Width(520).
		Height(560)

	askDiscard := func(onDiscard func()) {
		ui.Message().
			ID("discard").
			Title("Discard the changes?").
			Confirm("Discard").
			OnConfirm(onDiscard).
			Cancel("Cancel").
			Open(window)
	}

	clearAll := func() {
		records.Set(nil)
		selectedKeys.Set([]string{})
		planList.Clear()
		planCounts = map[int]*nativane.State[int]{}
		planRows = map[int]nativane.Row{}
		planOrder.Set([]int{})
		notesState.Set("")
		dirty.Set(false)
	}

	doNew := func() {
		if !dirty.Get() {
			clearAll()
			return
		}
		askDiscard(clearAll)
	}

	doSave := func() {
		ui.SaveDialog().
			ID("save-dialog").
			FileName("seeds.txt").
			OnConfirm(func(path string) {
				all := allPackets.Get()
				slices.SortFunc(all, func(a, b Packet) int {
					return cmp.Compare(a.N, b.N)
				})
				var b strings.Builder
				b.WriteString("seeds 1\n")
				for _, p := range all {
					planned := 0
					if cs, ok := planCounts[p.N]; ok {
						planned = cs.Get()
					}
					fmt.Fprintf(&b, "%s;%s;%d;%d\n", p.Name, p.Kind, p.Seeds, planned)
				}
				b.WriteByte('\n')
				b.WriteString(notesState.Get())

				if err := os.WriteFile(path, []byte(b.String()), 0644); err != nil {
					statusText.Set("Cannot save " + filepath.Base(path))
					return
				}
				dirty.Set(false)
				statusText.Set("Saved " + filepath.Base(path))
			}).
			Open(window)
	}

	parseAndLoad := func(path string) bool {
		data, err := os.ReadFile(path)
		if err != nil || !utf8.Valid(data) {
			return false
		}
		content := string(data)
		const header = "seeds 1\n"
		if !strings.HasPrefix(content, header) {
			return false
		}
		rest := content[len(header):]

		type parsedRow struct {
			name    string
			kind    string
			seeds   int
			planned int
		}
		var rows []parsedRow
		var notes string
		foundEmpty := false

		for {
			idx := strings.IndexByte(rest, '\n')
			if idx < 0 {
				// Reached end without empty line separator
				return false
			}
			line := rest[:idx]
			rest = rest[idx+1:]
			if line == "" {
				foundEmpty = true
				notes = rest
				break
			}
			parts := strings.Split(line, ";")
			if len(parts) != 4 {
				return false
			}
			name := strings.TrimSpace(parts[0])
			if name == "" {
				return false
			}
			kind := parts[1]
			if kind != "Vegetable" && kind != "Herb" && kind != "Flower" {
				return false
			}
			seeds, ok := isValidSeeds(parts[2])
			if !ok {
				return false
			}
			planned, ok := isValidCount(parts[3], seeds)
			if !ok {
				return false
			}
			rows = append(rows, parsedRow{
				name:    name,
				kind:    kind,
				seeds:   seeds,
				planned: planned,
			})
		}

		if !foundEmpty {
			return false
		}

		clearAll()
		newPackets := make([]Packet, 0, len(rows))
		for _, r := range rows {
			n := nextN
			nextN++
			pkt := Packet{
				N:     n,
				Key:   fmt.Sprint(n),
				Name:  r.name,
				Kind:  r.kind,
				Seeds: r.seeds,
			}
			newPackets = append(newPackets, pkt)
			if r.planned > 0 {
				addPlanRow(pkt, r.planned)
			}
		}
		records.Set(newPackets)
		applySort()
		notesState.Set(notes)
		dirty.Set(false)
		return true
	}

	showOpenDialog := func() {
		ui.OpenDialog().
			ID("open-dialog").
			OnConfirm(func(paths []string) {
				if len(paths) == 0 {
					return
				}
				path := paths[0]
				if !parseAndLoad(path) {
					statusText.Set("Cannot open " + filepath.Base(path))
					return
				}
				statusText.Set("Opened " + filepath.Base(path))
			}).
			Open(window)
	}

	doOpen := func() {
		if !dirty.Get() {
			showOpenDialog()
			return
		}
		askDiscard(showOpenDialog)
	}

	window.OnCloseRequested(func() {
		if !dirty.Get() {
			window.Close()
			return
		}
		askDiscard(window.Close)
	})

	// Menus
	window.Child(ui.Menu().Text("File").Children(
		ui.MenuItem().ID("new").Text("New").Shortcut("Ctrl+N").OnClick(doNew),
		ui.MenuItem().ID("open").Text("Open…").Shortcut("Ctrl+O").OnClick(doOpen),
		ui.MenuItem().ID("save").Text("Save as…").Shortcut("Ctrl+S").OnClick(doSave),
		ui.Separator(),
		ui.MenuItem().ID("quit").Role(nativane.MenuRoleQuit),
	))
	window.Child(ui.Menu().Text("Packet").Children(
		ui.MenuItem().ID("menu-plan").Text("Add to plan").Shortcut("Ctrl+P").BindEnabled(canAddToPlan).OnClick(doAddToPlan),
		ui.MenuItem().ID("menu-remove").Text("Remove").Shortcut("Delete").BindEnabled(hasSelection).OnClick(doRemovePacket),
	))

	// Pages
	packetsPage := ui.Column().Padding(12).Gap(10).Align(nativane.AlignStretch).Children(
		table,
		ui.Grid().Columns(2).Gap(8).Align(nativane.AlignCenter).Children(
			ui.Label().Text("Name"),
			nameInput,
			ui.Label().Text("Kind"),
			kindSelect,
			ui.Label().Text("Seeds"),
			seedsInput,
		),
		ui.Row().Justify(nativane.JustifyEnd).Children(addBtn),
		ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
			testBtn,
			progressBar,
		),
		resultLabel,
	)

	planPage := ui.Column().Padding(12).Gap(10).Align(nativane.AlignStretch).Children(
		ui.ScrollView().Grow(1).MinHeight(80).Child(planList),
		notesArea,
		ui.Row().Gap(8).Children(copyBtn, pasteBtn),
	)

	tabs := ui.Tabs().ID("tabs").Grow(1).Children(
		ui.Tab().Text("Packets").Child(packetsPage),
		ui.Tab().Text("Plan").Child(planPage),
	)

	window.Child(
		ui.Column().Padding(12).Gap(8).Align(nativane.AlignStretch).Children(
			tabs,
			ui.Label().ID("status").BindText(statusText),
		),
	)

	return nil
}
