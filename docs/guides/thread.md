# Work that takes long

<!-- summary: Work in another thread, with progress, cancel, errors and a window that closes. -->

At the end you have a window that sends off 100 parcels. A bar shows the progress. You can cancel. If something goes wrong, the window says what. You can close it in the middle, and the program ends cleanly.

<!-- picture: guide_thread main -->

The program is `guide_thread`. It is in [docs/guides/thread](thread) in Rust, C++, Python, Go, TypeScript and C#. All six do the same and use the same ids. If you have not used Nativane yet, read [A form](form.md) first.

## 1. The rule

All handlers run on one thread, the thread of the application. While a handler works, the window does not react and is not drawn. So a handler must not wait and must not compute for long. It starts a thread and returns. In TypeScript it starts an `async` function or a worker.

The second rule: only the thread of the application uses nodes and states. A thread that works sends what it has found, and the application puts it into states. In Rust, `ui.sender` makes a sender for this. In C++, Python, Go and C#, `ui.post` takes a function that runs on the thread of the application. In C#, what follows an `await` in a handler is on that thread too.

TypeScript is different. Node runs the JavaScript of a program on one thread, and its threads share no data. Which way to take depends on what the work does.

- Work that **waits**, for a server, a file or a timer, is an `async` function. At each `await` the thread is free, and the window reacts. It uses states directly. The program of this guide does this.
- Work that **computes**, such as a long loop, keeps the thread, with or without `async`. Give it to a `Worker` of `node:worker_threads`. The worker sends messages. They arrive on the thread of the application, and your listener for `message` puts them into states. Listen for `error` too: without a listener, an error in the worker ends the program. `worker.terminate()` stops the worker, to cancel and after the window has closed.

## 2. What travels

First decide what the thread tells the application: how far it is, and how it ended. Here the thread ends in one of three ways: all sent, cancelled, or failed. In C# the end is that of the task, so only the progress is left.

The `async` function in TypeScript sends nothing: it sets the states itself. What the program names here is the states that the function may set, and what it keeps of the function to stop it: an `AbortController` and the promise of the end.

<!-- code: report -->

**Rust**

```rust
/// What the thread tells the application.
enum Report {
    Sent(u32),
    Done,
    Cancelled,
    Failed(String),
}

/// The thread at work. It stops as soon as `stop` is dropped.
struct Job {
    stop: Option<mpsc::Sender<()>>,
    thread: JoinHandle<()>,
}
```

**C++**

```cpp
// What the thread may change, by posting to the thread of the application.
struct progress {
    nativane::state<double> sent;
    nativane::state<std::string> status;
    nativane::state<bool> is_running;
};
```

**Python**

```python
@dataclass(frozen=True)
class Progress:
    """What the thread may change, by posting to the thread of the application."""

    sent: State[float]
    status: State[str]
    is_running: State[bool]

    def finish(self, status: str) -> None:
        self.is_running.set(False)
        self.status.set(status)


class Job:
    """The thread at work, and the event that asks it to stop."""

    def __init__(self, ui: Ui, is_broken: bool, report: Progress) -> None:
        self.stop = Event()
        self.thread = Thread(target=work, args=(self.stop, ui, is_broken, report))
        self.thread.start()
```

**Go**

```go
// progress is what the goroutine may change, by posting to the goroutine of the
// application.
type progress struct {
	sent      *nativane.State[float64]
	status    *nativane.State[string]
	isRunning *nativane.State[bool]
}
```

**TypeScript**

```ts
/** What the work may change: the states that the window shows. */
interface Report {
  readonly sent: State<number>;
  readonly status: State<string>;
  readonly isRunning: State<boolean>;
}

/** The function at work: what asks it to stop, and the promise of its end. */
interface Job {
  readonly stop: AbortController;
  readonly done: Promise<void>;
}
```

**C#**

```csharp
// Made here, it calls the function on the thread of the application.
var progress = new Progress<int>(parcel => sent.Value = parcel);
```

<!-- end code -->

## 3. The work

The function of the thread knows nothing about the window. It gets what it needs as values, when it starts. Here the work is only a wait of 50 ms for each parcel. Put your own work there.

It does three things that matter:

- It looks between two steps whether it shall stop, and its wait ends at once if so.
- It reports an error as one of the ways it can end. An exception or a panic in your own thread does not reach the window.
- It stops when a report is refused. That happens once the application has ended.

In TypeScript the signal of the `AbortController` ends the wait. An error is caught in the function, so that the window can say it. No report is refused: after the application has ended, setting a state does nothing and says nothing. So the function must be told to stop, or it goes on, and Node with it.

<!-- code: work -->

**Rust**

