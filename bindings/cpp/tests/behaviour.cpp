// What the C++ binding does besides calling the library: who owns what, errors
// and exceptions, signals and threads. Each test runs an application and acts as
// the user with the functions that the library has for tests. A program that ends
// at the first failure; with AddressSanitizer it also finds what is not released.

#include <nativane.hpp>

#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <memory>
#include <optional>
#include <stdexcept>
#include <ranges>
#include <string>
#include <thread>
#include <vector>

#ifndef _WIN32
#include <sys/resource.h>
#include <sys/wait.h>
#endif
#include <unistd.h>

extern "C" {
// Does what a user does, such as "click". See crates/nativane-ffi/tests/c/support.h.
nva_status nva_test_perform(nva_node node, const char* action);
const char* nva_test_property(nva_node node, const char* name);
}

namespace {

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

#define CHECK_EQUAL(found, expected) check_equal(found, expected, __LINE__)

void check_equal(const std::string& found, const std::string& expected, int line)
{
    if (found == expected)
        return;
    std::fprintf(stderr, "%s:%d:\nfound:    %s\nexpected: %s\n", __FILE__, line, found.c_str(),
        expected.c_str());
    std::exit(1);
}

std::string text_of(nativane::label label)
{
    const std::string shown = nva_test_property(label.handle(), "text");
    // String("...")
    return shown.substr(8, shown.size() - 10);
}

void click(nativane::button button)
{
    if (nva_test_perform(button.handle(), "click") != NVA_OK) {
        std::fprintf(stderr, "no click: %s\n", nva_last_error_message());
        std::exit(1);
    }
}

using steps = std::vector<std::function<void()>>;

/// Runs one step in each turn, so that the effect of one is there for the next,
/// and then ends the application, also after one that throws.
void run_from(nativane::ui ui, std::shared_ptr<steps> all, std::size_t next)
{
    ui.post([=] {
        if (next == all->size())
            return ui.quit();
        // Afterwards, as the user can do nothing while work is waiting.
        const std::shared_ptr<void> then(nullptr, [=](void*) { run_from(ui, all, next + 1); });
        (*all)[next]();
    });
}

void run_steps(nativane::ui ui, steps all)
{
    // The user can act only on what the first turn has shown.
    all.insert(all.begin(), [] {});
    run_from(ui, std::make_shared<steps>(std::move(all)), 0);
}

/// "column.gap: ..." and so on, without the places.
using messages = std::shared_ptr<std::vector<std::string>>;

/// Runs an interface. All later errors go to the list that is returned.
template <class F>
messages run(F build)
{
    auto told = std::make_shared<std::vector<std::string>>();
    nativane::app app("org.example.Test");
    app.on_error([=](const nativane::error& error) {
        told->push_back(std::string(error.type()) + "." + error.method() + ": " + error.message());
    });
    CHECK(app.run(build) == 0);
    return told;
}

/// What `work` writes to stderr.
template <class F>
std::string printed(F work)
{
    std::fflush(stderr);
    std::FILE* const file = std::tmpfile();
    CHECK(file != nullptr);
    const int before = dup(STDERR_FILENO);
    dup2(fileno(file), STDERR_FILENO);
    work();
    std::fflush(stderr);
    dup2(before, STDERR_FILENO);
    close(before);
    std::rewind(file);
    std::string all;
    for (int c = std::fgetc(file); c != EOF; c = std::fgetc(file))
        all += static_cast<char>(c);
    std::fclose(file);
    return all;
}

/// Counts the copies of what a function has captured. On the heap, so that a use
/// after the release is found.
struct token {
    explicit token(std::shared_ptr<int> count) : live(std::move(count)), own(new int(1)) { ++*live; }
    token(const token& other) : live(other.live), own(new int(1)) { ++*live; }
    token(token&& other) noexcept : live(std::move(other.live)), own(std::move(other.own)) {}
    ~token()
    {
        if (live)
            --*live;
    }
    void use() const { CHECK(*own == 1); }

