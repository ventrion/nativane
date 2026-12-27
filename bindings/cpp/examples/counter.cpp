// A counter.

#include <nativane.hpp>

#include <string>

int main()
{
    return nativane::app("dev.nativane.Counter").run([](nativane::ui ui) {
        auto count = ui.state(0);

        ui.window().id("main").title("Counter").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(nativane::align::stretch)
                .child(ui.label().id("count").text(
                    count.map([](int n) { return "Count: " + std::to_string(n); })))
                .child(
                    ui.row()
                        .gap(8)
                        .justify(nativane::justify::end)
                        .child(ui.button().id("reset").text("Reset").on_click([=] {
                            count.set(0);
                        }))
                        .child(ui.button().id("increment").text("Increment").on_click([=] {
                            count.update([](int& n) { n += 1; });
                        }))));
    });
}
