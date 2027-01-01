"""A number that the application and its user change."""

# snippet: program
from nativane import App, Ui
from nativane_sample import stepper


def build(ui: Ui) -> None:
    amount = ui.state(3.0)
    number = (
        stepper(ui)
        .id("number")
        .accessible_label("Number")
        .amount(amount)
        .on_change(amount.set)
    )
    text = amount.map(lambda now: f"The number is {now:g}")

    ui.window().id("main").title("Sample").width(280).child(
        ui.column()
        .padding(16)
        .gap(12)
        .child(number)
        .child(ui.label().id("shown").text(text))
        .child(ui.button().id("ten").text("Ten").on_click(lambda: amount.set(10)))
        .child(ui.button().id("reset").text("Reset").on_click(number.reset))
    )


if __name__ == "__main__":
    App("dev.nativane.Sample").run(build)
# end: program
