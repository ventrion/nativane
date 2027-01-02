// The program of the guide "Work that takes long": it sends off 100 parcels.

import { setTimeout as sleep } from "node:timers/promises";

import { run, type State, type Ui } from "nativane";

const PARCELS = 100;

// snippet: report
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
// end: report

// snippet: work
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
// end: work

function build(ui: Ui, jobs: Job[]): void {
  // snippet: state
  const sent = ui.state(0);
  const status = ui.state("Ready");
  const isRunning = ui.state(false);
  const isBroken = ui.state(false);
  // end: state

  // snippet: start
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
  // end: start

  // snippet: cancel
  // Only asks: the function reports when it has stopped.
  const cancel = ui.button()
    .id("cancel")
    .text("Cancel")
    .enabled(isRunning)
    .onClick(() => jobs[0]?.stop.abort());
  // end: cancel

  // snippet: window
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
  // end: window
}

// snippet: main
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
// end: main