    std::shared_ptr<int> live;
    std::unique_ptr<int> own;
};

void handlers_are_released_once_and_never_while_they_run()
{
    auto live = std::make_shared<int>(0);
    auto told = run([=](nativane::ui ui) {
        auto button = ui.button();
        auto gone = ui.button();
        auto column = ui.column().children({button, gone});
        ui.window().child(column);
        {
            const token held(live);
            button.on_click([held] { held.use(); });
            CHECK(*live == 2);
        }
        CHECK(*live == 1);
        // Another one takes its place.
        button.on_click([] {});
        CHECK(*live == 0);
        gone.on_click([=, held = token(live)] {
            gone.on_click([] {});
            held.use();
            gone.destroy();
            held.use();
            CHECK(*live == 2);
        });
        // One that nobody shows is there until the end.
        ui.button().on_click([held = token(live)] {});
        CHECK(*live == 2);
        run_steps(ui, {[=] { click(gone); }, [=] { CHECK(*live == 1); }});
    });
    CHECK(told->empty());
    CHECK(*live == 0);
}

void what_can_only_be_moved_works()
{
    int sum = 0;
    auto told = run([&sum](nativane::ui ui) {
        auto button = ui.button().on_click([&sum, n = std::make_unique<int>(2)]() mutable {
            sum += (*n)++;
        });
        auto held = ui.state(std::make_unique<int>(5));
        auto label = ui.label().text(held.map(
            [](const std::unique_ptr<int>& n) { return n ? std::to_string(*n) : "none"; }));
        ui.window().child(ui.column().children({button, label}));
        ui.post([&sum, n = std::make_unique<int>(10)] { sum += *n; });
        run_steps(ui, {
                          [=] { click(button); },
                          [=] { click(button); },
                          [=] {
                              CHECK_EQUAL(text_of(label), "5");
                              held.set(nullptr);
                          },
                          [=] { CHECK_EQUAL(text_of(label), "none"); },
                      });
    });
    CHECK(told->empty());
    CHECK(sum == 15);
}

/// Signals are released when nothing needs them any more, also with a function
/// that holds other signals.
void signals_hold_no_cycle()
{
    auto live = std::make_shared<int>(0);
    run([=](nativane::ui ui) {
        auto count = ui.state(1);
        {
            auto twice = count.map([held = token(live)](int n) { return 2 * n; });
            CHECK(*live == 1);
            // Holds the signal that it reads, besides its value.
            auto more = twice.map([held = token(live), twice](int n) { return n + twice.get(); });
            CHECK(more.get() == 4);
            CHECK(*live == 2);
            count.set(2);
            CHECK(more.get() == 8);
        }
        CHECK(*live == 0);
        auto label = ui.label();
        label.text(count.map([held = token(live)](int n) { return std::to_string(n); }));
        // The property needs it.
        CHECK(*live == 1);
        label.text("set");
        CHECK(*live == 0);
        // A handler may hold the state that its own node follows.
        auto button = ui.button().enabled(count.map([](int n) { return n > 0; }));
        button.on_click([=, held = token(live)] { count.set(0); });
        ui.window().child(button);
        run_steps(ui, {});
    });
    CHECK(*live == 0);
}

struct plain {
    int n;
};

void a_value_needs_no_equality()
{
    run([](nativane::ui ui) {
        auto runs = std::make_shared<int>(0);
        auto counted = [=](const auto&) { return ++*runs; };
        auto equal = ui.state(1);
        auto of_equal = equal.map(counted);
        equal.set(1);
        CHECK(of_equal.get() == 1);

        auto list = ui.state(std::vector<plain>{{1}});
        auto of_list = list.map(counted);
        list.set({{1}});
        CHECK(of_list.get() == 3);
        list.update([](std::vector<plain>& all) { all.push_back({2}); });
        CHECK(of_list.get() == 4);
        CHECK(list.get().size() == 2);

        // It is equal to nothing, so each time counts.
        auto number = ui.state(std::nan(""));
        auto of_number = number.map(counted);
        number.set(std::nan(""));
        CHECK(of_number.get() == 6);
        ui.window();
        run_steps(ui, {});
    });
}

void values_arrive_as_they_are()
{
    run([](nativane::ui ui) {
        auto label = ui.label();
        auto row = ui.row();
        ui.window().child(row.child(label));
        auto property = [=](const char* name) { return nva_test_property(row.handle(), name); };

        label.text(std::string_view("abcdef").substr(1, 3));
        CHECK_EQUAL(text_of(label), "bcd");
        label.text(std::string("a\0b", 3));
        CHECK_EQUAL(text_of(label), "a\\0b");
        label.text(std::string_view());
        CHECK_EQUAL(text_of(label), "");
        // The signal keeps the text, not the pointer.
        char text[] = "one";
        auto kept = ui.state(text);
        text[0] = 'X';
        label.text(kept);
        CHECK_EQUAL(text_of(label), "one");

        row.width(120);
        CHECK_EQUAL(property("width"), "Length(Length(Some(120.0)))");
        row.width(0.5);
        CHECK_EQUAL(property("width"), "Length(Length(Some(0.5)))");
        row.width(nativane::length::auto_);
        CHECK_EQUAL(property("width"), "Length(Length(None))");
        row.padding(nativane::insets{.top = 1, .left = 4});
        CHECK_EQUAL(property("padding"),
            "Insets(Insets { top: 1.0, right: 0.0, bottom: 0.0, left: 4.0 })");
        row.padding(std::size_t(2));
        CHECK_EQUAL(property("padding"),
            "Insets(Insets { top: 2.0, right: 2.0, bottom: 2.0, left: 2.0 })");
        run_steps(ui, {});
    });
}

void run_tells_of_all_errors()
{
    nativane::app app("org.example.Test");
    nativane::run_error error;
    CHECK(!error);
    const int line = __LINE__;
    const int status = app.run(
        [](nativane::ui ui) {
            ui.row().gap(-1);
            ui.label().width(-1);
            const char* none = nullptr;
            ui.label().text(none);
        },
        error);
    CHECK(status == 1);
    CHECK(error && error.why() == nativane::run_error::reason::build);
    CHECK(error.errors().size() == 3);
    const nativane::error& first = error.errors()[0];
    CHECK_EQUAL(first.type(), "row");
    CHECK_EQUAL(first.method(), "gap");
    CHECK_EQUAL(first.message(), "property \"gap\" takes numbers >= 0, not -1");
    CHECK(first.where().line() == static_cast<unsigned>(line) + 3);
    CHECK_EQUAL(first.what(),
        std::string(__FILE__) + ":" + std::to_string(line + 3) + ": row.gap: " + first.message());
    // -1 is no other way to write `auto_`.
    CHECK_EQUAL(error.errors()[1].method(), "width");
    CHECK(error.errors()[1].message().ends_with("not -1"));
    CHECK_EQUAL(error.errors()[2].method(), "text");
    CHECK(error.thrown() == nullptr);

    // The same application can be run again, and an old error goes.
    CHECK(app.run(
              [](nativane::ui ui) {
                  ui.window();
                  run_steps(ui, {});
              },
              error)
        == 0);
    CHECK(!error);

    CHECK(app.run([](nativane::ui) {}, error) == 1);
    CHECK(error.why() == nativane::run_error::reason::no_window);
    CHECK(nativane::app("wrong").run([](nativane::ui) { CHECK(false); }, error) == 1);
    CHECK(error.why() == nativane::run_error::reason::start);
}

void after_the_end_nothing_works_and_nothing_breaks()
{
    std::optional<nativane::ui> late;
    std::optional<nativane::label> label;
    std::optional<nativane::state<int>> count;
    std::optional<nativane::signal<int>> twice;
    auto live = std::make_shared<int>(0);
    run([&](nativane::ui ui) {
        late = ui;
        label = ui.label();
        count = ui.state(4);
        twice = count->map([](int n) { return 2 * n; });
        // Comes too late to run.
        ui.window().child(*label).on_closed(
            [=] { CHECK(ui.post([held = token(live)] { CHECK(false); })); });
        run_steps(ui, {});
    });
    CHECK(*live == 0);
    CHECK(!late->post([held = token(live)] { CHECK(false); }));
    CHECK(*live == 0);
    const std::string all = printed([&] {
        CHECK(count->get() == 4 && twice->get() == 8);
        late->quit();
        label->text("late");
        count->set(5);
        auto lost = late->state(1);
        lost.set(2);
        CHECK(lost.get() == 1);
    });
    CHECK(count->get() == 4);
    CHECK(all.find("label.text: the application has ended") != std::string::npos);
    CHECK(all.find("state.set: the application has ended") != std::string::npos);
    CHECK(all.find("ui.state: the application has ended") != std::string::npos);
    CHECK(std::count(all.begin(), all.end(), '\n') == 3);
}

void other_threads_post()
{
    const auto here = std::this_thread::get_id();
    std::vector<int> got;
    std::thread worker;
    std::string wrong;
    std::atomic<int> computed{0};
    [[maybe_unused]] int refused = 0;
    auto live = std::make_shared<int>(0);
    auto told = run([&](nativane::ui ui) {
        auto label = ui.label().text("kept");
        ui.window().child(label);
        auto last = ui.state(0);
        // Long, so that it is on the heap, and a look at one that was replaced is
        // found.
        auto name = ui.state(std::string(100, 'a'));
        // Its last copy goes on the other thread.
        std::optional derived = last.map([held = token(live)](int n) { return n; });
        worker = std::thread([&, ui, label, last, name,
                                 derived = std::exchange(derived, {})]() mutable {
            derived.reset();
            std::optional<nativane::signal<std::string>> mapped, combined;
            // What only the thread of the application may do is refused, also
            // while that thread replaces the values.
            wrong = printed([&] {
                for (int n = 1; n <= 1000; ++n) {
                    CHECK(ui.post([&, n, last, name] {
                        CHECK(std::this_thread::get_id() == here);
                        got.push_back(n);
                        last.set(n);
                        name.set(std::string(100, static_cast<char>('a' + n % 26)));
                    }));
                    // A copy may be made and dropped anywhere.
                    const auto copy = name;
#ifdef __cpp_exceptions
                    try {
                        (void)copy.get();
                    } catch (const nativane::error& error) {
                        if (std::string(error.method()) == "get"
                            && error.message().starts_with("the application belongs to another"))
                            ++refused;
                    }
#endif
                    mapped = copy.map([&](const std::string& text) {
                        ++computed;
                        return text;
                    });
                    combined = name.combine(last, [&](const std::string& text, int) {
                        ++computed;
                        return text;
                    });
                }
                last.set(-1);
                last.update([](int& n) { n = -1; });
                ui.window();
            });
            ui.post([=, &live] {
                CHECK(last.get() == 1000);
                CHECK(*live == 0);
                // Signals without a value, which make no further errors.
                CHECK(mapped->handle() == 0 && combined->handle() == 0);
                label.text(*mapped).text(*combined);
                label.text(mapped->map([](const std::string& text) { return text; }));
                label.text(mapped->combine(name, [](const std::string& a, const std::string&) {
                    return a;
                }));
                CHECK_EQUAL(text_of(label), "kept");
                // Here, because on the other thread it would overtake what waits.
                ui.quit();
            });
            while (ui.post([] {}))
                std::this_thread::yield();
        });
    });
    worker.join();
    CHECK(got.size() == 1000 && got.front() == 1 && got.back() == 1000);
    CHECK(told->empty());
    CHECK(computed == 0);
    CHECK(wrong.find("signal.map: the application belongs to another thread") != std::string::npos);
    CHECK(wrong.find("signal.combine: ") != std::string::npos);
    CHECK(wrong.find("state.set: the application belongs to another thread") != std::string::npos);
    CHECK(wrong.find("state.update: ") != std::string::npos);
    CHECK(wrong.find("ui.window: ") != std::string::npos);
#ifdef __cpp_exceptions
    CHECK(refused == 1000);
    CHECK(std::count(wrong.begin(), wrong.end(), '\n') == 3003);
#else
    CHECK(std::count(wrong.begin(), wrong.end(), '\n') == 2003);
#endif
}

/// An application of another thread, where the platform allows one.
void signals_of_another_thread_are_not_read()
{
    run([](nativane::ui ui) {
        ui.window();
        auto name = ui.state(std::string("there"));
        std::thread([=] {
            std::atomic<int> computed{0};
            nativane::app app("org.example.Elsewhere");
            nativane::run_error error;
            const std::string all = printed([&] {
                app.run(
                    [&](nativane::ui own) {
                        own.window();
                        auto mine = own.state(1);
                        (void)mine.combine(name, [&](int, const std::string&) { return ++computed; });
                        (void)name.combine(mine, [&](const std::string&, int) { return ++computed; });
                        run_steps(own, {});
                    },
                    error);
            });
            // GTK has one thread for the whole process.
            if (error.why() == nativane::run_error::reason::start)
                return;
            CHECK(computed == 0);
            // The application of the first signal is this one, which is told.
            CHECK(error.errors().size() == 1);
            CHECK_EQUAL(error.errors()[0].method(), "combine");
            CHECK(all.find("signal.combine: the application belongs to another thread")
                != std::string::npos);
        }).join();
        run_steps(ui, {});
    });
}

#ifndef __cpp_exceptions

#ifdef _WIN32

int get_on_another_thread()
{
    // Without a dialog that waits for somebody.
    _set_abort_behavior(0, _WRITE_ABORT_MSG | _CALL_REPORTFAULT);
    return nativane::app("org.example.Test").run([](nativane::ui ui) {
        auto count = ui.state(1);
        std::thread([=] { (void)count.get(); }).join();
    });
}

#endif

/// There is no value that `get` could return, and nothing that it could throw.
void get_on_another_thread_ends_the_program()
{
    run([](nativane::ui ui) {
        ui.window();
        auto count = ui.state(1);
        int status = 0;
        const std::string all = printed([&] {
#ifdef _WIN32
            // This program again, which ends in `get_on_another_thread`.
            status = static_cast<int>(_spawnl(_P_WAIT, _pgmptr, "behaviour", "get", nullptr));
#else
            const pid_t child = fork();
            if (child == 0) {
                const rlimit none{0, 0};
                setrlimit(RLIMIT_CORE, &none);
                std::thread([=] { (void)count.get(); }).join();
                _exit(0);
            }
            if (waitpid(child, &status, 0) != child)
                status = 0;
#endif
        });
#ifdef _WIN32
        // That of `abort`.
        CHECK(status == 3);
#else
        CHECK(WIFSIGNALED(status) && WTERMSIG(status) == SIGABRT);
#endif
        CHECK(all.find("signal.get: the application belongs to another thread")
            != std::string::npos);
        run_steps(ui, {});
    });
}

#endif

/// The library would refuse to run an application there, and then to release it.
void run_is_refused_in_a_callback()
{
    int built = 0;
    int tried = 0;
    const auto try_to_run = [&] {
        nativane::app inner("org.example.Inner");
        nativane::run_error error;
        const int status = inner.run(
            [&](nativane::ui ui) {
                ++built;
                ui.window();
                ui.quit();
            },
            error);
        CHECK(status == 1);
        CHECK(error.why() == nativane::run_error::reason::start);
        CHECK(std::string(error.what()).find("in a callback") != std::string::npos);
        ++tried;
    };
    nativane::app app("org.example.Test");
    app.on_error([&](const nativane::error&) { try_to_run(); });
    CHECK(app.run([&](nativane::ui ui) {
        auto label = ui.label();
        // Its destructor runs when the handler that holds it is released.
        std::shared_ptr<void> at_release(nullptr, [&](void*) { try_to_run(); });
        auto button = ui.button().on_click([&, held = std::move(at_release)] { try_to_run(); });
        ui.window().child(ui.column().child(label).child(button));
        (void)ui.state(1).map([&](int n) {
            try_to_run();
            return n;
        });
        run_steps(ui, {
                          [=] { click(button); },
                          [&] { try_to_run(); },
                          [=] { button.on_click([] {}); },
                          [=] { label.width(-2); },
                      });
    }) == 0);
    // In the map, the handler, the posted function, the release and the handler
    // for errors.
    CHECK(tried == 5);
    CHECK(built == 0);

    // Outside of them it runs.
    nativane::run_error error;
    CHECK(nativane::app("org.example.Inner")
              .run(
                  [](nativane::ui ui) {
                      ui.window();
                      ui.quit();
                  },
                  error)
        == 0);
}

void lists_of_texts_arrive()
{
    const char* const none = nullptr;
    const auto told = run([=](nativane::ui ui) {
        auto select = ui.select();
        ui.window().child(select);
        const auto shows = [=](const std::string& texts) {
            const std::string shown = nva_test_property(select.handle(), "options");
            CHECK_EQUAL(shown, "Strings(Strings([" + texts + "]))");
        };
        const std::string made = "Letter";
        select.options({"A4", made, std::string("a\0b", 3)});
        shows(R"("A4", "Letter", "a\0b")");
        // Two pointers in braces are two texts, not where one begins and ends.
        const char* const first = "one";
        const char* const second = "two";
        select.options({{first, second}});
        shows(R"("one", "two")");
        select.options({});
        shows("");
        select.options(std::vector<const char*>{"one"});
        shows(R"("one")");
        select.options(std::array<std::string_view, 2>{"two", std::string_view("three").substr(1)});
        shows(R"("two", "hree")");
        std::vector<std::string> many;
        for (int i = 0; i < 5000; ++i)
            many.push_back("Option " + std::to_string(i));
        select.options(many | std::views::drop(4999));
        shows(R"("Option 4999")");
        auto kept = ui.state(std::vector<std::string>{"a", "b"});
        select.options(kept);
        shows(R"("a", "b")");
        // An error while the interface is built would keep it from running.
        ui.post([=] {
            select.options({"A4", "A4"});
            select.options(std::vector<const char*>{"A4", none});
            select.options({"A4", none});
            shows(R"("a", "b")");
            ui.quit();
        });
    });
    CHECK(told->size() == 3);
    const std::string null = "select.options: text number 1, counted from 0: the string is NULL";
    CHECK_EQUAL(told->at(1), null);
    CHECK_EQUAL(told->at(2), null);
}

/// A null pointer where text is to be is an error, as it is for `label.text`.
void text_must_be_there()
{
    const char* const none = nullptr;
    nativane::app app("org.example.Test");
    nativane::run_error error;
    int line = 0;
    const auto build = [&](nativane::ui ui) {
        ui.window();
        auto name = ui.state("kept");
        line = __LINE__;
        name.set(none);
        (void)ui.state(none);
        (void)ui.state<std::string>(none);
        (void)ui.state<const char*>(none);
        auto mapped = name.map([=](const std::string&) { return none; });
        auto combined
            = name.combine(name, [=](const std::string&, const std::string&) { return none; });
        CHECK(mapped.handle() == 0 && combined.handle() == 0);
        CHECK(name.get() == "kept");
    };
    CHECK(app.run(build, error) == 1);
    const std::vector<std::string> methods{"state.set", "ui.state", "ui.state", "ui.state",
        "signal.map", "signal.combine"};
    CHECK(error.errors().size() == methods.size());
    for (std::size_t i = 0; i < methods.size(); ++i) {
        const nativane::error& one = error.errors()[i];
        CHECK_EQUAL(std::string(one.type()) + "." + one.method(), methods[i]);
        CHECK_EQUAL(one.message(), "the string is NULL");
    }
    for (std::size_t i = 0; i < 4; ++i)
        CHECK(error.errors()[i].where().line() == static_cast<unsigned>(line) + 1 + i);

    // The same while the application runs.
    auto told = run([=](nativane::ui ui) {
        auto label = ui.label();
        ui.window().child(label);
        auto count = ui.state(0);
        auto some = count.map([=](int n) { return n == 1 ? none : "some"; });
        label.text(some);
        run_steps(ui, {
                          [=] {
                              auto made = ui.state(none);
                              CHECK(made.get().empty());
                              made.set("later");
                              CHECK(made.get() == "later");
                              made.set(none);
                              CHECK(made.get() == "later");
                          },
                          [=] { count.set(1); },
                          [=] { CHECK_EQUAL(text_of(label), "some"); },
                      });
    });
    CHECK(told->size() == 3);
    CHECK_EQUAL((*told)[0], "ui.state: the string is NULL");
    CHECK_EQUAL((*told)[1], "state.set: the string is NULL");
    CHECK_EQUAL((*told)[2], "signal.map: the string is NULL");
}

void signals_of_two_applications()
{
    nativane::app outer("org.example.Outer");
    nativane::run_error error;
    outer.run(
        [](nativane::ui one) {
            auto count = one.state(1);
            auto told = run([=](nativane::ui two) {
                CHECK(!(one == two));
                auto label = two.label().text("own");
                two.window().child(label);
                run_steps(two, {
                                   [=] {
                                       // Computed once, and an error.
                                       auto sum = count.combine(
                                           two.state(2), [](int a, int b) { return a + b; });
                                       CHECK(sum.get() == 3);
                                   },
                                   [=] { label.text(count.map([](int) { return "x"; })); },
                                   [=] { CHECK_EQUAL(text_of(label), "own"); },
                               });
            });
            CHECK(told->size() == 1);
            CHECK_EQUAL((*told)[0].substr(0, 11), "label.text:");
        },
        error);
    // That of `combine` belongs to the application of the first signal.
    CHECK(error.errors().size() == 1);
    CHECK_EQUAL(error.errors()[0].method(), "combine");
}

#ifdef __cpp_exceptions

/// Has nothing to say, not even an empty text.
struct speechless : std::exception {
    const char* what() const noexcept override { return nullptr; }
};

/// Throws when it is copied, if it says so.
struct fragile {
    fragile() = default;
    fragile(const fragile& other) : breaks(other.breaks)
    {
        if (*breaks)
            throw std::runtime_error("no copy");
    }
    fragile(fragile&&) = default;
    std::shared_ptr<bool> breaks = std::make_shared<bool>(false);
};

/// Its conversion to a text throws, if it says so.
struct fragile_text {
    bool breaks;
    operator std::string_view() const // NOLINT
    {
        if (breaks)
            throw std::runtime_error("no text");
        return "text";
    }
    bool operator==(const fragile_text&) const = default;
};

void exceptions_reach_the_error_handler()
{
    auto live = std::make_shared<int>(0);
    auto told = run([=](nativane::ui ui) {
        auto label = ui.label().text("before");
        auto throws = ui.button().on_click([=, held = token(live)] {
            label.text("changed");
            throw std::runtime_error("from a handler");
        });
        auto other = ui.button().on_click([] { throw 5; }); // NOLINT
        auto silent = ui.button().on_click([] { throw speechless(); });
        auto kind = ui.state(0);
        auto computed = kind.map([held = token(live)](int n) {
            if (n == 1)
                throw std::runtime_error("from map");
            return "value " + std::to_string(n);
        });
        auto follows = ui.label().text(computed);
        auto text = ui.state(fragile_text{false});
        auto converted = ui.label().text(text);
        auto value = ui.state(fragile());
        ui.window().child(ui.column().children({label, throws, other, silent, follows, converted}));
        run_steps(ui, {
                          [=] { click(throws); },
                          [=] {
                              CHECK_EQUAL(text_of(label), "changed");
                              click(other);
                          },
                          [=] { click(silent); },
                          [=] { kind.set(1); },
                          [=] {
                              // It keeps the value, and is computed at the next change.
                              CHECK_EQUAL(text_of(follows), "value 0");
                              CHECK(computed.get() == "value 0");
                              kind.set(2);
                          },
                          [=] {
                              CHECK_EQUAL(text_of(follows), "value 2");
                              text.set(fragile_text{true});
                          },
                          [=] {
                              CHECK_EQUAL(text_of(converted), "text");
                              ui.post([] { throw std::runtime_error("from post"); });
                          },
                          [=] {
                              auto breaks = value.get().breaks;
                              *breaks = true;
                              // Out of `update`, and so out of the function around.
                              ui.post([=] { value.update([](fragile&) { CHECK(false); }); });
                          },
                          [=] {
                              // No value at all, as the first one has failed.
                              auto none = kind.map([](int) -> int { throw std::runtime_error("first"); });
                              label.text("kept").visible(none.map([](int) { return false; }));
                              CHECK_EQUAL(text_of(label), "kept");
                              CHECK(none.handle() == 0);
                              none.get();
                              CHECK(false);
                          },
                      });
    });
    const std::vector<std::string> expected{
        "button.on_click: from a handler",
        "button.on_click: an exception that is not a std::exception",
        "button.on_click: an exception whose what() returns NULL",
        "signal.map: from map",
        "label.text: no text",
        "ui.post: from post",
        "ui.post: no copy",
        "signal.map: first",
    };
    for (std::size_t i = 0; i < expected.size() && i < told->size(); ++i)
        CHECK_EQUAL((*told)[i], expected[i]);
    // The last is that of `get`.
    CHECK(told->size() == expected.size() + 1);
    CHECK(told->back().find("there is no value") != std::string::npos);
    CHECK(*live == 0);
}

void an_exception_while_building_ends_the_start()
{
    nativane::app app("org.example.Test");
    nativane::run_error error;
    auto live = std::make_shared<int>(0);
    app.run(
        [=](nativane::ui ui) {
            ui.window().on_closed([held = token(live)] {});
            ui.row().gap(-1);
            // The first value counts as a mistake too.
            ui.label().text(ui.state(fragile_text{true}));
            throw std::invalid_argument("no file");
        },
        error);
    CHECK(*live == 0);
    CHECK(error.errors().size() == 2);
    CHECK_EQUAL(error.errors()[1].message(), "no text");
    const std::string what = error.what();
    CHECK(what.find("row.gap") < what.find("no text") && what.find("no text") < what.find("no file"));
    bool is_same = false;
    try {
        std::rethrow_exception(error.thrown());
    } catch (const std::invalid_argument&) {
        is_same = true;
    }
    CHECK(is_same);

    app.run([](nativane::ui) { throw speechless(); }, error);
    CHECK(std::string(error.what()).find("whose what() returns NULL") != std::string::npos);
}

void the_error_handler_may_fail_itself()
{
    int calls = 0;
    const std::string all = printed([&] {
        nativane::app app("org.example.Test");
        std::optional<nativane::column> column;
        app.on_error([&](const nativane::error&) {
            ++calls;
            column->gap(-3);
            throw std::runtime_error("even here");
        });
        CHECK(app.run([&](nativane::ui ui) {
            column = ui.column();
            auto throws = ui.button().on_click([] { throw std::runtime_error("one"); });
            ui.window().child(column->child(throws));
            run_steps(ui, {[=] { column->gap(-1); }, [=] { click(throws); }, [=] { ui.row(); }});
        }) == 0);
    });
    CHECK(calls == 2);
    std::size_t count = 0;
    for (auto at = all.find("even here"); at != std::string::npos; at = all.find("even here", at + 1))
        ++count;
    CHECK(count == 2);
    // Each mistake of the handler is printed once.
    count = 0;
    for (auto at = all.find("not -3"); at != std::string::npos; at = all.find("not -3", at + 1))
        ++count;
    CHECK(count == 2);
}

#endif

} // namespace

