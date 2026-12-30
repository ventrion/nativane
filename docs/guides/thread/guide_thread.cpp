// The program of the guide "Work that takes long": it sends off 100 parcels.

#include <nativane.hpp>

#include <chrono>
#include <condition_variable>
#include <mutex>
#include <stop_token>
#include <string>
#include <thread>

namespace {

constexpr int parcels = 100;

// snippet: report
// What the thread may change, by posting to the thread of the application.
struct progress {
    nativane::state<double> sent;
    nativane::state<std::string> status;
    nativane::state<bool> is_running;
};
// end: report

// snippet: work
// Runs in the thread. It touches no node and no state itself: it posts.
void work(std::stop_token stop, nativane::ui ui, bool is_broken, progress report)
{
    std::mutex mutex;
    std::condition_variable_any waiting;
    std::unique_lock lock(mutex);
    std::string end = "All parcels are sent";
    for (int parcel = 1; parcel <= parcels; ++parcel) {
        // Stands for the real work. A request to stop ends the wait at once.
        waiting.wait_for(lock, stop, std::chrono::milliseconds(50), [] { return false; });
        if (stop.stop_requested()) {
            end = "Cancelled";
            break;
        }
        if (is_broken && parcel == 30) {
            end = "Failed: parcel 30 has no address";
            break;
        }
        // False once the application has ended.
        if (!ui.post([=] { report.sent.set(parcel); }))
            return;
    }
    ui.post([=] {
        report.is_running.set(false);
        report.status.set(end);
    });
}
// end: work

void build(nativane::ui ui, std::jthread& worker)
{
    // snippet: state
    auto sent = ui.state(0.0);
    auto status = ui.state("Ready");
    auto is_running = ui.state(false);
    auto is_broken = ui.state(false);
    // end: state

    // snippet: start
    auto start = ui.button()
                     .id("start")
                     .text("Send parcels")
                     .primary(true)
                     .enabled(is_running.map([](bool running) { return !running; }))
                     .on_click([=, &worker] {
                         sent.set(0);
                         status.set("Sending");
                         is_running.set(true);
                         // The thread before this one has ended. This joins it.
                         worker = std::jthread(
                             work, ui, is_broken.get(), progress{sent, status, is_running});
                     });
    // end: start

    // snippet: cancel
    auto cancel = ui.button().id("cancel").text("Cancel").enabled(is_running).on_click([&worker] {
        // Only asks: the thread reports when it has stopped.
        worker.request_stop();
    });
    // end: cancel

    // snippet: window
    auto bar = ui.progress_bar()
                   .id("progress")
                   .accessible_label("Parcels sent")
                   .maximum(parcels)
                   .value(sent);
    auto broken = ui.checkbox()
                      .id("broken")
                      .text("Lose an address")
                      .checked(is_broken)
                      .on_change([=](bool is_on) { is_broken.set(is_on); });
    ui.window().id("main").title("Parcels").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(broken)
            .child(bar)
            .child(ui.label().id("status").text(status))
            .child(ui.row().gap(8).child(start).child(cancel)));
    // end: window
}

} // namespace

int main()
{
    // snippet: main
    // It lives longer than the interface. Its destructor, at the end of `main`,
    // asks the thread to stop and waits for it.
    std::jthread worker;
    return nativane::app("dev.nativane.GuideThread").run(
        [&](nativane::ui ui) { build(ui, worker); });
    // end: main
}
