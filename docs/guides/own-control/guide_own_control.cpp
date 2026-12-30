// The program of the guide "A control of your own": a rating with stars that the
// application draws itself. The control is in C, in a file for each platform.

#include <nativane.hpp>

#include <functional>
#include <string>
#include <utility>

#include "stars.h"

// snippet: platforms
// What the content of a native_host is.
#if defined(_WIN32)
#include <windows.h>

#include <nativane/win32.hpp>
using widget = HWND;
#elif defined(__APPLE__)
#include <nativane/appkit.hpp>
using widget = NSView*;
#else
#include <nativane/gtk.hpp>
using widget = GtkWidget*;
#endif
// end: platforms

namespace {

// snippet: wrapper
// `on_change` is called when the user has changed the value. It lives as long as the control.
widget make_stars(const char* name, std::function<void(int)> on_change)
{
    using function = std::function<void(int)>;
    void* made = stars_new(
        name, [](void* data, int value) { (*static_cast<function*>(data))(value); },
        new function(std::move(on_change)), [](void* data) { delete static_cast<function*>(data); });
    return static_cast<widget>(made);
}
// end: wrapper

// What a number of stars is called.
std::string in_words(int stars)
{
    if (stars == 0)
        return "No stars";
    return std::to_string(stars) + (stars == 1 ? " star" : " stars");
}

void build(nativane::ui ui)
{
    // snippet: rating
    auto rating = ui.state(3);
    // The control has changed by itself when it calls this.
    widget stars = make_stars("Rating", [rating](int value) { rating.set(value); });
    // end: rating

    // snippet: menu
    // What the user can do with the mouse and the keys, an agent does with these.
    auto menu = ui.menu();
    for (int value = 0; value <= 5; value++)
        menu.child(ui.menu_item()
                       .id("rate-" + std::to_string(value))
                       .text(in_words(value))
                       .on_click([rating, value] { rating.set(value); }));
    // end: menu

    // snippet: host
    auto is_locked = ui.state(false);
    auto host = ui.native_host()
                    .id("stars")
                    .enabled(is_locked.map([](bool is_on) { return !is_on; }))
                    .context_menu(menu)
                    .content(stars);
    // Every change gets to the control through these, wherever it comes from.
    host.follow(rating, [stars](int value) { stars_show(stars, value); })
        .follow(is_locked, [stars](bool is_on) { stars_enable(stars, !is_on); });
    // end: host

    auto lock = ui.checkbox()
                    .id("locked")
                    .text("Keep this rating")
                    .checked(is_locked)
                    .on_change([is_locked](bool on) { is_locked.set(on); });
    auto clear = ui.button().id("clear").text("Clear").on_click([rating] { rating.set(0); });
    auto row = ui.row()
                   .gap(12)
                   .align(nativane::align::center)
                   .child(host)
                   .child(ui.label().id("rating").text(rating.map(in_words)));
    ui.window()
        .id("main")
        .title("Rate a film")
        .width(320)
        .child(ui.column()
                   .padding(16)
                   .gap(12)
                   .child(ui.label().text("Metropolis (1927)"))
                   .child(row)
                   .child(lock)
                   .child(clear));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideOwnControl").run(build);
}
