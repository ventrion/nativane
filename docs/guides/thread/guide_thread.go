// The program of the guide "Work that takes long": it sends off 100 parcels.
package main

import (
	"context"
	"log"
	"sync"
	"time"

	nativane "github.com/ventrion/nativane/bindings/go"
)

const parcels = 100

// snippet: report
// progress is what the goroutine may change, by posting to the goroutine of the
// application.
type progress struct {
	sent      *nativane.State[float64]
	status    *nativane.State[string]
	isRunning *nativane.State[bool]
}

// end: report

// snippet: work
// work runs in a goroutine of its own. It touches no node and no state itself:
// it posts.
func work(ctx context.Context, ui nativane.UI, isBroken bool, report progress) {
	end := "All parcels are sent"
loop:
	for parcel := 1; parcel <= parcels; parcel++ {
		// Stands for the real work. Cancelling the context ends the wait at once.
		select {
		case <-ctx.Done():
			end = "Cancelled"
			break loop
		case <-time.After(50 * time.Millisecond):
		}
		if isBroken && parcel == 30 {
			end = "Failed: parcel 30 has no address"
			break
		}
		// False once the application has ended.
		if !ui.Post(func() { report.sent.Set(float64(parcel)) }) {
			return
		}
	}
	ui.Post(func() {
		report.isRunning.Set(false)
		report.status.Set(end)
	})
}

// end: work

func main() {
	// snippet: main
	// Cancelled when the window is closed, and with it each context made of it.
	all, stop := context.WithCancel(context.Background())
	var working sync.WaitGroup
	err := nativane.NewApp("dev.nativane.GuideThread").Run(func(ui nativane.UI) error {
		build(all, ui, &working)
		return nil
	})
	stop()
	working.Wait()
	if err != nil {
		log.Fatal(err)
	}
	// end: main
}

func build(all context.Context, ui nativane.UI, working *sync.WaitGroup) {
	// snippet: state
	sent := nativane.NewState(ui, 0.0)
	status := nativane.NewState(ui, "Ready")
	isRunning := nativane.NewState(ui, false)
	isBroken := nativane.NewState(ui, false)
	// end: state

	// snippet: start
	// Stops the goroutine that was started last.
	cancelJob := context.CancelFunc(func() {})
	start := ui.Button().ID("start").Text("Send parcels").Primary(true).
		BindEnabled(nativane.Map(isRunning, func(running bool) bool { return !running })).
		OnClick(func() {
			sent.Set(0)
			status.Set("Sending")
			isRunning.Set(true)
			var ctx context.Context
			ctx, cancelJob = context.WithCancel(all)
			report := progress{sent, status, isRunning}
			broken := isBroken.Get()
			working.Add(1)
			go func() {
				defer working.Done()
				work(ctx, ui, broken, report)
			}()
		})
	// end: start

	// snippet: cancel
	// Only asks: the goroutine reports when it has stopped.
	cancel := ui.Button().ID("cancel").Text("Cancel").BindEnabled(isRunning).
		OnClick(func() { cancelJob() })
	// end: cancel

	// snippet: window
	bar := ui.ProgressBar().ID("progress").AccessibleLabel("Parcels sent").
		Maximum(parcels).BindValue(sent)
	broken := ui.Checkbox().ID("broken").Text("Lose an address").
		BindChecked(isBroken).OnChange(isBroken.Set)
	ui.Window().ID("main").Title("Parcels").Width(360).Child(
		ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
			broken,
			bar,
			ui.Label().ID("status").BindText(status),
			ui.Row().Gap(8).Children(start, cancel),
		),
	)
	// end: window
}
