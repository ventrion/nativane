// What was sold in each month, of which the user chooses one.

// The header of the platform comes first.
#if defined(_WIN32)
#include <nativane/win32.hpp>
#elif defined(__APPLE__)
#include <nativane/appkit.hpp>
#else
#include <nativane/gtk.hpp>
#endif
#include <nativane_canvas.hpp>

#include <format>
#include <string>
#include <vector>

// snippet: chart
using nativane_canvas::canvas, nativane_canvas::color, nativane_canvas::pen, nativane_canvas::rect;

struct month {
    std::string name;
    double sold;

    std::string words() const { return std::format("{}: {}", name, sold); }
    bool operator==(const month&) const = default;
};

void draw(pen& pen, const std::vector<month>& months)
{
    const double wide = pen.width() / months.size();
    double x = 0;
    for (const month& month : months) {
        const double high = pen.glide(month.name, month.sold, 0.2);
        const rect bar{x, 90 - high, wide - 8, high};
        const bool is_chosen = pen.part(month.name, month.words(), bar);
        pen.fill(is_chosen ? color::accent : color::muted).round_rect(bar, 3);
        pen.fill(color::text).text(x, 94, month.name);
        x += wide;
    }
}
// end: chart

int main()
{
    return nativane::app("dev.nativane.Chart").run([](nativane::ui ui) {
        auto months = ui.state(
            std::vector<month>{{"Jan", 40}, {"Feb", 65}, {"Mar", 82}, {"Apr", 54}});
        auto chosen = ui.state(std::string("Mar"));

        // snippet: chart
        auto chart = canvas(ui, months, draw)
                         .id("sales")
                         .value(chosen)
                         .on_change([=](std::string key) { chosen.set(key); })
                         .accessible_label("Sold in a month")
                         .width(268)
                         .height(112);
        // end: chart

        auto words = months.combine(chosen, [](const auto& months, const std::string& chosen) {
            for (const month& month : months)
                if (month.name == chosen)
                    return month.words();
            return std::string();
        });
        ui.window().id("main").title("Sales").child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(chart)
                .child(ui.label().id("words").text(words))
                .child(ui.button().id("halve").text("Halve").primary(true).on_click([=] {
                    months.update([](auto& all) {
                        for (month& month : all)
                            month.sold /= 2;
                    });
                })));
    });
}
