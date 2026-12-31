// Records and the table that shows them: who owns what, what a wrong call says, and
// what the functions of the application may do. The tests of the binding for Rust are
// the model: crates/nativane/tests/records.rs.

#include <nativane.hpp>

#include <algorithm>
#include <array>
// With `std::quoted`, which the binding must not take for its own.
#include <iomanip>
#include <memory>
#include <optional>
#include <ranges>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <utility>
#include <vector>

#include "support.hpp"

namespace {

struct file {
    std::string name;
    int size;

    friend bool operator==(const file&, const file&) = default;
};

/// An application with a table of files, `a` to `d`, whose errors go to `told`.
struct scene {
    nativane::ui ui;
    nativane::records<file> files;
    nativane::table table;
    /// The names for which texts were made.
    std::shared_ptr<std::string> asked;
    messages told;

    /// What a table shows, such as `a4 b3`, with a `*` for what is selected.
    static std::string shown(nativane::table table)
    {
        // "3 rows, 0-2 in view, a=a|4, *b=b|3"
        const std::string rows = nva_test_rows(table.handle());
        std::string all;
        bool is_first = true;
        for (auto at = rows.find("in view"); (at = rows.find(", ", at)) != std::string::npos;) {
            at += 2;
            const std::string row = rows.substr(at, rows.find(", ", at) - at);
            all += std::exchange(is_first, false) ? "" : " ";
            all += row[0] == '*' ? "*" : "";
            for (const char c : std::string_view(row).substr(row.find('=') + 1))
                all += c == '|' ? "" : std::string(1, c);
        }
        return all;
    }

    std::string shown() const { return shown(table); }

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

auto texts_of(const std::shared_ptr<std::string>& asked)
{
    return [=](const file& f) {
        *asked += f.name;
        return std::vector{f.name, std::to_string(f.size)};
    };
}

/// Runs the steps that `build` returns with such an application.
template <class F>
void run_scene(F build)
{
    auto told = std::make_shared<std::vector<std::string>>();
    nativane::app app("org.example.Test");
    app.on_error([=](const nativane::error& error) {
        CHECK_EQUAL(error.where().file_name(), __FILE__);
        told->push_back(std::string(error.type()) + "." + error.method() + ": " + error.message());
    });
    CHECK(app.run([=](nativane::ui ui) {
        auto files = ui.records({file{"a", 4}, file{"b", 3}, file{"c", 2}, file{"d", 1}}, &file::name);
        auto asked = std::make_shared<std::string>();
        auto table = ui.table()
                         .multiple(true)
                         .child(ui.table_column())
                         .child(ui.table_column())
                         .records(files, texts_of(asked));
        ui.window().child(table);
        steps all = build(scene{ui, files, table, asked, told});
        // What is in view is known with the first layout.
        all.insert(all.begin(), [=] { asked->clear(); });
        run_steps(ui, std::move(all));
    }) == 0);
    for (const std::string& one : *told)
        std::fprintf(stderr, "not expected: %s\n", one.c_str());
    CHECK(told->empty());
}

void every_change_reaches_the_table()
{
    run_scene([](scene at) {
        auto files = at.files;
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "a4 b3 c2 d1");
                files.put({"e", 9});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "a4 b3 c2 d1 e9");
                files.put({"b", 7});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "a4 b7 c2 d1 e9");
                files.insert(0, {"z", 5});
                files.insert(6, {"y", 5});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "z5 a4 b7 c2 d1 e9 y5");
                CHECK(files.remove("b"));
                CHECK(!files.remove(std::string("b")));
            },
            [=] {
                CHECK_SHOWN(at.shown(), "z5 a4 c2 d1 e9 y5");
                files.sort_by(&file::size);
            },
            [=] {
                CHECK_SHOWN(at.shown(), "d1 c2 a4 z5 y5 e9");
                files.sort_by([](const file& a, const file& b) { return a.size > b.size; });
            },
            [=] {
                // Equal ones keep their order.
                CHECK_SHOWN(at.shown(), "e9 z5 y5 a4 c2 d1");
                // Each is still found by its key.
                for (const std::string name : {"d", "c", "a", "z", "y", "e"}) {
                    CHECK(files.update(name, [](file& f) { f.size += 10; }));
                    CHECK_EQUAL(files.get(name)->name, name);
                }
            },
            [=] {
                CHECK_SHOWN(at.shown(), "e19 z15 y15 a14 c12 d11");
                files.set({{"x", 1}, {"a", 2}});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "x1 a2");
                CHECK((files.get("a") == file{"a", 2}));
                std::vector<file> all = files.all();
                CHECK((all == std::vector<file>{{"x", 1}, {"a", 2}}));
                all.clear();
                CHECK(files.all().size() == 2);
                CHECK(files.get(std::string_view("b")) == std::nullopt);
                // Any range will do.
                files.set(std::views::iota(0, 3)
                    | std::views::transform([](int n) { return file{std::to_string(n), n}; }));
            },
            [=] { CHECK_SHOWN(at.shown(), "00 11 22"); },
        };
    });
}

