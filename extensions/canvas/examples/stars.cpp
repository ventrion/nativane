// A rating with stars.

// The header of the platform comes first.
#if defined(_WIN32)
#include <nativane/win32.hpp>
#elif defined(__APPLE__)
#include <nativane/appkit.hpp>
#else
#include <nativane/gtk.hpp>
#endif
#include <nativane_canvas.hpp>

#include <algorithm>
#include <cmath>
#include <numbers>
#include <string>
#include <vector>

using nativane_canvas::canvas, nativane_canvas::color, nativane_canvas::pen;

nativane_canvas::point corner(int star, int n)
{
    const double angle = (n * 36 - 90) * std::numbers::pi / 180;
    const double radius = n % 2 == 1 ? 4.8 : 10.5;
    return {28 * star + 12 + radius * std::cos(angle), 12.6 + radius * std::sin(angle)};
}

std::string in_words(int stars)
{
    return std::to_string(stars) + (stars == 1 ? " star" : " stars");
}

void draw(pen& pen, int rating)
{
    const double filled = pen.glide("filled", rating, 0.2);
    for (int star = 0; star < 5; ++star) {
        pen.part(std::to_string(star + 1), in_words(star + 1), {28.0 * star, 0, 28, 26});
        std::vector<nativane_canvas::point> points;
        for (int n = 0; n < 10; ++n)
            points.push_back(corner(star, n));
        const double full = std::clamp(filled - star, 0.0, 1.0);
        pen.fill(color::accent.opacity(full)).polygon(points);
        pen.stroke(color::accent, 1.5).polygon(points);
    }
}

int main()
{
    return nativane::app("dev.nativane.Stars").run([](nativane::ui ui) {
        auto rating = ui.state(3);
        auto is_open = ui.state(true);
        auto stars = canvas(ui, rating, draw)
                         .id("rating")
                         .value(rating.map([](int stars) { return std::to_string(stars); }))
                         .on_change([=](std::string key) { rating.set(std::stoi(key)); })
                         .accessible_label("Rating")
                         .enabled(is_open)
                         .width(140)
                         .height(26);

        ui.window().id("main").title("Stars").width(240).child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(stars)
                .child(ui.label().id("words").text(rating.map(in_words)))
                .child(ui.button().id("none").text("None").on_click([=] { rating.set(0); }))
                .child(ui.checkbox().id("open").text("Open").checked(is_open).on_change(
                    [=](bool is) { is_open.set(is); })));
    });
}
