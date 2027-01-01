// The program of the guide "Work that takes long": it sends off 100 parcels.
using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using Nativane;

const int parcels = 100;

// snippet: main
// Cancelled when the window is closed, and with it the work that still runs.
using var closed = new CancellationTokenSource();
var work = Task.CompletedTask;
new App("dev.nativane.GuideThread").Run(Build);
closed.Cancel();
// Its end is no error here, whatever it is.
await work.ConfigureAwait(ConfigureAwaitOptions.SuppressThrowing);
// end: main

void Build(Ui ui)
{
    // snippet: state
    var sent = ui.State(0.0);
    var status = ui.State("Ready");
    var isRunning = ui.State(false);
    var isBroken = ui.State(false);
    // end: state

    // snippet: start
    var job = new CancellationTokenSource();
    var start = ui.Button().Id("start").Text("Send parcels").Primary(true)
        .Enabled(isRunning.Map(running => !running)).OnClick(Send);

    async Task Send()
    {
        sent.Value = 0;
        status.Value = "Sending";
        isRunning.Value = true;
        job = CancellationTokenSource.CreateLinkedTokenSource(closed.Token);
        // Made here, it calls the function on the thread of the application.
        var progress = new Progress<int>(parcel => sent.Value = parcel);
        // The thread reads no state, so it gets what is in this one.
        var (loses, stop) = (isBroken.Value, job.Token);
        work = Task.Run(() => SendParcels(loses, progress, stop));
        try
        {
            await work;
            status.Value = "All parcels are sent";
        }
        catch (OperationCanceledException)
        {
            status.Value = "Cancelled";
        }
        catch (InvalidDataException e)
        {
            status.Value = $"Failed: {e.Message}";
        }
        isRunning.Value = false;
    }
    // end: start

    // snippet: cancel
    // Only asks: `Send` goes on when the work has stopped.
    var cancel = ui.Button().Id("cancel").Text("Cancel").Enabled(isRunning)
        .OnClick(() => job.Cancel());
    // end: cancel

    // snippet: window
    ui.Window().Id("main").Title("Parcels").Width(360).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Checkbox().Id("broken").Text("Lose an address")
                .Checked(isBroken).OnChange(isBroken.Set),
            ui.ProgressBar().Id("progress").AccessibleLabel("Parcels sent")
                .Maximum(parcels).Value(sent),
            ui.Label().Id("status").Text(status),
            ui.Row().Gap(8).Children(start, cancel)));
    // end: window
}

// snippet: work
// Runs on another thread. It touches no node and no state itself: it reports, and its end is
// that of the task.
static void SendParcels(bool losesAddress, IProgress<int> progress, CancellationToken stop)
{
    for (var parcel = 1; parcel <= parcels; parcel++)
    {
        // Stands for the real work. Cancelling ends the wait at once.
        stop.WaitHandle.WaitOne(50);
        stop.ThrowIfCancellationRequested();
        if (losesAddress && parcel == 30)
        {
            throw new InvalidDataException("parcel 30 has no address");
        }
        progress.Report(parcel);
    }
}
// end: work
