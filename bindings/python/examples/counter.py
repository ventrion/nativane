"""A counter."""

from nativane import Align, App, Justify, Ui


def build(ui: Ui) -> None:
    count = ui.state(0)

    ui.window().id("main").title("Counter").width(280).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(ui.label().id("count").text(count.map(lambda n: f"Count: {n}")))
        .child(
            ui.row()
            .gap(8)
            .justify(Justify.END)
            .child(ui.button().id("reset").text("Reset").on_click(lambda: count.set(0)))
            .child(
                ui.button()
                .id("increment")
                .text("Increment")
                .on_click(lambda: count.update(lambda n: n + 1))
            )
        )
    )


if __name__ == "__main__":
    App("dev.nativane.Counter").run(build)
