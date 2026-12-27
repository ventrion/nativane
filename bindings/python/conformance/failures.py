"""The collection of errors, and handlers that fail. What each has to do says
`errors.rs` of the program in Rust."""

from log import Log
from scenarios import button

from nativane import App, Column, Error, State, Ui


def errors(ui: Ui) -> None:
    window = ui.window()
    column = ui.column()
    window.child(column)
    gone = ui.button()
    gone.destroy()
    count = ui.state(0)
    other = ui.state(0)

    ui.checkbox().width(-4)
    ui.text_input().height(-3)
    ui.label().min_width(-2)
    ui.row().gap(-8)
    column.padding(-1)
    gone.text("too late")
    window.child(ui.label())

    # A function that computes must not set a state.
    def sets_a_state(n: int) -> int:
        other.set(1)
        return n

    count.map(sets_a_state)
    raise ValueError("the application's own error")


def no_window(ui: Ui) -> None:
    ui.label().text("Alone")


class Shown:
    """Shows each error in the label `errors`. It exists before the interface."""

    def __init__(self, app: App) -> None:
        self.lines: State[str] | None = None
        self.column: Column | None = None
        app.on_error(self.handle)

    def handle(self, error: Error) -> None:
        if self.lines is not None:
            self.lines.update(lambda lines: f"{lines}{error}\n")
        # A mistake of the handler itself is printed, and not given to it.
        if "width" in str(error) and self.column is not None:
            self.column.padding(-1)


def later_errors(app: App) -> None:
    shown = Shown(app)

    def build(ui: Ui) -> None:
        log = Log(ui)
        shown.lines = ui.state("")
        shown.column = column = ui.column()
        is_wrong = ui.state(False)
        gone = ui.button()
        gone.destroy()
        # The mistake of a later value of a signal.
        row = ui.row().gap(is_wrong.map(lambda wrong: -1 if wrong else 2))
        status = ui.label().id("status").text("started")
        buttons = [
            button(ui, log, "wrong", lambda: column.gap(-1)),
            button(ui, log, "gone", lambda: gone.text("x")),
            button(ui, log, "signal", lambda: is_wrong.set(True)),
            # The error handler makes a mistake when it gets this one.
            button(ui, log, "inner", lambda: status.width(-2)),
            button(ui, log, "more", lambda: status.text("still here")),
        ]
        ui.window().id("main").child(
            column.children(buttons)
            .child(row)
            .child(status)
            .child(ui.label().id("errors").text(shown.lines))
            .child(log.label())
        )

    app.run(build)


def failing_handler(app: App) -> None:
    shown = Shown(app)

    def build(ui: Ui) -> None:
        log = Log(ui)
        shown.lines = ui.state("")
        did = ui.label().id("did")
        status = ui.label().id("status")

        def fail() -> None:
            did.text("before")
            raise RuntimeError("the handler fails")

        ui.window().id("main").child(
            ui.column()
            .child(button(ui, log, "fail", fail))
            .child(button(ui, log, "more", lambda: status.text("still here")))
            .children([did, status])
            .child(ui.label().id("errors").text(shown.lines))
            .child(log.label())
        )

    app.run(build)