```rust
/// Runs in the thread. It touches no node and no state.
fn work(is_broken: bool, stop: &Receiver<()>, report: &Sender<Report>) -> Report {
    for parcel in 1..=PARCELS {
        // Stands for the real work. Dropping `stop` ends the wait at once.
        let waited = stop.recv_timeout(Duration::from_millis(50));
        if waited != Err(RecvTimeoutError::Timeout) {
            return Report::Cancelled;
        }
        if is_broken && parcel == 30 {
            return Report::Failed("parcel 30 has no address".to_owned());
        }
        // Fails once the application has ended.
        if report.send(Report::Sent(parcel)).is_err() {
            return Report::Cancelled;
        }
    }
    Report::Done
}
```

**C++**

```cpp
// Runs in the thread. It touches no node and no state itself: it posts.
void work(std::stop_token stop, nativane::ui ui, bool is_broken, progress report)
{
    std::mutex mutex;
    std::condition_variable_any waiting;
    std::unique_lock lock(mutex);
    std::string end = "All parcels are sent";
    for (int parcel = 1; parcel <= parcels; ++parcel) {
        // Stands for the real work. A request to stop ends the wait at once.
        waiting.wait_for(lock, stop, std::chrono::milliseconds(50), [] { return false; });
        if (stop.stop_requested()) {
            end = "Cancelled";
            break;
        }
        if (is_broken && parcel == 30) {
            end = "Failed: parcel 30 has no address";
            break;
        }
        // False once the application has ended.
        if (!ui.post([=] { report.sent.set(parcel); }))
            return;
    }
    ui.post([=] {
        report.is_running.set(false);
        report.status.set(end);
    });
}
```

**Python**

```python
def work(stop: Event, ui: Ui, is_broken: bool, report: Progress) -> None:
    """Runs in the thread. It touches no node and no state itself: it posts."""
    end = "All parcels are sent"
    for parcel in range(1, PARCELS + 1):
        # Stands for the real work. Setting the event ends the wait at once.
        if stop.wait(0.05):
            end = "Cancelled"
            break
        if is_broken and parcel == 30:
            end = "Failed: parcel 30 has no address"
            break
        # False once the application has ended.
        if not ui.post(report.sent.set, parcel):
            return
    ui.post(report.finish, end)
```

**Go**

```go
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
```

**TypeScript**

```ts
/** Runs on the thread of the application, and gives it back at each `await`. */
async function work(signal: AbortSignal, isBroken: boolean, report: Report): Promise<void> {
  let end = "All parcels are sent";
  try {
    for (let parcel = 1; parcel <= PARCELS; parcel++) {
      // Stands for the real work. Aborting ends the wait at once.
      await sleep(50, undefined, { signal });
      if (isBroken && parcel === 30) throw new Error("parcel 30 has no address");
      report.sent.set(parcel);
    }
  } catch (error) {
    end = signal.aborted ? "Cancelled" : `Failed: ${(error as Error).message}`;
  }
  // Says nothing if the window has closed meanwhile.
  report.isRunning.set(false);
  report.status.set(end);
}
```

**C#**

```csharp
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
```

<!-- end code -->

## 4. Start

The states hold what the window shows. The button is disabled while the work runs, so it never runs twice at once.

<!-- code: state -->

**Rust**

```rust
let sent = ui.state(0.0);
let status = ui.state("Ready".to_owned());
let is_running = ui.state(false);
let is_broken = ui.state(false);
```

**C++**

```cpp
auto sent = ui.state(0.0);
auto status = ui.state("Ready");
auto is_running = ui.state(false);
auto is_broken = ui.state(false);
```

**Python**

```python
sent = ui.state(0.0)
status = ui.state("Ready")
is_running = ui.state(False)
is_broken = ui.state(False)
```

**Go**

```go
sent := nativane.NewState(ui, 0.0)
status := nativane.NewState(ui, "Ready")
isRunning := nativane.NewState(ui, false)
isBroken := nativane.NewState(ui, false)
```

**TypeScript**

```ts
const sent = ui.state(0);
const status = ui.state("Ready");
const isRunning = ui.state(false);
const isBroken = ui.state(false);
```

**C#**

```csharp
var sent = ui.State(0.0);
var status = ui.State("Ready");
var isRunning = ui.State(false);
var isBroken = ui.State(false);
```

<!-- end code -->

<!-- code: start -->

**Rust**

