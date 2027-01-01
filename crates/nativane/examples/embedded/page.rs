//! The page, which knows nothing of where it is shown.

// snippet: page
use nativane::{Align, Ui, Window};

pub fn appearance(ui: Ui) -> Window {
    let name = ui.state(String::from("Default"));
    let saved = ui.state(String::from("Not saved yet"));
    let window = ui.window().id("main").title("Appearance");
    window.child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(ui.label().text("Name of the profile"))
            .child(
                ui.text_input()
                    .id("name")
                    .accessible_label("Name of the profile")
                    .value(name)
                    .on_change(move |text| name.set(text)),
            )
            .child(ui.checkbox().id("compact").text("Compact lists"))
            .child(
                ui.row()
                    .gap(8)
                    .align(Align::Center)
                    .child(
                        ui.button()
                            .id("save")
                            .text("Save")
                            .primary(true)
                            .on_click(move || saved.set(format!("Saved as {}", name.get()))),
                    )
                    .child(ui.label().id("saved").text(saved)),
            ),
    )
}
// end: page
