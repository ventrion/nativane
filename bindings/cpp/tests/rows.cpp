// The rows of a list: who owns what, what a wrong result of the function says, and
// what it may do. The tests of the binding for Rust are the model:
// crates/nativane/tests/list.rs.

#include <nativane.hpp>

#include <algorithm>
#include <cstddef>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <utility>
#include <vector>

#include "support.hpp"

namespace {

struct task {
    std::string key;
    std::string title;

    /// As many programs compare their records: by what names them. The library never asks.
    [[maybe_unused]] friend bool operator==(const task& a, const task& b) { return a.key == b.key; }
};

std::vector<task> tasks_up_to(int count)
{
    std::vector<task> all;
    for (int n = 0; n < count; ++n)
        all.push_back({std::to_string(n), "t" + std::to_string(n)});
    return all;
}

/// An application with a list, 100 high with rows of 20, of which the rows in view
/// are labels.
struct scene {
    nativane::ui ui;
    nativane::records<task> tasks;
    nativane::list list;
    messages told;
    nativane::window window;

    /// The texts of the rows in view, such as `a b ?`.
    std::string shown() const
    {
        // "3 rows, 0-3 in view, 0=a, 1=b, 2=?"
        const std::string rows = nva_test_rows(list.handle());
        std::string all;
        for (auto at = rows.find("in view"); (at = rows.find(", ", at)) != std::string::npos;) {
            at += 2;
            const std::string row = rows.substr(at, rows.find(", ", at) - at);
            all += all.empty() ? "" : " ";
            all += row.substr(row.find('=') + 1);
        }
        return all;
    }

    /// The errors since the last look, one on each line.
    std::string errors() const
    {
        std::string all;
        for (const std::string& one : *told)
            all += one + "\n";
        told->clear();
        return all;
    }
};

auto titles(nativane::ui ui)
{
    return [=](nativane::signal<task> item) {
        return ui.label().text(item.map([](const task& t) { return t.title; }));
    };
}

/// Runs the steps that `build` returns, with a list of `count` tasks without rows.
template <class F>
void run_list(int count, F build)
{
    auto told = std::make_shared<std::vector<std::string>>();
    nativane::app app("org.example.Test");
    app.on_error([=](const nativane::error& error) {
        CHECK_EQUAL(error.where().file_name(), __FILE__);
        told->push_back(std::string(error.type()) + "." + error.method() + ": " + error.message());
    });
    CHECK(app.run([=](nativane::ui ui) {
        auto tasks = ui.records(tasks_up_to(count), &task::key);
        auto list = ui.list();
        list.row_height(20).height(100);
        auto window = ui.window();
        window.child(list);
        run_steps(ui, build(scene{ui, tasks, list, told, window}));
    }) == 0);
    for (const std::string& one : *told)
        std::fprintf(stderr, "not expected: %s\n", one.c_str());
    CHECK(told->empty());
}

void rows_follow_their_records()
{
    run_list(3, [](scene at) {
        auto tasks = at.tasks;
        auto built = std::make_shared<int>(0);
        auto first = std::make_shared<std::optional<nativane::signal<task>>>();
        at.list.records(tasks, [=, ui = at.ui](nativane::signal<task> item) {
            ++*built;
            if (item.get().key == "0")
                *first = item;
            return titles(ui)(item);
        });
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "t0 t1 t2");
                tasks.update("1", [](task& t) { t.title = "one"; });
            },
            [=] {
                CHECK_SHOWN(at.shown(), "t0 one t2");
                // Equal to the one before, as far as `==` can tell.
                tasks.put({"2", "two"});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "t0 one two");
                tasks.sort_by([](const task& a, const task& b) { return a.title < b.title; });
            },
            [=] {
                CHECK_SHOWN(at.shown(), "one t0 two");
                // The rows have moved, and none was built again.
                CHECK(*built == 3);
                tasks.insert(0, {"n", "new"});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "new one t0 two");
                CHECK((*first)->get().title == "t0");
                tasks.update("0", [](task& t) { t.title = "zero"; });
            },
            [=] {
                CHECK((*first)->get().title == "zero");
                CHECK(tasks.remove("0"));
            },
            [=] {
                CHECK_SHOWN(at.shown(), "new one two");
                // What has held on to the signal of a row keeps its last value.
                CHECK((*first)->get().title == "zero");
                tasks.set({{"x", "ex"}, {"n", "old"}});
            },
            [=] { CHECK_SHOWN(at.shown(), "ex old"); },
        };
    });
}