void one_change_asks_for_one_row_and_none_for_nothing()
{
    run_scene([](scene at) {
        auto files = at.files;
        return steps{
            [=] {
                files.update("c", [](file& f) { f.size = 5; });
                files.put({"d", 5});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "a4 b3 c5 d5");
                CHECK_EQUAL(*at.asked, "cd");
                at.asked->clear();
                CHECK(!files.update("missing", [](file&) { CHECK(false); }));
                CHECK(!files.remove("missing"));
                // They are in this order.
                files.sort_by(&file::name);
            },
            [=] { CHECK_EQUAL(*at.asked, ""); },
        };
    });
}

void a_signal_follows_the_records()
{
    run_scene([](scene at) {
        return steps{[=] {
            auto files = at.files;
            auto runs = std::make_shared<int>(0);
            auto sizes = files.map([=](const std::vector<file>& all) {
                ++*runs;
                int sum = 0;
                for (const file& f : all)
                    sum = 10 * sum + f.size;
                return sum;
            });
            CHECK(sizes.get() == 4321);
            files.sort_by(&file::size);
            files.update("a", [](file& f) { f.size = 0; });
            CHECK(sizes.get() == 1230);
            CHECK(*runs == 2);
        }};
    });
}

/// A record that counts its copies.
struct copied {
    std::string name;
    std::shared_ptr<int> copies;

    copied(std::string own, std::shared_ptr<int> count)
        : name(std::move(own)), copies(std::move(count))
    {
    }
    copied(const copied& other) : name(other.name), copies(other.copies) { ++*copies; }
    copied(copied&&) = default;
    copied& operator=(const copied&) = default;
    copied& operator=(copied&&) = default;
};

void the_selected_records_are_a_signal_that_follows_both()
{
    using keys = std::vector<std::string>;
    run_scene([](scene at) {
        return steps{[=] {
            auto files = at.files;
            auto chosen = at.ui.state(keys{"c", "a", "x", "c"});
            auto runs = std::make_shared<int>(0);
            auto text = files.selected(chosen).map([=](const std::vector<file>& found) {
                ++*runs;
                std::string all;
                for (const file& f : found)
                    all += f.name + std::to_string(f.size) + " ";
                return all;
            });
            // In the order of the records, each once, and none for a key that there is not.
            CHECK_EQUAL(text.get(), "a4 c2 ");
            files.update("c", [](file& f) { f.size = 9; });
            CHECK_EQUAL(text.get(), "a4 c9 ");
            files.sort_by([](const file& a, const file& b) { return a.name > b.name; });
            CHECK_EQUAL(text.get(), "c9 a4 ");
            files.remove("a");
            CHECK_EQUAL(text.get(), "c9 ");
            files.put({"x", 1});
            CHECK_EQUAL(text.get(), "c9 x1 ");
            chosen.set({"b"});
            CHECK_EQUAL(text.get(), "b3 ");
            chosen.set({});
            CHECK_EQUAL(text.get(), "");
            // Without a selection no change of a record is a change.
            const int before = *runs;
            files.update("b", [](file& f) { f.size = 7; });
            CHECK_EQUAL(text.get(), "");
            CHECK(*runs == before);
        }};
    });
}

void only_the_selected_records_are_copied()
{
    run_scene([](scene at) {
        auto count = std::make_shared<int>(0);
        std::vector<copied> all;
        for (int n = 0; n < 1000; ++n)
            all.emplace_back(std::to_string(n), count);
        auto many = at.ui.records(std::move(all), &copied::name);
        auto chosen = at.ui.state(std::vector<std::string>{"7", "70"});
        const int before = *count;
        auto found = many.selected(chosen).map(
            [](const std::vector<copied>& all_found) { return all_found.size(); });
        CHECK(found.get() == 2);
        CHECK(*count - before == 2);
        return steps{};
    });
}

