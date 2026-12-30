"""The program of the guide "Check an application": it splits a bill.

This is how it is after the guide has repaired `guide_check_first`.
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
    # The tip is an input of the signal, so a click on it computes anew.
    share = amount.combine(
        people, lambda amount, people: number(amount) / number(people)
    ).combine(
        has_tip,
        lambda share, has_tip: f"Each pays {share * (1.1 if has_tip else 1.0):.2f}",
    )
    # end: share

    # snippet: amount
    amount_field = (
        ui.text_input()
        .id("amount")
        .accessible_label("Amount")
        .grow(1)
        .value(amount)
        .on_change(amount.set)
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