void a_row_may_be_any_node_and_reads_its_record()
{
    run_list(2, [](scene at) {
        auto tasks = at.tasks;
        auto toggled = std::make_shared<std::string>();
        at.list.records(tasks, [=, ui = at.ui](nativane::signal<task> item) -> nativane::child {
            if (item.get().key == "1")
                return ui.label().text(item.map([](const task& t) { return t.title; }));
            return ui.checkbox()
                .text(item.map([](const task& t) { return t.title; }))
                .on_change([=](bool) {
                    *toggled = item.get().title;
                    tasks.update(item.get().key, [](task& t) { t.title += "!"; });
                });
        });
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "t0 t1");
                perform(nva_test_child(at.list.handle(), 0), "toggle");
            },
            [=] {
                CHECK_EQUAL(*toggled, "t0");
                CHECK_SHOWN(at.shown(), "t0! t1");
                // A handler of a row may give the list other rows, and its own goes.
                at.list.records(tasks, titles(at.ui));
                at.list.scroll_to("1");
            },
            [=] { CHECK_SHOWN(at.shown(), "t0! t1"); },
        };
    });
}

void what_a_row_makes_goes_with_it()
{
    auto live = std::make_shared<int>(0);
    auto built = std::make_shared<int>(0);
    run_list(100'000, [=](scene at) {
        auto tasks = at.tasks;
        at.list.row_height(2).height(400);
        at.list.records(tasks, [=, ui = at.ui, one = token(live)](nativane::signal<task> item) {
            ++*built;
            // Held by a signal of the row, by a handler, and by a signal that is
            // made for the row and bound to nothing.
            auto title = item.map([mine = token(live)](const task& t) { return t.title; });
            (void)item.map([mine = token(live)](const task& t) { return t.key; });
            return ui.button().text(title).on_click([mine = token(live), item] { mine.use(); });
        });
        auto next = std::make_shared<int>(0);
        return steps{
            [=] {
                if (*built >= 3'000)
                    return;
                // Another part of the list each time. A turn builds some rows only. Drawing a
                // new button takes macOS 26 some milliseconds, so there are not more.
                *next = (*next + 997) % 100'000;
                CHECK(*next != 0);
                at.list.scroll_to(std::to_string(*next));
                step_runs_again = true;
            },
            [=] {
                // The one of the function, and two for each row that is there: about
                // 200 in view and as many on each side.
                CHECK(*built >= 3'000);
                CHECK(*live > 1 && *live <= 2'001);
                at.list.records(tasks, titles(at.ui));
            },
            [] {},
            [] {},
            [] {},
            [] {},
            [] {},
            [=] {
                // Those of the old rows have gone with them, with the function.
                CHECK(*live == 0);
                at.list.records(tasks, [=, ui = at.ui](nativane::signal<task> item) {
                    return ui.button().on_click([mine = token(live), item] { mine.use(); });
                });
            },
            [=] {
                CHECK(*live > 0);
                at.list.destroy();
            },
        };
    });
    CHECK(*live == 0);
}

void a_row_that_changes_something_is_refused()
{
    run_list(1, [](scene at) {
        auto tasks = at.tasks;
        auto count = at.ui.state(0);
        at.list.records(tasks, [=, ui = at.ui](nativane::signal<task> item) {
            (void)ui.state(1);
            count.set(2);
            (void)tasks.remove("0");
            return titles(ui)(item);
        });
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "t0");
                // They come when the rows are done.
                if (!shown_by_now(at.told->size() >= 3))
                    return;
                const std::string errors = at.errors();
                CHECK(std::ranges::count(errors, '\n') == 3);
                CHECK(errors.find("ui.state: ") != std::string::npos);
                CHECK(errors.find("state.set: ") != std::string::npos);
                CHECK(errors.find("records.remove: ") != std::string::npos);
                CHECK(count.get() == 0);
                CHECK(tasks.get("0").has_value());
            },
        };
    });
}