void several_tables_until_they_get_others_or_go()
{
    run_scene([](scene at) {
        auto files = at.files;
        auto second = at.ui.table().child(at.ui.table_column()).records(files, [](const file& f) {
            return std::array{f.name + "!"};
        });
        auto others = at.ui.records({1, 2}, [](int n) { return std::to_string(n); });
        at.ui.window().child(second);
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(second), "a! b! c! d!");
                files.remove("a");
            },
            [=] {
                CHECK_SHOWN(at.shown(second), "b! c! d!");
                CHECK_SHOWN(at.shown(), "b3 c2 d1");
                at.table.records(others, [](int n) {
                    return std::vector{std::to_string(n), std::string("?")};
                });
            },
            [=] {
                CHECK_SHOWN(at.shown(), "1? 2?");
                // Neither changes what the other one has.
                files.set({});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "1? 2?");
                CHECK_SHOWN(at.shown(second), "");
                others.put(3);
            },
            [=] {
                CHECK_SHOWN(at.shown(), "1? 2? 3?");
                second.destroy();
                files.put({"e", 1});
            },
            [] {},
        };
    });
}

void a_wrong_call_is_an_error_and_changes_nothing()
{
    run_scene([](scene at) {
        auto files = at.files;
        return steps{
            [=] {
                files.insert(0, {"b", 1});
                files.insert(5, {"e", 1});
                files.set({{"x", 1}, {"y", 1}, {"x", 2}});
                CHECK(files.update("a", [](file& f) { f.name = "b"; }));
                files.put({"", 1});
                files.insert(0, {"", 1});
                files.set({{"x", 1}, {"", 1}});
                // A file name may be any bytes.
                files.put({"f\xff", 1});
                files.insert(0, {"\xc0\xaf", 1});
                files.set({{"x", 1}, {"\xed\xa0\x80", 1}});
                CHECK(files.update("a", [](file& f) { f.name = "\xe2\x82"; }));
                // The first and last of each length, and those next to the surrogates.
                const std::vector<std::string> edges{"\x7f", "\xc2\x80", "\xdf\xbf",
                    "\xe0\xa0\x80", "\xed\x9f\xbf", "\xee\x80\x80", "\xef\xbf\xbf",
                    "\xf0\x90\x80\x80", "\xf4\x8f\xbf\xbf"};
                auto valid = at.ui.records(edges, [](const std::string& key) { return key; });
                CHECK(valid.map([](const std::vector<std::string>& all) { return all.size(); }).get()
                    == edges.size());
                const char* const none = nullptr;
                CHECK(files.get(none) == std::nullopt);
                CHECK(!files.remove(none));
                at.table.scroll_to(none);
                auto twice = at.ui.records({1, 1}, [](int) { return "1"; });
                CHECK(twice.map([](const std::vector<int>& all) { return all.size(); }).get() == 0);
                twice = at.ui.records({1}, [](int) { return static_cast<const char*>(nullptr); });
                CHECK_EQUAL(at.errors(), R"(records.insert: two records have the key "b"
records.insert: there is no record 5, counted from 0, among 4
records.set: two records have the key "x"
records.update: the key of a record cannot change from "a" to "b", put another record in
records.put: the key of a record cannot be empty
records.insert: the key of a record cannot be empty
records.set: the key of a record cannot be empty
records.put: the key of a record has to be UTF-8, not "f\xff"
records.insert: the key of a record has to be UTF-8, not "\xc0\xaf"
records.set: the key of a record has to be UTF-8, not "\xed\xa0\x80"
records.update: the key of a record has to be UTF-8, not "\xe2\x82"
records.get: the string is NULL
records.remove: the string is NULL
table.scroll_to: the string is NULL
ui.records: two records have the key "1"
ui.records: the key of a record: the string is NULL
)");
            },
            [=] {
                CHECK_SHOWN(at.shown(), "a4 b3 c2 d1");
                CHECK_EQUAL(*at.asked, "");
            },
        };
    });
}