#define RUN(test)                     \
    do {                              \
        std::puts("  " #test);        \
        std::fflush(stdout);          \
        test();                       \
    } while (false)

int main(int count, char** arguments)
{
#if defined(_WIN32) && !defined(__cpp_exceptions)
    if (count > 1 && std::string(arguments[1]) == "get")
        return get_on_another_thread();
#endif
    (void)count;
    (void)arguments;
    RUN(handlers_are_released_once_and_never_while_they_run);
    RUN(what_can_only_be_moved_works);
    RUN(signals_hold_no_cycle);
    RUN(a_value_needs_no_equality);
    RUN(values_arrive_as_they_are);
    RUN(run_tells_of_all_errors);
    RUN(after_the_end_nothing_works_and_nothing_breaks);
    RUN(other_threads_post);
    RUN(signals_of_another_thread_are_not_read);
    RUN(run_is_refused_in_a_callback);
    RUN(lists_of_texts_arrive);
    RUN(text_must_be_there);
#ifndef __cpp_exceptions
    RUN(get_on_another_thread_ends_the_program);
#endif
    RUN(signals_of_two_applications);
#ifdef __cpp_exceptions
    RUN(exceptions_reach_the_error_handler);
    RUN(an_exception_while_building_ends_the_start);
    RUN(the_error_handler_may_fail_itself);
#endif
}
