// A click on a header sorts records, and they stay sorted. The tests of the binding for
// Rust are the model: crates/nativane/tests/keep_sorted.rs.

#include <nativane.hpp>

#include <cmath>
#include <functional>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include "support.hpp"

namespace {

struct file {
    std::string name;
    double size;
};

/// An application with a table of `c2 a1 d1 b2`, with a column for the name and one for
/// the size, whose errors go to `told`.
struct scene {
    nativane::ui ui;
    nativane::records<file> files;
    nativane::table table;
    nativane::table_column name;
    nativane::table_column size;
    messages told;

    void keep() const
    {
        files.keep_sorted(name, &file::name);
        files.keep_sorted(size, &file::size);
    }

    /// What the table shows, such as `a1 b2`, with a `*` for what is selected.
    std::string shown() const
    {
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

    /// A click on the header of a column, by its place.
    void click(std::size_t column) const
    {
        perform(nva_test_child(table.handle(), column), "click");
    }

    /// Those of the two columns, `^` for ascending, `v` for descending.
    std::string arrows() const
    {
        std::string all;
        for (const auto column : {name, size}) {
            const std::string sort = nva_test_property(column.handle(), "sort");
            all += sort.find("Ascending") != std::string::npos    ? "^"
                : sort.find("Descending") != std::string::npos ? "v"
                                                               : "-";
        }
        return all;
    }

    std::string names() const
    {
        std::string all;
        for (const file& one : files.all())
            all += one.name;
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

template <class F>
void run_scene(F build)
{
    auto told = std::make_shared<std::vector<std::string>>();
    nativane::app app("org.example.Test");
    app.on_error([=](const nativane::error& error) {
        told->push_back(std::string(error.type()) + "." + error.method() + ": " + error.message());
    });
    CHECK(app.run([=](nativane::ui ui) {
        auto files = ui.records(
            std::vector<file>{{"c", 2}, {"a", 1}, {"d", 1}, {"b", 2}}, &file::name);
        auto name = ui.table_column().text("Name");
        auto size = ui.table_column().text("Size");
        auto table = ui.table().multiple(true).child(name).child(size).records(
            files, [](const file& f) {
                return std::vector{f.name, std::to_string(static_cast<int>(f.size))};
            });
        ui.window().child(table);
        run_steps(ui, build(scene{ui, files, table, name, size, told}));
    }) == 0);
    for (const std::string& one : *told)
        std::fprintf(stderr, "not expected: %s\n", one.c_str());
    CHECK(told->empty());
}

/// Two steps: one that does something, and one that looks at the table.
void add(steps& all, const scene& at, std::function<void()> work, std::string rows,
    std::string arrows)
{
    all.push_back(std::move(work));
    all.push_back([at, rows = std::move(rows), arrows = std::move(arrows)] {
        CHECK_SHOWN(at.shown(), rows);
        CHECK_EQUAL(at.arrows(), arrows);
    });
}

void the_first_column_sorts_and_a_click_changes_it()
{
    run_scene([](scene at) {
        steps all;
        add(all, at, [=] { at.keep(); }, "a1 b2 c2 d1", "^-");
        add(all, at, [=] { at.click(0); }, "d1 c2 b2 a1", "v-");
        add(all, at, [=] { at.click(0); }, "a1 b2 c2 d1", "^-");
        // Those of one size keep their order, also when it is reversed.
        add(all, at, [=] { at.click(1); }, "a1 d1 b2 c2", "-^");
        add(all, at, [=] { at.click(1); }, "b2 c2 a1 d1", "-v");
        add(all, at, [=] { at.click(0); }, "a1 b2 c2 d1", "^-");
        return all;
    });
}

void the_applications_own_click_still_runs()
{
    for (const bool is_set_before : {true, false}) {
        auto seen = std::make_shared<std::string>();
        run_scene([=](scene at) {
            const auto hear = [=] { *seen += at.names() + " "; };
            return steps{
                [=] {
                    if (is_set_before) {
                        at.size.on_click(hear);
                        at.keep();
                    } else {
                        at.keep();
                        at.size.on_click(hear);
                    }
                },
                [=] { at.click(1); },
                [=] { at.click(1); },
                [] {},
            };
        });
        // It sees the new order.
        CHECK_EQUAL(*seen, std::string("adbc bcad "));
    }
}

void a_new_or_changed_record_goes_to_its_place()
{
    run_scene([](scene at) {
        auto files = at.files;
        const auto resize = [files](const char* name, double size) {
            files.update(name, [=](file& f) { f.size = size; });
        };
        steps all{[=] { at.keep(); },
            [=] {
                at.click(1);
                at.table.selection(std::vector<std::string>{"a"});
            }};
        add(all, at, [] {}, "*a1 d1 b2 c2", "-^");
        // After those that are equal to it.
        add(all, at, [=] { files.put({"e", 1}); }, "*a1 d1 e1 b2 c2", "-^");
        // Before those equal to it, when it moves down.
        add(all, at, [=] { resize("a", 2); }, "d1 e1 *a2 b2 c2", "-^");
        // And after them, when it moves up.
        add(all, at, [=] { files.put({"c", 1}); }, "d1 e1 c1 *a2 b2", "-^");
        // One that may stay does.
        add(all, at, [=] {
            files.put({"e", 2});
            resize("e", 1);
        }, "d1 c1 e1 *a2 b2", "-^");
        add(all, at, [=] { files.remove("d"); }, "c1 e1 *a2 b2", "-^");
        add(all, at, [=] { files.set({{"y", 3}, {"x", 1}, {"z", 1}}); }, "x1 z1 y3", "-^");
        // The order is theirs: nothing else gives them another.
        add(all, at, [=] {
            files.sort_by(&file::name);
            files.insert(0, {"w", 9});
        }, "x1 z1 y3", "-^");
        all.push_back([=] {
            const std::string kept = "these records are kept sorted: put gives a record its "
                                     "place, and a click on a column sorts them\n";
            CHECK_EQUAL(at.errors(), "records.sort_by: " + kept + "records.insert: " + kept);
        });
        return all;
    });
}

void columns_of_other_tables_and_records()
{
    run_scene([](scene at) {
        auto files = at.files;
        auto other = at.ui.table_column();
        auto others = at.ui.records(std::vector<file>{{"y", 1}, {"x", 2}}, &file::name);
        return steps{
            [=] {
                at.keep();
                // Of no table.
                files.keep_sorted(other, &file::size);
                CHECK_EQUAL(at.names(), std::string("abcd"));
                // Named again, it has the new order, and only learns it.
                files.keep_sorted(at.size, &file::name);
                CHECK_EQUAL(at.names(), std::string("abcd"));
                // A column sorts the records that named it last.
                others.keep_sorted(at.name, &file::name);
                CHECK_EQUAL(at.arrows(), std::string("^-"));
            },
            [=] { at.click(0); },
            [=] {
                CHECK_EQUAL(at.names(), std::string("abcd"));
                CHECK_EQUAL(others.all()[0].name, std::string("y"));
                // Without its column the order stays.
                at.table.destroy();
                files.put({"aa", 7});
                CHECK_EQUAL(at.names(), std::string("aaabcd"));
                CHECK_EQUAL(at.errors(), std::string());
                files.keep_sorted(at.size, &file::size);
                CHECK_EQUAL(at.names(), std::string("aaabcd"));
                CHECK(at.errors().starts_with("records.keep_sorted: "));
            },
        };
    });
}

void an_order_that_contradicts_itself_loses_nothing()
{
    run_scene([](scene at) {
        auto files = at.files;
        return steps{
            [=] {
                // A NaN is neither smaller nor larger.
                for (int n = 0; n < 100; ++n)
                    files.put({std::string(static_cast<std::size_t>(n % 20 + 1), 'e'),
                        n % 3 == 0 ? std::nan("") : n % 7});
                at.keep();
            },
            [=] {
                for (int n = 0; n < 50; ++n)
                    files.put({std::to_string(n), n % 3 == 0 ? std::nan("") : n % 5});
            },
            [=] { at.click(1); },
            [=] { CHECK(files.all().size() == 74); },
        };
    });
}

#ifdef __cpp_exceptions
void an_order_that_throws_changes_nothing()
{
    auto heard = std::make_shared<int>(0);
    run_scene([=](scene at) {
        auto fails = std::make_shared<bool>(false);
        return steps{
            [=] {
                at.files.keep_sorted(at.name, &file::name);
                at.files.keep_sorted(at.size, [fails](const file& f) {
                    if (*fails)
                        throw std::runtime_error("no size");
                    return f.size;
                });
                at.size.on_click([=] { ++*heard; });
            },
            [=] {
                *fails = true;
                at.click(1);
            },
            [=] {
                CHECK_EQUAL(at.names(), std::string("abcd"));
                CHECK_EQUAL(at.arrows(), std::string("^-"));
                CHECK(at.errors().starts_with("records.keep_sorted: "));
            },
        };
    });
    CHECK(*heard == 1);
}
#endif

void an_order_only_computes()
{
    run_scene([](scene at) {
        auto files = at.files;
        // Not `files`, nor `at` which has them: the order is kept with `files`, and
        // would hold them for good.
        auto size = at.size;
        auto others = at.ui.records(std::vector<file>{{"e", 1}}, &file::name);
        return steps{
            [=] {
                files.keep_sorted(at.name, [=](const file& a, const file& b) {
                    others.keep_sorted(size, &file::size);
                    return a.name < b.name;
                });
                CHECK_EQUAL(at.names(), std::string("abcd"));
            },
            // Told when the function is over.
            [=] { CHECK(at.errors().starts_with("records.keep_sorted: ")); },
        };
    });
}

} // namespace

int main()
{
    RUN(the_first_column_sorts_and_a_click_changes_it);
    RUN(the_applications_own_click_still_runs);
    RUN(a_new_or_changed_record_goes_to_its_place);
    RUN(columns_of_other_tables_and_records);
    RUN(an_order_that_contradicts_itself_loses_nothing);
#ifdef __cpp_exceptions
    RUN(an_order_that_throws_changes_nothing);
#endif
    RUN(an_order_only_computes);
}