void what_only_computes_changes_nothing()
{
    run_scene([](scene at) {
        auto files = at.files;
        auto count = at.ui.state(0);
        const std::string refused
            = ": nothing can be changed while a signal, a text of a row or an order is computed\n";
        auto tried = std::make_shared<bool>(false);
        return steps{
            [=] {
                files.sort_by([=](const file& f) {
                    // Reading is allowed.
                    if (f.name == "b" && count.get() == 0 && files.get("b") == f
                        && !std::exchange(*tried, true)) {
                        CHECK(!files.remove("a"));
                        count.set(1);
                    }
                    return f.size;
                });
                CHECK(count.get() == 0);
            },
            [=] {
                CHECK_SHOWN(at.shown(), "d1 c2 b3 a4");
                // They have come when the order was made.
                CHECK_EQUAL(at.errors(), "records.remove" + refused + "state.set" + refused);
                at.table.records(files, [=](const file& f) {
                    files.set({});
                    return std::array{f.name, std::string("!")};
                });
            },
            [=] {
                CHECK_SHOWN(at.shown(), "d! c! b! a!");
                std::string four;
                for (int i = 0; i < 4; ++i)
                    four += "records.set" + refused;
                if (!shown_by_now(at.told->size() >= 4))
                    return;
                CHECK_EQUAL(at.errors(), four);
                auto sum = files.map([=](const std::vector<file>& all) {
                    files.sort_by(&file::name);
                    return all.size();
                });
                CHECK(sum.get() == 4);
            },
            [=] { CHECK_EQUAL(at.errors(), "records.sort_by" + refused); },
        };
    });
}

void a_change_may_change_the_records_itself()
{
    run_scene([](scene at) {
        auto files = at.files;
        return steps{
            [=] {
                CHECK(files.update("b", [=](file& f) {
                    files.remove("a");
                    files.insert(0, {"z", 0});
                    files.insert(0, {"y", 0});
                    f.size = 8;
                }));
                // It was there.
                CHECK(files.update("c", [=](file& f) {
                    files.remove(f.name);
                    f.size = 8;
                }));
            },
            [=] {
                CHECK_SHOWN(at.shown(), "y0 z0 b8 d1");
                files.set({{"a", 4}, {"b", 3}, {"c", 2}, {"d", 1}});
                files.update("a", [=](file& f) {
                    files.update("a", [](file& inner) { inner.size = 99; });
                    f.size += 1;
                });
                files.update("b", [=](file& f) {
                    files.put({"b", 98});
                    f.size += 1;
                });
                files.update("c", [=](file& f) {
                    files.set({{"a", 99}, {"b", 98}, {"c", 97}, {"d", 1}});
                    f.size += 1;
                });
                files.update("d", [=](file& f) {
                    files.remove("d");
                    files.put({"d", 96});
                    f.size += 1;
                });
                std::string expected;
                for (const std::string key : {"a", "b", "c", "d"})
                    expected += "records.update: the record \"" + key
                        + "\" was replaced while `update` changed a copy of it: make all of the "
                          "change in one `update`\n";
                CHECK_EQUAL(at.errors(), expected);
            },
            [=] {
                CHECK_SHOWN(at.shown(), "a99 b98 c97 d96");
                // What moves a record or changes another one replaces nothing.
                files.update("a", [=](file& f) {
                    files.update("b", [](file& other) { other.size = 1; });
                    files.sort_by(&file::size);
                    f.size = 0;
                });
            },
            [=] { CHECK_SHOWN(at.shown(), "b1 d96 c97 a0"); },
        };
    });
}

void the_user_selects_records()
{
    run_scene([](scene at) {
        auto files = at.files;
        auto chosen = at.ui.state(std::vector<std::string>{"b"});
        auto submits = at.ui.state(0);
        at.table.selection(chosen)
            .on_change([=](const std::vector<std::string>& keys) { chosen.set(keys); })
            .on_submit([=] { submits.update([](int& n) { ++n; }); });
        files.sort_by(&file::size);
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "d1 c2 *b3 a4");
                perform(at.table.handle(), "select a d");
            },
            [=] {
                CHECK(chosen.get() == (std::vector<std::string>{"d", "a"}));
                perform(at.table.handle(), "submit");
            },
            [=] {
                CHECK(submits.get() == 1);
                std::vector<file> many;
                for (int n = 0; n < 200; ++n)
                    many.push_back({std::to_string(n), n});
                files.set(many);
                files.put({"last", 0});
                at.table.scroll_to("last");
            },
            [] {},
            [=] {
                // Another platform may show it with its next picture.
                const std::string shown = at.shown();
                CHECK(shown.size() > 0);
                CHECK(!is_headless(at.ui) || shown.ends_with("last0"));
            },
        };
    });
}

/// A record that counts those that are there.
struct counted {
    std::string name;
    token live;
};

