"""The first try of the program of the guide "Check an application".

It splits a bill, and has two faults on purpose, which the guide finds.
"""

from nativane import Align, App, Ui


def number(text: str) -> float:
    try:
        return float(text)
    except ValueError:
        return 0.0


def build(ui: Ui) -> None:
    amount = ui.state("40")
    people = ui.state("2")
    has_tip = ui.state(False)

    # snippet: share
    # A fault: the tip is only read here, so a click on it computes nothing.
    def pays(amount: str, people: str) -> str:
        tip = 1.1 if has_tip.get() else 1.0
        return f"Each pays {number(amount) * tip / number(people):.2f}"

    share = amount.combine(people, pays)
    # end: share

    # snippet: amount
    # A fault: the label beside the field does not name it.
    amount_field = (
        ui.text_input().id("amount").grow(1).value(amount).on_change(amount.set)
    )
    # end: amount
    people_field = (
        ui.select()
        .id("people")
        .accessible_label("People")
        .options(["1", "2", "3", "4"])
        .value(people)
        .on_change(people.set)
    )
    tip = (
        ui.checkbox()
        .id("tip")
        .text("Add 10% tip")
        .checked(has_tip)
        .on_change(has_tip.set)
    )

    ui.window().id("main").title("Split the bill").width(360).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(ui.label().text("Amount"))
            .child(amount_field)
        )
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(ui.label().text("People"))
            .child(people_field)
        )
        .child(tip)
        .child(ui.label().id("share").text(share))
    )


if __name__ == "__main__":
    App("dev.nativane.GuideCheck").run(build)