void a_row_that_is_of_no_use_stays_empty()
{
    // A node of another application, which has ended.
    auto foreign = std::make_shared<std::optional<nativane::label>>();
    (void)run([=](nativane::ui ui) {
        *foreign = ui.label();
        ui.window();
        ui.quit();
    });
    run_list(3, [=](scene at) {
        auto tasks = at.tasks;
        auto moved = at.ui.label().text("moved");
        at.ui.window().child(moved);
        at.list.records(tasks, [=](nativane::signal<task>) { return **foreign; });
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "? ? ?");
                // They come when the rows are done.
                if (!shown_by_now(at.told->size() >= 3))
                    return;
                const std::string errors = at.errors();
                CHECK(errors.starts_with("list.records: "));
                CHECK(std::ranges::count(errors, '\n') == 3);
                // A node that has a parent leaves it, as everywhere.
                at.list.records(tasks, [=](nativane::signal<task>) { return moved; });
            },
            [=] {
                if (!is_headless(at.ui))
                    return;
                const std::string rows = at.shown();
                CHECK(rows.find("moved") != std::string::npos);
                CHECK(rows.find('?') != std::string::npos);
                CHECK(at.errors().empty());
            },
        };
    });
}

void another_thread_is_told_to_post()
{
    run_list(1, [](scene at) {
        auto tasks = at.tasks;
        at.list.records(tasks, titles(at.ui));
        return steps{
            [=] {
                const std::string all = printed([=] {
                    std::thread([=] {
                        at.list.records(tasks, [=, ui = at.ui](nativane::signal<task> item) {
                            CHECK(false);
                            return titles(ui)(item);
                        });
                        at.list.scroll_to("0");
                    }).join();
                });
                CHECK(all.find("list.records: the application belongs to another thread")
                    != std::string::npos);
                CHECK(all.find("list.scroll_to: ") != std::string::npos);
            },
            [=] { CHECK_SHOWN(at.shown(), "t0"); },
        };
    });
}

#ifdef __cpp_exceptions
void a_row_function_that_throws_leaves_the_row_empty()
{
    auto live = std::make_shared<int>(0);
    run_list(3, [=](scene at) {
        auto tasks = at.tasks;
        at.list.records(tasks, [=, ui = at.ui](nativane::signal<task> item) {
            // Made before it fails, and goes at once.
            auto button = ui.button().on_click([mine = token(live)] { mine.use(); });
            if (item.get().key == "1")
                throw std::runtime_error("no row");
            button.destroy();
            return titles(ui)(item);
        });
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "t0 ? t2");
                if (!shown_by_now(!at.told->empty()))
                    return;
                CHECK_EQUAL(at.errors(), "list.records: no row\n");
                CHECK(*live == 0);
                // The list lives on.
                tasks.update("2", [](task& t) { t.title = "two"; });
                tasks.put({"3", "t3"});
            },
            [=] { CHECK_SHOWN(at.shown(), "t0 ? two t3"); },
        };
    });
}
#endif

// When the handler for errors runs: never while a signal or a row is made, so that it
// can set states and open a message whatever the error is.

/// An application with a list of tasks, without rows, and more room.
struct failing {
    nativane::ui ui;
    nativane::records<task> tasks;
    nativane::list list;
    nativane::window window;
    nativane::column column;
};

/// Runs an application with such a scene, and the steps that `build` returns.
template <class F, class G>
void run_failing(int count, F on_error, G build)
{
    auto scene = std::make_shared<std::optional<failing>>();
    nativane::app app("org.example.Test");
    app.on_error([=](const nativane::error& error) { on_error(**scene, error); });
    CHECK(app.run([=](nativane::ui ui) {
        auto tasks = ui.records(tasks_up_to(count), &task::key);
        auto list = ui.list();
        list.row_height(20).height(100);
        auto column = ui.column();
        column.child(list);
        auto window = ui.window();
        window.child(column);
        scene->emplace(failing{ui, tasks, list, window, column});
        run_steps(ui, build(**scene));
    }) == 0);
}

std::string of(const nativane::error& error)
{
    return std::string(error.type()) + "." + error.method();
}