```rust
let running = job.clone();
let start = ui
    .button()
    .id("start")
    .text("Send parcels")
    .primary(true)
    .enabled(is_running.map(|is_running| !is_running))
    .on_click(move || {
        sent.set(0.0);
        status.set("Sending".to_owned());
        is_running.set(true);
        // The handler of the sender runs on the thread of the application.
        let report = ui.sender(move |report| match report {
            Report::Sent(parcel) => sent.set(f64::from(parcel)),
            end => {
                is_running.set(false);
                status.set(match end {
                    Report::Failed(why) => format!("Failed: {why}"),
                    Report::Cancelled => "Cancelled".to_owned(),
                    _ => "All parcels are sent".to_owned(),
                });
            }
        });
        let (stop, stopped) = mpsc::channel();
        let is_broken = is_broken.get();
        let thread = thread::spawn(move || {
            let end = work(is_broken, &stopped, &report);
            // Nobody is left to tell once the application has ended.
            let _ = report.send(end);
        });
        let stop = Some(stop);
        *running.borrow_mut() = Some(Job { stop, thread });
    });
```

**C++**

```cpp
auto start = ui.button()
                 .id("start")
                 .text("Send parcels")
                 .primary(true)
                 .enabled(is_running.map([](bool running) { return !running; }))
                 .on_click([=, &worker] {
                     sent.set(0);
                     status.set("Sending");
                     is_running.set(true);
                     // The thread before this one has ended. This joins it.
                     worker = std::jthread(
                         work, ui, is_broken.get(), progress{sent, status, is_running});
                 });
```

**Python**

```python
def send() -> None:
    sent.set(0)
    status.set("Sending")
    is_running.set(True)
    report = Progress(sent, status, is_running)
    jobs[:] = [Job(ui, is_broken.get(), report)]

start = (
    ui.button()
    .id("start")
    .text("Send parcels")
    .primary(True)
    .enabled(is_running.map(lambda running: not running))
    .on_click(send)
)
```

**Go**

```go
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
```

**TypeScript**

```ts
const send = () => {
  sent.set(0);
  status.set("Sending");
  isRunning.set(true);
  const stop = new AbortController();
  const done = work(stop.signal, isBroken.get(), { sent, status, isRunning });
  jobs[0] = { stop, done };
  // If the function throws after all, that is an error of this handler.
  return done;
};

const start = ui.button()
  .id("start")
  .text("Send parcels")
  .primary(true)
  .enabled(isRunning.map((running) => !running))
  .onClick(send);
```

**C#**

```csharp
// Stops the work that was started last.
CancellationTokenSource? job = null;
var start = ui.Button().Id("start").Text("Send parcels").Primary(true)
    .Enabled(isRunning.Map(running => !running)).OnClick(Send);

async Task Send()
{
    sent.Value = 0;
    status.Value = "Sending";
    isRunning.Value = true;
    using var stop = CancellationTokenSource.CreateLinkedTokenSource(closed.Token);
    job = stop;
    // Made here, it calls the function on the thread of the application.
    var progress = new Progress<int>(parcel => sent.Value = parcel);
    // The thread reads no state, so it gets what is in this one.
    var losesAddress = isBroken.Value;
    work = Task.Run(() => SendParcels(losesAddress, progress, stop.Token));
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
```

<!-- end code -->

## 5. Cancel

Cancel does not end the thread. It only asks. The thread notices, stops, and reports "Cancelled" as its end. Because one thread alone writes the status, a late report of progress cannot undo "Cancelled". The same is true of the `async` function in TypeScript.

<!-- code: cancel -->

**Rust**

```rust
let cancel = ui
    .button()
    .id("cancel")
    .text("Cancel")
    .enabled(is_running)
    .on_click(move || {
        if let Some(job) = job.borrow_mut().as_mut() {
            // Only asks: the thread reports when it has stopped.
            job.stop = None;
        }
    });
```

**C++**

```cpp
auto cancel = ui.button().id("cancel").text("Cancel").enabled(is_running).on_click([&worker] {
    // Only asks: the thread reports when it has stopped.
    worker.request_stop();
});
```

**Python**

```python
def ask_to_stop() -> None:
    # Only asks: the thread reports when it has stopped.
    for job in jobs:
        job.stop.set()

cancel = (
    ui.button()
    .id("cancel")
    .text("Cancel")
    .enabled(is_running)
    .on_click(ask_to_stop)
)
```

**Go**

```go
// Only asks: the goroutine reports when it has stopped.
cancel := ui.Button().ID("cancel").Text("Cancel").BindEnabled(isRunning).
	OnClick(func() { cancelJob() })
```

**TypeScript**

```ts
// Only asks: the function reports when it has stopped.
const cancel = ui.button()
  .id("cancel")
  .text("Cancel")
  .enabled(isRunning)
  .onClick(() => jobs[0]?.stop.abort());
```

**C#**

```csharp
// Only asks: `Send` goes on when the work has stopped.
var cancel = ui.Button().Id("cancel").Text("Cancel").Enabled(isRunning)
    .OnClick(() => job?.Cancel());
```

