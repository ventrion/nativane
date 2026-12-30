"""The program of the guide "Work that takes long": it sends off 100 parcels."""

from dataclasses import dataclass
from threading import Event, Thread

from nativane import Align, App, State, Ui

PARCELS = 100


# snippet: report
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


# end: report


# snippet: work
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


# end: work


def build(ui: Ui, jobs: list[Job]) -> None:
    # snippet: state
    sent = ui.state(0.0)
    status = ui.state("Ready")
    is_running = ui.state(False)
    is_broken = ui.state(False)
    # end: state

    # snippet: start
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
    # end: start

    # snippet: cancel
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
    # end: cancel

    # snippet: window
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
    # end: window


# snippet: main
def main() -> None:
    jobs: list[Job] = []
    try:
        App("dev.nativane.GuideThread").run(lambda ui: build(ui, jobs))
    finally:
        # The window is closed. Ask the thread to stop, and wait for it.
        for job in jobs:
            job.stop.set()
            job.thread.join()


# end: main


if __name__ == "__main__":
    main()