/// Runs `fail` in an application whose handler sets a state and opens a message, which
/// is then answered. Returns what the handler was told and what was printed.
template <class F>
std::pair<std::string, std::string> handled(F fail)
{
    auto told = std::make_shared<std::string>();
    auto log = std::make_shared<std::optional<nativane::state<std::string>>>();
    auto message = std::make_shared<std::optional<nativane::message>>();
    auto answered = std::make_shared<bool>(false);
    const std::string all = printed([=] {
        run_failing(
            1,
            [=](failing at, const nativane::error& error) {
                *told += of(error) + " ";
                (*log)->set((*log)->get() + of(error) + " ");
                if (*message)
                    return;
                auto made = at.ui.message();
                made.title(error.what()).confirm("OK").on_confirm([=] { *answered = true; });
                made.open(at.window);
                *message = made;
            },
            [=](failing at) {
                *log = at.ui.state(std::string());
                at.column.child(at.ui.label().text(**log));
                return steps{
                    [=] { fail(at); },
                    [=] { shown_by_now(!told->empty()); },
                    [] {},
                    [] {},
                    [=] {
                        CHECK_EQUAL((*log)->get(), *told);
                        CHECK(message->has_value());
                        perform((*message)->handle(), "answer confirm");
                    },
                    [=] { CHECK(*answered); },
                };
            });
    });
    return {*told, all};
}

void the_handler_may_set_states_after_a_wrong_row()
{
    const auto [told, all] = handled([](failing at) {
        at.list.records(at.tasks, [ui = at.ui](nativane::signal<task>) {
            nativane::label no_node = ui.label();
            no_node.destroy();
            return no_node;
        });
    });
    CHECK_EQUAL(told, "list.records ");
    CHECK_EQUAL(all, "");
}

void wrong_calls_in_a_row_keep_their_order()
{
    const auto [told, all] = handled([](failing at) {
        auto count = at.ui.state(0);
        at.list.records(at.tasks, [=, ui = at.ui](nativane::signal<task>) {
            count.set(1);
            ui.row().gap(-1);
            nativane::label no_node = ui.label();
            no_node.destroy();
            return no_node;
        });
    });
    CHECK_EQUAL(told, "state.set row.gap list.records ");
    CHECK_EQUAL(all, "");
}

#ifdef __cpp_exceptions
void the_handler_may_set_states_after_the_texts_of_a_table_fail()
{
    const auto [told, all] = handled([](failing at) {
        auto table = at.ui.table();
        table.height(100).child(at.ui.table_column().text("Title"));
        at.column.child(table);
        table.records(at.tasks, [](const task&) -> std::vector<std::string> {
            throw std::runtime_error("no texts");
        });
    });
    CHECK_EQUAL(told, "table.records ");
    CHECK_EQUAL(all, "");
}

void the_handler_may_set_states_after_a_computed_signal_fails()
{
    const auto [told, all] = handled([](failing at) {
        auto count = at.ui.state(1);
        at.column.child(at.ui.label().text(count.map([](int n) {
            if (n == 0)
                throw std::runtime_error("no inverse");
            return std::to_string(1 / n);
        })));
        count.set(0);
    });
    CHECK_EQUAL(told, "signal.map ");
    CHECK_EQUAL(all, "");
}
#endif

void the_handler_may_set_states_after_a_value_is_refused()
{
    const auto [told, all] = handled([](failing at) {
        auto gap = at.ui.state(1.0);
        auto row = at.ui.row();
        row.gap(gap);
        at.column.child(row);
        gap.set(-1);
    });
    CHECK_EQUAL(told, "row.gap ");
    CHECK_EQUAL(all, "");
}