void records_go_when_nothing_needs_them()
{
    auto live = std::make_shared<int>(0);
    auto held = std::make_shared<int>(0);
    run_scene([=](scene at) {
        std::vector<counted> all;
        for (const char* const name : {"a", "b", "c"})
            all.push_back({name, token(live)});
        auto table = at.ui.table().child(at.ui.table_column());
        at.ui.window().child(table);
        // The only copy is in a state, and the table goes on when it is gone.
        auto kept = at.ui.state(std::optional(at.ui.records(std::move(all), &counted::name)));
        table.records(*kept.get(), [own = token(held)](const counted& one) {
            own.use();
            one.live.use();
            return std::vector{one.name};
        });
        CHECK(*live == 3 && *held == 1);
        return steps{
            [=] {
                auto records = *kept.get();
                CHECK_SHOWN(at.shown(table), "a b c");
                records.remove("a");
                CHECK(*live == 2);
                records.update("b", [](counted&) {});
                CHECK(*live == 2);
                records.put({"d", token(live)});
                CHECK(*live == 3);
            },
            [=] { kept.set(std::nullopt); },
            [=] {
                CHECK(*live == 3);
                table.records(at.files, [](const file& f) { return std::array{f.name}; });
            },
            [=] {
                CHECK_SHOWN(at.shown(table), "a b c d");
                CHECK(*live == 0 && *held == 0);
                // Records and a function that hold each other, and the table.
                auto own = at.ui.records({counted{"e", token(live)}}, &counted::name);
                table.records(own, [=, count = token(held)](const counted& one) {
                    return std::vector{one.name + std::to_string(own.get("e")->name.size())};
                });
                CHECK(*live == 1);
            },
            [=] {
                CHECK_SHOWN(at.shown(table), "e1");
                table.destroy();
            },
            [=] { CHECK(*live == 0 && *held == 0); },
        };
    });
}

void records_outlive_the_application()
{
    std::optional<nativane::records<file>> kept;
    const std::string all = printed([&] {
        run([&](nativane::ui ui) {
            kept = ui.records({file{"a", 1}}, &file::name);
            ui.window().child(ui.table().child(ui.table_column()).records(*kept, [](const file& f) {
                return std::array{f.name};
            }));
            run_steps(ui, {});
        });
        CHECK(kept->get("a")->size == 1);
        kept->put({"b", 1});
        CHECK(kept->get("b") == std::nullopt);
        CHECK(kept->all().size() == 1);
    });
    CHECK(all.find("records.put: the application has ended") != std::string::npos);
}

void records_that_can_only_be_moved_work()
{
    using item = std::unique_ptr<int>;
    const auto key = [](const item& n) { return std::to_string(*n); };
    run_scene([=](scene at) {
        std::vector<item> all;
        all.push_back(std::make_unique<int>(3));
        all.push_back(std::make_unique<int>(1));
        auto items = at.ui.records(std::move(all), key);
        at.table.records(items, [](const item& n) {
            return std::vector{std::to_string(*n), std::string("!")};
        });
        items.put(std::make_unique<int>(2));
        items.insert(0, std::make_unique<int>(9));
        items.sort_by([](const item& a, const item& b) { return *a < *b; });
        CHECK(items.remove("9"));
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "1! 2! 3!");
                std::vector<item> others;
                others.push_back(std::make_unique<int>(7));
                items.set(std::move(others));
            },
            [=] { CHECK_SHOWN(at.shown(), "7!"); },
        };
    });
}

void another_thread_is_told_to_post()
{
    run_scene([](scene at) {
        auto files = at.files;
        return steps{
            [=] {
                const std::string all = printed([=] {
                    std::thread([=] {
                        files.put({"e", 1});
                        files.set({});
                        files.sort_by(&file::size);
                        CHECK(!files.remove("a"));
                        CHECK(!files.update("a", [](file&) { CHECK(false); }));
                        CHECK(files.get("a") == std::nullopt);
                        CHECK(files.all().empty());
                        (void)at.ui.records({1}, [](int) {
                            CHECK(false);
                            return "";
                        });
                        at.table.records(files, texts_of(at.asked));
                        at.ui.post([=] { files.put({"f", 1}); });
                    }).join();
                });
                CHECK(std::ranges::count(all, '\n') == 9);
                CHECK(all.find("records.put: the application belongs to another thread")
                    != std::string::npos);
                // Only without a screen there can be a second application on that thread.
                if (!is_headless(at.ui))
                    return;
                // Its table takes none of these records, which this thread may be changing.
                const std::string refused = printed([=] {
                    std::thread([=] {
                        CHECK(run([=](nativane::ui ui) {
                            auto table = ui.table().child(ui.table_column()).child(ui.table_column());
                            ui.window().child(table);
                            table.records(files, texts_of(at.asked));
                            run_steps(ui, {[=] { CHECK_EQUAL(scene::shown(table), ""); }});
                        })->empty());
                    }).join();
                });
                CHECK(refused.find("table.records: the application belongs to another thread")
                    != std::string::npos);
            },
            [] {},
            [=] { CHECK_SHOWN(at.shown(), "a4 b3 c2 d1 f1"); },
        };
    });
}