<!-- end code -->

## 6. When the window closes

Closing the last window ends the application. A thread that still works would go on for nothing, or be cut off in the middle of writing a file. So tell it to stop, and wait until it has. Each language has its own way. The code is where the program starts.

<!-- code: main -->

**Rust**

```rust
let job = Rc::new(RefCell::new(None::<Job>));
let running = job.clone();
App::new("dev.nativane.GuideThread").run(move |ui| build(ui, running))?;
// The window is closed. Tell the thread to stop, and wait for it.
if let Some(Job { stop, thread }) = job.borrow_mut().take() {
    drop(stop);
    // An error here is a panic of the thread, which has printed it.
    let _ = thread.join();
}
Ok(())
```

**C++**

```cpp
// It lives longer than the interface. Its destructor, at the end of `main`,
// asks the thread to stop and waits for it.
std::jthread worker;
return nativane::app("dev.nativane.GuideThread").run(
    [&](nativane::ui ui) { build(ui, worker); });
```

**Python**

```python
def main() -> None:
    jobs: list[Job] = []
    try:
        App("dev.nativane.GuideThread").run(lambda ui: build(ui, jobs))
    finally:
        # The window is closed. Ask the thread to stop, and wait for it.
        for job in jobs:
            job.stop.set()
            job.thread.join()
```

**Go**

```go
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
```

**TypeScript**

```ts
// The work that was started last.
const jobs: Job[] = [];
try {
  await run("dev.nativane.GuideThread", (ui) => build(ui, jobs));
} finally {
  // The window is closed. Ask the work to stop, and wait until it has.
  for (const job of jobs) {
    job.stop.abort();
    await job.done;
  }
}
```

**C#**

```csharp
// Cancelled when the window is closed, and with it the work that still runs.
using var closed = new CancellationTokenSource();
var work = Task.CompletedTask;
new App("dev.nativane.GuideThread").Run(Build);
closed.Cancel();
// Its end is no error here, whatever it is.
await work.ConfigureAwait(ConfigureAwaitOptions.SuppressThrowing);
```

<!-- end code -->

The window can also be closed while the thread is just reporting. What it sends then is dropped, and the call says so. In TypeScript the call says nothing, and `await run(...)` returns once the application has ended. That is where the program stops the work.

## The window

<!-- code: window -->

**Rust**

```rust
let bar = ui
    .progress_bar()
    .id("progress")
    .accessible_label("Parcels sent")
    .maximum(f64::from(PARCELS))
    .value(sent);
let broken = ui
    .checkbox()
    .id("broken")
    .text("Lose an address")
    .checked(is_broken)
    .on_change(move |is_on| is_broken.set(is_on));
ui.window().id("main").title("Parcels").width(360).child(
    ui.column()
        .padding(16)
        .gap(12)
        .align(Align::Stretch)
        .child(broken)
        .child(bar)
        .child(ui.label().id("status").text(status))
        .child(ui.row().gap(8).child(start).child(cancel)),
);
```

**C++**

```cpp
auto bar = ui.progress_bar()
               .id("progress")
               .accessible_label("Parcels sent")
               .maximum(parcels)
               .value(sent);
auto broken = ui.checkbox()
                  .id("broken")
                  .text("Lose an address")
                  .checked(is_broken)
                  .on_change([=](bool is_on) { is_broken.set(is_on); });
ui.window().id("main").title("Parcels").width(360).child(
    ui.column()
        .padding(16)
        .gap(12)
        .align(nativane::align::stretch)
        .child(broken)
        .child(bar)
        .child(ui.label().id("status").text(status))
        .child(ui.row().gap(8).child(start).child(cancel)));
```

**Python**

```python
bar = (
    ui.progress_bar()
    .id("progress")
    .accessible_label("Parcels sent")
    .maximum(PARCELS)
    .value(sent)
)
broken = (
    ui.checkbox()
    .id("broken")
    .text("Lose an address")
    .checked(is_broken)
    .on_change(is_broken.set)
)
ui.window().id("main").title("Parcels").width(360).child(
    ui.column()
    .padding(16)
    .gap(12)
    .align(Align.STRETCH)
    .child(broken)
    .child(bar)
    .child(ui.label().id("status").text(status))
    .child(ui.row().gap(8).child(start).child(cancel))
)
```

**Go**

```go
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
```

**TypeScript**

```ts
const bar = ui.progressBar()
  .id("progress")
  .accessibleLabel("Parcels sent")
  .maximum(PARCELS)
  .value(sent);
const broken = ui.checkbox()
  .id("broken")
  .text("Lose an address")
  .checked(isBroken)
  .onChange((isChecked) => isBroken.set(isChecked));
ui.window().id("main").title("Parcels").width(360).child(
  ui.column()
    .padding(16)
    .gap(12)
    .align("stretch")
    .child(broken)
    .child(bar)
    .child(ui.label().id("status").text(status))
    .child(ui.row().gap(8).child(start).child(cancel)),
);
```

