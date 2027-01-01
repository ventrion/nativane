// A number that the application and its user change.

// snippet: program
// The header of the platform comes first.
#if defined(_WIN32)
#include <nativane/win32.hpp>
#elif defined(__APPLE__)
#include <nativane/appkit.hpp>
#else
#include <nativane/gtk.hpp>
#endif
#include <nativane_sample.hpp>

#include <format>

int main()
{
    return nativane::app("dev.nativane.Sample").run([](nativane::ui ui) {
        auto amount = ui.state(3.0);
        auto number = nativane_sample::stepper(ui)
                          .id("number")
                          .accessible_label("Number")
                          .amount(amount)
                          .on_change([=](double now) { amount.set(now); });
        auto text = amount.map([](double now) { return std::format("The number is {}", now); });

        ui.window().id("main").title("Sample").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(number)
                .child(ui.label().id("shown").text(text))
                .child(ui.button().id("ten").text("Ten").on_click([=] { amount.set(10); }))
                .child(ui.button().id("reset").text("Reset").on_click([=] { number.reset(); })));
    });
}
// end: program
