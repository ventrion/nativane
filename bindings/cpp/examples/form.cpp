// A form: the state follows what the user enters, and the interface follows the
// state.

#include <nativane.hpp>

#include <string>

namespace {

std::string trimmed(const std::string& text)
{
    const auto start = text.find_first_not_of(" \t");
    if (start == std::string::npos)
        return "";
    return text.substr(start, text.find_last_not_of(" \t") - start + 1);
}

bool is_complete(const std::string& name, bool accepted)
{
    return !trimmed(name).empty() && accepted;
}

nativane::text_input name_field(nativane::ui ui, nativane::state<std::string> name)
{
    return ui.text_input()
        .id("name")
        .accessible_label("Name")
        .placeholder("Your name")
        .value(name)
        .on_change([=](std::string text) { name.set(text); })
        .focus();
}

nativane::child terms(nativane::ui ui, nativane::state<bool> accepted)
{
    return ui.checkbox()
        .id("terms")
        .text("I accept the terms")
        .checked(accepted)
        .on_change([=](bool is_checked) { accepted.set(is_checked); });
}

void build(nativane::ui ui)
{
    auto name = ui.state("");
    auto accepted = ui.state(false);
    auto result = ui.state("");

    // Enter in the text field does the same as the button.
    auto submit = [=] {
        if (is_complete(name.get(), accepted.get()))
            result.set("Welcome, " + trimmed(name.get()) + "!");
    };

    ui.window().id("main").title("Sign up").width(320).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(name_field(ui, name).on_submit(submit))
            .child(terms(ui, accepted))
            .child(ui.button()
                       .id("submit")
                       .text("Sign up")
                       .align_self(nativane::align_self::end)
                       .enabled(name.combine(accepted, is_complete))
                       .on_click(submit))
            .child(ui.label().id("result").text(result)));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.Form").run(build);
}