**C#**

```csharp
ui.Window().Id("main").Title("Parcels").Width(360).Child(
    ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
        ui.Checkbox().Id("broken").Text("Lose an address")
            .Checked(isBroken).OnChange(isBroken.Set),
        ui.ProgressBar().Id("progress").AccessibleLabel("Parcels sent")
            .Maximum(parcels).Value(sent),
        ui.Label().Id("status").Text(status),
        ui.Row().Gap(8).Children(start, cancel)));
```

<!-- end code -->

## The whole program

<!-- code -->

**Rust**

```rust
//! The program of the guide "Work that takes long": it sends off 100 parcels.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use nativane::{Align, App, RunError, Sender, Ui};

const PARCELS: u32 = 100;

/// What the thread tells the application.
enum Report {
    Sent(u32),
    Done,
    Cancelled,
    Failed(String),
}

/// The thread at work. It stops as soon as `stop` is dropped.
struct Job {
    stop: Option<mpsc::Sender<()>>,
    thread: JoinHandle<()>,
}

/// Runs in the thread. It touches no node and no state.
fn work(is_broken: bool, stop: &Receiver<()>, report: &Sender<Report>) -> Report {
    for parcel in 1..=PARCELS {
        // Stands for the real work. Dropping `stop` ends the wait at once.
        let waited = stop.recv_timeout(Duration::from_millis(50));
        if waited != Err(RecvTimeoutError::Timeout) {
            return Report::Cancelled;
        }
        if is_broken && parcel == 30 {
            return Report::Failed("parcel 30 has no address".to_owned());
        }
        // Fails once the application has ended.
        if report.send(Report::Sent(parcel)).is_err() {
            return Report::Cancelled;
        }
    }
    Report::Done
}

fn main() -> Result<(), RunError> {
    let job = Rc::new(RefCell::new(None::<Job>));
    let running = job.clone();
    App::new("dev.nativane.GuideThread").run(move |ui| build(ui, running))?;
    // The window is closed. Tell the thread to stop, and wait for it.
    if let Some(Job { stop, thread }) = job.borrow_mut().take() {
        drop(stop);
        // An error here is a panic of the thread, which has printed it.
        let _ = thread.join();
    }
    Ok(())
}

fn build(ui: Ui, job: Rc<RefCell<Option<Job>>>) {
    let sent = ui.state(0.0);
    let status = ui.state("Ready".to_owned());
    let is_running = ui.state(false);
    let is_broken = ui.state(false);

    let running = job.clone();
    let start = ui
        .button()
        .id("start")
        .text("Send parcels")
        .primary(true)
        .enabled(is_running.map(|is_running| !is_running))
        .on_click(move || {
            sent.set(0.0);
            status.set("Sending".to_owned());
            is_running.set(true);
            // The handler of the sender runs on the thread of the application.
            let report = ui.sender(move |report| match report {
                Report::Sent(parcel) => sent.set(f64::from(parcel)),
                end => {
                    is_running.set(false);
                    status.set(match end {
                        Report::Failed(why) => format!("Failed: {why}"),
                        Report::Cancelled => "Cancelled".to_owned(),
                        _ => "All parcels are sent".to_owned(),
                    });
                }
            });
            let (stop, stopped) = mpsc::channel();
            let is_broken = is_broken.get();
            let thread = thread::spawn(move || {
                let end = work(is_broken, &stopped, &report);
                // Nobody is left to tell once the application has ended.
                let _ = report.send(end);
            });
            let stop = Some(stop);
            *running.borrow_mut() = Some(Job { stop, thread });
        });

    let cancel = ui
        .button()
        .id("cancel")
        .text("Cancel")
        .enabled(is_running)
        .on_click(move || {
            if let Some(job) = job.borrow_mut().as_mut() {
                // Only asks: the thread reports when it has stopped.
                job.stop = None;
            }
        });

    let bar = ui
        .progress_bar()
        .id("progress")
        .accessible_label("Parcels sent")
        .maximum(f64::from(PARCELS))
        .value(sent);
    let broken = ui
        .checkbox()
        .id("broken")
        .text("Lose an address")
        .checked(is_broken)
        .on_change(move |is_on| is_broken.set(is_on));
    ui.window().id("main").title("Parcels").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(broken)
            .child(bar)
            .child(ui.label().id("status").text(status))
            .child(ui.row().gap(8).child(start).child(cancel)),
    );
}
```

**C++**

