// The first try of the program of the guide "Check an application", which splits
// a bill. It has two faults on purpose, which the guide finds.

#include <nativane.hpp>

#include <cstdio>
#include <cstdlib>
#include <string>

namespace {

double number(const std::string& text)
{
    return std::strtod(text.c_str(), nullptr);
}

std::string money(double amount)
{
    char text[64];
    std::snprintf(text, sizeof text, "Each pays %.2f", amount);
    return text;
}

void build(nativane::ui ui)
{
    auto amount = ui.state("40");
    auto people = ui.state("2");
    auto has_tip = ui.state(false);

    // snippet: share
    // A fault: every handler has to call this, and that of the tip does not.
    auto share = ui.state("");
    auto split = [=] {
        const double tip = has_tip.get() ? 1.1 : 1.0;
        share.set(money(number(amount.get()) * tip / number(people.get())));
    };
    split();
    // end: share

    // snippet: amount
    // A fault: the label beside the field does not name it.
    auto amount_field = ui.text_input()
                            .id("amount")
                            .grow(1)
                            .value(amount)
                            .on_change([=](const std::string& text) {
                                amount.set(text);
                                split();
                            });
    // end: amount
    auto people_field = ui.select()
                            .id("people")
                            .accessible_label("People")
                            .options({"1", "2", "3", "4"})
                            .value(people)
                            .on_change([=](const std::string& chosen) {
                                people.set(chosen);
                                split();
                            });
    auto tip = ui.checkbox()
                   .id("tip")
                   .text("Add 10% tip")
                   .checked(has_tip)
                   .on_change([=](bool is_on) { has_tip.set(is_on); });

    ui.window().id("main").title("Split the bill").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(ui.row()
                    .gap(8)
                    .align(nativane::align::center)
                    .child(ui.label().text("Amount"))
                    .child(amount_field))
            .child(ui.row()
                    .gap(8)
                    .align(nativane::align::center)
                    .child(ui.label().text("People"))
                    .child(people_field))
            .child(tip)
            .child(ui.label().id("share").text(share)));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideCheck").run(build);
}