void the_handler_may_set_states_after_rows_are_too_many()
{
    const auto [told, all] = handled([](failing at) {
        auto tasks = at.tasks;
        tasks.set(tasks_up_to(100'000));
        at.list.records(tasks, titles(at.ui));
        at.ui.post([list = at.list] { list.row_height(1000); });
    });
    CHECK(std::ranges::count(told, ' ') == 1);
    CHECK_EQUAL(all, "");
}

void errors_keep_their_order()
{
    const auto [told, all] = handled([](failing at) {
        auto count = at.ui.state(0);
        auto button = at.ui.button();
        button.on_click([=, ui = at.ui] {
            (void)count.map([=](int) {
                count.set(1);
                return std::string("once");
            });
            ui.row().gap(-1);
        });
        at.column.child(button);
        at.ui.post([=] { click(button); });
    });
    CHECK_EQUAL(told, "state.set row.gap ");
    CHECK_EQUAL(all, "");
}

void what_the_handler_computes_does_not_call_it_again()
{
    auto told = std::make_shared<std::string>();
    auto count = std::make_shared<std::optional<nativane::state<int>>>();
    const std::string all = printed([=] {
        run_failing(
            2,
            [=](failing at, const nativane::error& error) {
                *told += of(error) + " ";
                at.tasks.sort_by([=](const task& a, const task& b) {
                    (*count)->set(1);
                    return a.key < b.key;
                });
                (void)(*count)->map([ui = at.ui](int) {
                    ui.row().gap(-1);
                    return std::string();
                });
            },
            [=](failing at) {
                *count = at.ui.state(0);
                return steps{[=] { at.ui.row().gap(-2); }, [] {}, [] {}, [] {}, [] {}};
            });
    });
    CHECK_EQUAL(*told, "row.gap ");
    CHECK(all.find("state.set: ") != std::string::npos);
    CHECK(all.find("not -1") != std::string::npos);
}

void an_error_of_the_last_turn_is_printed()
{
    auto told = std::make_shared<std::string>();
    const std::string all = printed([=] {
        run_failing(
            1, [=](failing, const nativane::error& error) { *told += of(error); },
            [](failing at) {
                return steps{
                    [=] {
                        at.list.records(at.tasks, [ui = at.ui](nativane::signal<task>) {
                            ui.quit();
                            nativane::label no_node = ui.label();
                            no_node.destroy();
                            return no_node;
                        });
                    },
                    [] { shown_by_now(false); },
                };
            });
    });
    CHECK_EQUAL(*told, "");
    CHECK(all.find("list.records: ") != std::string::npos);
}

void a_row_function_may_destroy_its_list()
{
    auto live = std::make_shared<int>(0);
    auto built = std::make_shared<int>(0);
    auto told = std::make_shared<std::string>();
    run_failing(
        3,
        [=](failing, const nativane::error& error) { *told += of(error) + ": " + error.message(); },
        [=](failing at) {
            at.list.records(at.tasks,
                [=, mine = token(live), ui = at.ui, list = at.list](nativane::signal<task> item) {
                    mine.use();
                    ++*built;
                    auto button = ui.button().on_click([mine = token(live)] { mine.use(); });
                    button.text(item.map([](const task& t) { return t.title; }));
                    list.destroy();
                    mine.use();
                    return button;
                });
            return steps{
                [] {},
                [] {},
                [=] {
                    CHECK(*built == 1);
                    CHECK(*live == 0);
                },
            };
        });
    CHECK_EQUAL(*told, "list.records: the node was destroyed");
}

void records_are_not_given_from_a_row_of_the_list()
{
    auto live = std::make_shared<int>(0);
    auto told = std::make_shared<std::string>();
    run_failing(
        1, [=](failing, const nativane::error& error) { *told += of(error) + " "; },
        [=](failing at) {
            auto tasks = at.tasks;
            at.list.records(tasks, [=, ui = at.ui, list = at.list](nativane::signal<task> item) {
                list.records(tasks, [mine = token(live), ui](nativane::signal<task>) {
                    mine.use();
                    return ui.label();
                });
                // The function that was refused is gone, and the present one is not.
                CHECK(*live == 0);
                return titles(ui)(item);
            });
            return steps{
                [] {},
                [] {},
                [=] {
                    CHECK(std::string(nva_test_rows(at.list.handle())).ends_with("0=t0"));
                },
            };
        });
    CHECK_EQUAL(*told, "list.records ");
}

} // namespace

int main()
{
    RUN(rows_follow_their_records);
    RUN(a_row_may_be_any_node_and_reads_its_record);
    RUN(what_a_row_makes_goes_with_it);
    RUN(a_row_that_changes_something_is_refused);
    RUN(a_row_that_is_of_no_use_stays_empty);
    RUN(another_thread_is_told_to_post);
    RUN(the_handler_may_set_states_after_a_wrong_row);
    RUN(wrong_calls_in_a_row_keep_their_order);
    RUN(the_handler_may_set_states_after_a_value_is_refused);
    RUN(the_handler_may_set_states_after_rows_are_too_many);
    RUN(errors_keep_their_order);
    RUN(what_the_handler_computes_does_not_call_it_again);
    RUN(an_error_of_the_last_turn_is_printed);
    RUN(a_row_function_may_destroy_its_list);
    RUN(records_are_not_given_from_a_row_of_the_list);
#ifdef __cpp_exceptions
    RUN(a_row_function_that_throws_leaves_the_row_empty);
    RUN(the_handler_may_set_states_after_the_texts_of_a_table_fail);
    RUN(the_handler_may_set_states_after_a_computed_signal_fails);
#endif
}