```cpp
// The program of the guide "Work that takes long": it sends off 100 parcels.

#include <nativane.hpp>

#include <chrono>
#include <condition_variable>
#include <mutex>
#include <stop_token>
#include <string>
#include <thread>

namespace {

constexpr int parcels = 100;

// What the thread may change, by posting to the thread of the application.
struct progress {
    nativane::state<double> sent;
    nativane::state<std::string> status;
    nativane::state<bool> is_running;
};

// Runs in the thread. It touches no node and no state itself: it posts.
void work(std::stop_token stop, nativane::ui ui, bool is_broken, progress report)
{
    std::mutex mutex;
    std::condition_variable_any waiting;
    std::unique_lock lock(mutex);
    std::string end = "All parcels are sent";
    for (int parcel = 1; parcel <= parcels; ++parcel) {
        // Stands for the real work. A request to stop ends the wait at once.
        waiting.wait_for(lock, stop, std::chrono::milliseconds(50), [] { return false; });
        if (stop.stop_requested()) {
            end = "Cancelled";
            break;
        }
        if (is_broken && parcel == 30) {
            end = "Failed: parcel 30 has no address";
            break;
        }
        // False once the application has ended.
        if (!ui.post([=] { report.sent.set(parcel); }))
            return;
    }
    ui.post([=] {
        report.is_running.set(false);
        report.status.set(end);
    });
}

void build(nativane::ui ui, std::jthread& worker)
{
    auto sent = ui.state(0.0);
    auto status = ui.state("Ready");
    auto is_running = ui.state(false);
    auto is_broken = ui.state(false);

    auto start = ui.button()
                     .id("start")
                     .text("Send parcels")
                     .primary(true)
                     .enabled(is_running.map([](bool running) { return !running; }))
                     .on_click([=, &worker] {
                         sent.set(0);
                         status.set("Sending");
                         is_running.set(true);
                         // The thread before this one has ended. This joins it.
                         worker = std::jthread(
                             work, ui, is_broken.get(), progress{sent, status, is_running});
                     });

    auto cancel = ui.button().id("cancel").text("Cancel").enabled(is_running).on_click([&worker] {
        // Only asks: the thread reports when it has stopped.
        worker.request_stop();
    });

    auto bar = ui.progress_bar()
                   .id("progress")
                   .accessible_label("Parcels sent")
                   .maximum(parcels)
                   .value(sent);
    auto broken = ui.checkbox()
                      .id("broken")
                      .text("Lose an address")
                      .checked(is_broken)
                      .on_change([=](bool is_on) { is_broken.set(is_on); });
    ui.window().id("main").title("Parcels").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(broken)
            .child(bar)
            .child(ui.label().id("status").text(status))
            .child(ui.row().gap(8).child(start).child(cancel)));
}

} // namespace

int main()
{
    // It lives longer than the interface. Its destructor, at the end of `main`,
    // asks the thread to stop and waits for it.
    std::jthread worker;
    return nativane::app("dev.nativane.GuideThread").run(
        [&](nativane::ui ui) { build(ui, worker); });
}
```

**Python**

```python
"""The program of the guide "Work that takes long": it sends off 100 parcels."""

from dataclasses import dataclass
from threading import Event, Thread

from nativane import Align, App, State, Ui

PARCELS = 100


@dataclass(frozen=True)
class Progress:
    """What the thread may change, by posting to the thread of the application."""

    sent: State[float]
    status: State[str]
    is_running: State[bool]

    def finish(self, status: str) -> None:
        self.is_running.set(False)
        self.status.set(status)


class Job:
    """The thread at work, and the event that asks it to stop."""

    def __init__(self, ui: Ui, is_broken: bool, report: Progress) -> None:
        self.stop = Event()
        self.thread = Thread(target=work, args=(self.stop, ui, is_broken, report))
        self.thread.start()


def work(stop: Event, ui: Ui, is_broken: bool, report: Progress) -> None:
    """Runs in the thread. It touches no node and no state itself: it posts."""
    end = "All parcels are sent"
    for parcel in range(1, PARCELS + 1):
        # Stands for the real work. Setting the event ends the wait at once.
        if stop.wait(0.05):
            end = "Cancelled"
            break
        if is_broken and parcel == 30:
            end = "Failed: parcel 30 has no address"
            break
        # False once the application has ended.
        if not ui.post(report.sent.set, parcel):
            return
    ui.post(report.finish, end)


def build(ui: Ui, jobs: list[Job]) -> None:
    sent = ui.state(0.0)
    status = ui.state("Ready")
    is_running = ui.state(False)
    is_broken = ui.state(False)

    def send() -> None:
        sent.set(0)
        status.set("Sending")
        is_running.set(True)
        report = Progress(sent, status, is_running)
        jobs[:] = [Job(ui, is_broken.get(), report)]

    start = (
        ui.button()
        .id("start")
        .text("Send parcels")
        .primary(True)
        .enabled(is_running.map(lambda running: not running))
        .on_click(send)
    )

    def ask_to_stop() -> None:
        # Only asks: the thread reports when it has stopped.
        for job in jobs:
            job.stop.set()

    cancel = (
        ui.button()
        .id("cancel")
        .text("Cancel")
        .enabled(is_running)
        .on_click(ask_to_stop)
    )

    bar = (
        ui.progress_bar()
        .id("progress")
        .accessible_label("Parcels sent")
        .maximum(PARCELS)
        .value(sent)
    )
    broken = (
        ui.checkbox()
        .id("broken")
        .text("Lose an address")
        .checked(is_broken)
        .on_change(is_broken.set)
    )
    ui.window().id("main").title("Parcels").width(360).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(broken)
        .child(bar)
        .child(ui.label().id("status").text(status))
        .child(ui.row().gap(8).child(start).child(cancel))
    )


def main() -> None:
    jobs: list[Job] = []
    try:
        App("dev.nativane.GuideThread").run(lambda ui: build(ui, jobs))
    finally:
        # The window is closed. Ask the thread to stop, and wait for it.
        for job in jobs:
            job.stop.set()
            job.thread.join()


if __name__ == "__main__":
    main()
```

