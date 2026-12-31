// A window in the window of another program: how it starts and ends, and the errors with
// the line of the application. What holds for the library alone is tested in C.
#if defined(GTK)
#include <nativane/gtk.hpp>
#elif defined(WIN32_BACKEND)
#define NOMINMAX
#include <windows.h>

#include <nativane/win32.hpp>
#else
#import <AppKit/AppKit.h>

#include <nativane/appkit.hpp>
#endif

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <utility>
#include <vector>

#include "around.hpp"

extern "C" nva_status nva_test_perform(nva_node node, const char* action);

namespace {

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

template <class F>
void loop_until(F&& holds)
{
    const auto since = std::chrono::steady_clock::now();
    while (!holds()) {
        CHECK(std::chrono::steady_clock::now() - since < std::chrono::seconds(20));
        pass();
    }
}

struct page {
    nativane::app app{"org.example.Page"};
    std::vector<std::string> errors;
    std::optional<nativane::button> button;
    std::optional<nativane::window> window;
    int clicks = 0;
    int closed = 0;

    page()
    {
        app.on_error([this](const nativane::error& error) { errors.emplace_back(error.what()); });
    }

    /// Started, in a window of the program.
    nativane::running start(around& place)
    {
        return app.start([this, &place](nativane::ui ui) {
            button = ui.button().text("Save").on_click([this] { ++clicks; });
            window = ui.window().child(*button).on_closed([this] { ++closed; });
            auto* const widget = window->widget();
            CHECK(widget != nullptr && widget == window->widget());
            place.put(widget);
        });
    }

    void click()
    {
        const int before = clicks;
        loop_until([this] { return nva_test_perform(button->handle(), "click") == NVA_OK; });
        loop_until([this, before] { return clicks > before; });
        errors.clear(); // Those of clicks that came before the page was shown.
    }
};

void the_end_of_the_handle_ends_it()
{
    around place;
    page one;
    {
        nativane::running running = one.start(place);
        CHECK(running && running.is_running());
        one.click();
        nativane::running moved = std::move(running);
        CHECK(!running && moved.is_running());
        CHECK(one.closed == 0);
    }
    CHECK(one.closed == 1);

    page other;
    nativane::running running = other.start(place);
    running.quit();
    CHECK(other.closed == 1 && !running);
    running.quit();
    // The one before it ends as another one takes its place.
    page third, fourth;
    running = third.start(place);
    running = fourth.start(place);
    CHECK(third.closed == 1 && fourth.closed == 0 && running);
    running.quit();
    CHECK(fourth.closed == 1);
}

void it_ends_with_the_window_around()
{
    std::optional<around> place(std::in_place);
    page one;
    nativane::running running = one.start(*place);
    one.click();
    place.reset();
    loop_until([&] { return !running; });
    CHECK(one.closed == 1);

    // Without a handle, too.
    place.emplace();
    page other;
    other.start(*place).detach();
    other.click();
    CHECK(other.closed == 0);
    place.reset();
    loop_until([&] { return other.closed == 1; });
}

void a_handler_or_a_thread_quits()
{
    around place;
    page one;
    nativane::running running = one.start(place);
    one.button->on_click([&] {
        ++one.clicks;
        running.quit();
        CHECK(running && one.closed == 0);
    });
    one.click();
    loop_until([&] { return !running; });
    CHECK(one.closed == 1);

    page other;
    running = other.start(place);
    std::thread([moved = std::move(running)]() mutable { moved.quit(); }).join();
    loop_until([&] { return other.closed == 1; });
}

void errors_say_where()
{
    around place;
    page one;
    nativane::run_error error;
    int line = 0;
    nativane::running running = one.app.start(
        [&](nativane::ui ui) {
            auto window = ui.window().child(ui.label());
            window.child(ui.label()); line = __LINE__;
        },
        error);
    CHECK(!running && error.why() == nativane::run_error::reason::build);
    CHECK(error.errors().size() == 1);
    CHECK(std::string_view(error.errors()[0].what()).find(
              "embedded.cpp:" + std::to_string(line)) != std::string_view::npos);
#ifdef __cpp_exceptions
    // What the function that builds throws does not leave `start`.
    running = one.app.start(
        [](nativane::ui ui) {
            ui.window();
            throw std::runtime_error("no settings");
        },
        error);
    CHECK(!running && error.why() == nativane::run_error::reason::build);
    CHECK(error.errors().empty() && error.thrown() != nullptr);
    CHECK(std::string_view(error.what()).find("no settings") != std::string_view::npos);
#endif
    running = one.app.start([](nativane::ui) {}, error);
    CHECK(!running && error.why() == nativane::run_error::reason::no_window);
    running = nativane::app("Page").start([](nativane::ui) {}, error);
    CHECK(!running && error.why() == nativane::run_error::reason::start);

    // One that is started in a handler, and cannot be.
    running = one.start(place);
    CHECK(one.errors.empty());
    page other;
    one.button->on_click([&] {
        ++one.clicks;
        nativane::running wrong = other.app.start(
            [](nativane::ui ui) { ui.window().child(ui.label()).child(ui.label()); }, error);
        CHECK(!wrong && error.why() == nativane::run_error::reason::build);
        other.start(place).detach();
    });
    one.click();
    CHECK(one.errors.empty() && other.errors.empty());
    other.click();

    // Too late for a widget: it was given up.
    running.quit();
    page late;
    std::optional<nativane::window> shown;
    running = late.app.start([&](nativane::ui ui) { shown = ui.window().child(ui.label()); });
    CHECK(shown->widget() == nullptr); line = __LINE__;
    CHECK(late.errors.size() == 1);
    CHECK(late.errors[0].find("window.widget") != std::string::npos);
    CHECK(late.errors[0].find("embedded.cpp:" + std::to_string(line)) != std::string::npos);
}

} // namespace

int main()
{
    begin();
    the_end_of_the_handle_ends_it();
    it_ends_with_the_window_around();
    a_handler_or_a_thread_quits();
    errors_say_where();
}
