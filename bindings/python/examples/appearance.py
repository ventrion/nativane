"""The page of the example `embedded`, which knows nothing of where it is shown."""

# snippet: page
from nativane import Align, Ui, Window


def appearance(ui: Ui) -> Window:
    name = ui.state("Default")
    saved = ui.state("Not saved yet")
    return (
        ui.window()
        .id("main")
        .title("Appearance")
        .child(
            ui.column()
            .padding(16)
            .gap(12)
            .align(Align.STRETCH)
            .child(ui.label().text("Name of the profile"))
            .child(
                ui.text_input()
                .id("name")
                .accessible_label("Name of the profile")
                .value(name)
                .on_change(name.set)
            )
            .child(ui.checkbox().id("compact").text("Compact lists"))
            .child(
                ui.row()
                .gap(8)
                .align(Align.CENTER)
                .child(
                    ui.button()
                    .id("save")
                    .text("Save")
                    .primary(True)
                    .on_click(lambda: saved.set(f"Saved as {name.get()}"))
                )
                .child(ui.label().id("saved").text(saved))
            )
        )
    )


# end: page