**Go**

```go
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

// progress is what the goroutine may change, by posting to the goroutine of the
// application.
type progress struct {
	sent      *nativane.State[float64]
	status    *nativane.State[string]
	isRunning *nativane.State[bool]
}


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


func main() {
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
}

func build(all context.Context, ui nativane.UI, working *sync.WaitGroup) {
	sent := nativane.NewState(ui, 0.0)
	status := nativane.NewState(ui, "Ready")
	isRunning := nativane.NewState(ui, false)
	isBroken := nativane.NewState(ui, false)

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

	// Only asks: the goroutine reports when it has stopped.
	cancel := ui.Button().ID("cancel").Text("Cancel").BindEnabled(isRunning).
		OnClick(func() { cancelJob() })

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
}
```

**TypeScript**

```ts
// The program of the guide "Work that takes long": it sends off 100 parcels.

import { setTimeout as sleep } from "node:timers/promises";

import { run, type State, type Ui } from "nativane";

const PARCELS = 100;

/** What the work may change: the states that the window shows. */
interface Report {
  readonly sent: State<number>;
  readonly status: State<string>;
  readonly isRunning: State<boolean>;
}

/** The function at work: what asks it to stop, and the promise of its end. */
interface Job {
  readonly stop: AbortController;
  readonly done: Promise<void>;
}

/** Runs on the thread of the application, and gives it back at each `await`. */
async function work(signal: AbortSignal, isBroken: boolean, report: Report): Promise<void> {
  let end = "All parcels are sent";
  try {
    for (let parcel = 1; parcel <= PARCELS; parcel++) {
      // Stands for the real work. Aborting ends the wait at once.
      await sleep(50, undefined, { signal });
      if (isBroken && parcel === 30) throw new Error("parcel 30 has no address");
      report.sent.set(parcel);
    }
  } catch (error) {
    end = signal.aborted ? "Cancelled" : `Failed: ${(error as Error).message}`;
  }
  // Says nothing if the window has closed meanwhile.
  report.isRunning.set(false);
  report.status.set(end);
}

function build(ui: Ui, jobs: Job[]): void {
  const sent = ui.state(0);
  const status = ui.state("Ready");
  const isRunning = ui.state(false);
  const isBroken = ui.state(false);

  const send = () => {
    sent.set(0);
    status.set("Sending");
    isRunning.set(true);
    const stop = new AbortController();
    const done = work(stop.signal, isBroken.get(), { sent, status, isRunning });
    jobs[0] = { stop, done };
    // If the function throws after all, that is an error of this handler.
    return done;
  };

  const start = ui.button()
    .id("start")
    .text("Send parcels")
    .primary(true)
    .enabled(isRunning.map((running) => !running))
    .onClick(send);

  // Only asks: the function reports when it has stopped.
  const cancel = ui.button()
    .id("cancel")
    .text("Cancel")
    .enabled(isRunning)
    .onClick(() => jobs[0]?.stop.abort());

  const bar = ui.progressBar()
    .id("progress")
    .accessibleLabel("Parcels sent")
    .maximum(PARCELS)
    .value(sent);
  const broken = ui.checkbox()
    .id("broken")
    .text("Lose an address")
    .checked(isBroken)
    .onChange((isChecked) => isBroken.set(isChecked));
  ui.window().id("main").title("Parcels").width(360).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(broken)
      .child(bar)
      .child(ui.label().id("status").text(status))
      .child(ui.row().gap(8).child(start).child(cancel)),
  );
}

// The work that was started last.
const jobs: Job[] = [];
try {
  await run("dev.nativane.GuideThread", (ui) => build(ui, jobs));
} finally {
  // The window is closed. Ask the work to stop, and wait until it has.
  for (const job of jobs) {
    job.stop.abort();
    await job.done;
  }
}
```

