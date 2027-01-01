// The page, which knows nothing of where it is shown.
#pragma once

#include <nativane.hpp>

#include <string>

// snippet: page
inline nativane::window appearance(nativane::ui ui)
{
    using enum nativane::align;
    auto name = ui.state("Default");
    auto saved = ui.state("Not saved yet");
    return ui.window().id("main").title("Appearance").child(
        ui.column().padding(16).gap(12).align(stretch).children({
            ui.label().text("Name of the profile"),
            ui.text_input()
                .id("name")
                .accessible_label("Name of the profile")
                .value(name)
                .on_change([=](const std::string& text) { name.set(text); }),
            ui.checkbox().id("compact").text("Compact lists"),
            ui.row().gap(8).align(center).children({
                ui.button().id("save").text("Save").primary(true).on_click(
                    [=] { saved.set("Saved as " + name.get()); }),
                ui.label().id("saved").text(saved)})}));
}
// end: page
