// The program of the guide "Show 3D": a crystal that the graphics card draws, and nodes that
// turn and paint it. What draws it is in C, in a file for each platform.

#include <nativane.hpp>

#include <array>
#include <cmath>
#include <functional>
#include <map>
#include <string>
#include <utility>

#include "solid.h"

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

// `on_turn` is called when the crystal has been turned, by the user or by itself. It lives as
// long as that.
widget make_solid(const char* name, std::function<void(double)> on_turn)
{
    using function = std::function<void(double)>;
    void* made = solid_new(
        name, [](void* data, double angle) { (*static_cast<function*>(data))(angle); },
        new function(std::move(on_turn)), [](void* data) { delete static_cast<function*>(data); });
    return static_cast<widget>(made);
}

const std::map<std::string, std::array<float, 3>> colors {
    { "Amber", { 1.0F, 0.62F, 0.16F } },
    { "Sea", { 0.13F, 0.62F, 0.8F } },
    { "Rose", { 0.9F, 0.3F, 0.45F } },
};

void build(nativane::ui ui)
{
    // snippet: angle
    auto angle = ui.state(20.0);
    // The user has turned it, or it has turned by itself.
    widget solid = make_solid("Crystal", [angle](double degrees) { angle.set(degrees); });
    // end: angle

    // snippet: host
    auto turns = ui.state(false);
    auto color = ui.state(std::string("Amber"));
    auto host = ui.native_host().id("solid").min_width(240).min_height(240).grow(1).content(solid);
    host.follow(angle, [solid](double degrees) { solid_show(solid, degrees); })
        .follow(color,
            [solid](const std::string& name) {
                auto [red, green, blue] = colors.at(name);
                solid_paint(solid, red, green, blue);
            })
        .follow(turns, [solid](bool is_on) { solid_turn(solid, is_on); });
    // end: host

    auto degrees = ui.label().id("degrees").text(angle.map(
        [](double turned) { return "Turned by " + std::to_string(std::lround(turned)) + "°"; }));
    auto slider = ui.slider()
                      .id("angle")
                      .accessible_label("Angle")
                      .maximum(360)
                      .value(angle)
                      .on_change([angle](double turned) { angle.set(turned); });
    auto check = ui.checkbox()
                     .id("turns")
                     .text("Turn by itself")
                     .checked(turns)
                     .on_change([turns](bool on) { turns.set(on); });
    auto select = ui.select()
                      .id("color")
                      .accessible_label("Color")
                      .options({ "Amber", "Sea", "Rose" })
                      .value(color)
                      .on_change([color](std::string name) { color.set(std::move(name)); });
    auto controls = ui.column().gap(12).width(180).child(degrees).child(slider).child(check).child(
        select);
    ui.window().id("main").title("A crystal").child(ui.row()
                                                        .padding(16)
                                                        .gap(16)
                                                        .align(nativane::align::stretch)
                                                        .child(host)
                                                        .child(controls));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.Guide3d").run(build);
}