**C#**

```csharp
// The program of the guide "Work that takes long": it sends off 100 parcels.
using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using Nativane;

const int parcels = 100;

// Cancelled when the window is closed, and with it the work that still runs.
using var closed = new CancellationTokenSource();
var work = Task.CompletedTask;
new App("dev.nativane.GuideThread").Run(Build);
closed.Cancel();
// Its end is no error here, whatever it is.
await work.ConfigureAwait(ConfigureAwaitOptions.SuppressThrowing);

void Build(Ui ui)
{
    var sent = ui.State(0.0);
    var status = ui.State("Ready");
    var isRunning = ui.State(false);
    var isBroken = ui.State(false);

    // Stops the work that was started last.
    CancellationTokenSource? job = null;
    var start = ui.Button().Id("start").Text("Send parcels").Primary(true)
        .Enabled(isRunning.Map(running => !running)).OnClick(Send);

    async Task Send()
    {
        sent.Value = 0;
        status.Value = "Sending";
        isRunning.Value = true;
        using var stop = CancellationTokenSource.CreateLinkedTokenSource(closed.Token);
        job = stop;
        // Made here, it calls the function on the thread of the application.
        var progress = new Progress<int>(parcel => sent.Value = parcel);
        // The thread reads no state, so it gets what is in this one.
        var losesAddress = isBroken.Value;
        work = Task.Run(() => SendParcels(losesAddress, progress, stop.Token));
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

    // Only asks: `Send` goes on when the work has stopped.
    var cancel = ui.Button().Id("cancel").Text("Cancel").Enabled(isRunning)
        .OnClick(() => job?.Cancel());

    ui.Window().Id("main").Title("Parcels").Width(360).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Checkbox().Id("broken").Text("Lose an address")
                .Checked(isBroken).OnChange(isBroken.Set),
            ui.ProgressBar().Id("progress").AccessibleLabel("Parcels sent")
                .Maximum(parcels).Value(sent),
            ui.Label().Id("status").Text(status),
            ui.Row().Gap(8).Children(start, cancel)));
}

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
```

<!-- end code -->

In the Nativane repository, `cargo run -p nativane --example guide_thread` starts the Rust program. The other languages are built as their bindings describe: [C++](../../bindings/cpp/README.md), [Python](../../bindings/python/README.md), [Go](../../bindings/go/README.md), [TypeScript](../../bindings/typescript/README.md), [C#](../../skills/nativane/reference/csharp.md#install-it).

## What to look out for

- Report no more often than the screen changes, about 60 times a second. A thread that reports more often only makes the window lag behind. Nothing tells you that it does.
- A call that was accepted does not mean that the function will run. If the application ends first, it is dropped.
- The bar needs a `maximum` and a `value`. If you do not know how much there is, set `indeterminate`.
- C++: `std::jthread` needs a recent compiler. Older versions of Apple's Clang need `-fexperimental-library` for it.
- Python: without `join`, the program waits for the thread anyway when it ends, but it does not ask it to stop.
- Go: run your tests with `-race`. A state that is used on the wrong goroutine is found that way.
- TypeScript: `await` gives the thread away only if there is something to wait for. A loop that awaits values which are there already keeps the window waiting.
- C#: do not call `Wait()` on a task in a handler, also not in `OnClosed`. If the task needs the thread of the application, it waits for ever. The program waits after `Run`, where nothing needs that thread any more. What `OnClosed` itself has to save, it saves without `await`, as a process that ends does not wait for it.
- TypeScript and C#: a handler goes on after each `await`, and the user may have done something meanwhile. Read a state again if you need what it is now.
- In a browser there are no threads. There, a Rust future sends in the same way.

## Where to read on

- The next guide: [A control of your own](own-control.md).
- Other threads in the reference for [Rust](../../skills/nativane/reference/rust.md#other-threads), [C++](../../skills/nativane/reference/cpp.md#other-threads), [Python](../../skills/nativane/reference/python.md#other-threads), [Go](../../skills/nativane/reference/go.md#other-goroutines), [TypeScript](../../skills/nativane/reference/typescript.md#other-threads) and [C#](../../skills/nativane/reference/csharp.md#async-and-other-threads).