void another_number_of_texts_is_an_error()
{
    run_scene([](scene at) {
        auto files = at.files;
        auto count = std::make_shared<std::size_t>(2);
        at.table.records(files, [=](const file& f) {
            return std::vector<std::string>(f.name == "b" ? *count : 2, f.name);
        });
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "aa bb cc dd");
                *count = 1;
                files.put({"b", 1});
            },
            [=] {
                CHECK_SHOWN(at.shown(), "aa  cc dd");
                if (!shown_by_now(!at.told->empty()))
                    return;
                CHECK_EQUAL(at.errors(),
                    "table.records: the function has to return a text for each column, of which "
                    "there are 2, not 1 as for the record \"b\"\n");
                *count = 2;
                files.put({"b", 2});
            },
            [=] { CHECK_SHOWN(at.shown(), "aa bb cc dd"); },
        };
    });
}

#ifdef __cpp_exceptions

template <class F>
void check_throws(F function)
{
    bool has_thrown = false;
    try {
        function();
    } catch (const std::runtime_error&) {
        has_thrown = true;
    }
    CHECK(has_thrown);
}

void exceptions_leave_the_method_or_reach_the_error_handler()
{
    run_scene([](scene at) {
        auto files = at.files;
        auto breaks = std::make_shared<bool>(false);
        const auto fails = [](const auto&...) -> std::string { throw std::runtime_error("no"); };
        at.table.records(files, [=](const file& f) {
            if (*breaks)
                throw std::runtime_error("no row");
            return std::array{f.name, std::to_string(f.size)};
        });
        return steps{
            [=] {
                CHECK_SHOWN(at.shown(), "a4 b3 c2 d1");
                check_throws([=] { files.update("a", [](file&) { throw std::runtime_error("no"); }); });
                check_throws([=] {
                    files.sort_by([=](const file& f) { return fails(f); });
                });
                check_throws([=] { (void)at.ui.records({1}, [=](int n) { return fails(n); }); });
                // And nothing is left over from it.
                files.update("a", [](file& f) { f.size = 9; });
                *breaks = true;
            },
            [=] {
                CHECK_SHOWN(at.shown(), " b3 c2 d1");
                if (!shown_by_now(!at.told->empty()))
                    return;
                CHECK_EQUAL(at.errors(), "table.records: no row\n");
                files.sort_by(&file::size);
            },
            [=] {
                CHECK_SHOWN(at.shown(), "   ");
                if (!shown_by_now(!at.told->empty()))
                    return;
                CHECK_EQUAL(at.errors(), "table.records: no row\n");
                *breaks = false;
                files.sort_by(&file::name);
            },
            [=] { CHECK_SHOWN(at.shown(), "a9 b3 c2 d1"); },
        };
    });
}

#endif

} // namespace

int main()
{
    RUN(every_change_reaches_the_table);
    RUN(one_change_asks_for_one_row_and_none_for_nothing);
    RUN(a_signal_follows_the_records);
    RUN(the_selected_records_are_a_signal_that_follows_both);
    RUN(only_the_selected_records_are_copied);
    RUN(several_tables_until_they_get_others_or_go);
    RUN(a_wrong_call_is_an_error_and_changes_nothing);
    RUN(what_only_computes_changes_nothing);
    RUN(a_change_may_change_the_records_itself);
    RUN(the_user_selects_records);
    RUN(records_go_when_nothing_needs_them);
    RUN(records_outlive_the_application);
    RUN(records_that_can_only_be_moved_work);
    RUN(another_thread_is_told_to_post);
    RUN(another_number_of_texts_is_an_error);
#ifdef __cpp_exceptions
    RUN(exceptions_leave_the_method_or_reach_the_error_handler);
#endif
}
