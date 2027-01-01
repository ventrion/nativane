// A signal is computed from its inputs alone: what its function reads besides is an
// error, as the signal would not follow it (ADR 0036). The tests of the binding for Rust
// are the model: crates/nativane/tests/inputs.rs.

#include <nativane.hpp>

#include <functional>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include "support.hpp"

namespace {

const std::string read_state = "this state is read but is no input: name it with `combine`";
const std::string read_signal = "this signal is read but is no input: name it with `combine`";
const std::string read_records = "these records are read but are no input: name what `selected` "
                                 "or `map` makes of them with `combine`";

/// The errors of an interface, one on each line, with their lines below `here`.
template <class F>
std::string errors(int here, F build)
{
    nativane::app app("org.example.Test");
    nativane::run_error error;
    app.run(
        [&](nativane::ui ui) {
            build(ui);
            ui.window();
            run_steps(ui, {});
        },
        error);
    std::string all;
    for (const nativane::error& one : error.errors()) {
        CHECK_EQUAL(one.where().file_name(), __FILE__);
        all += std::to_string(static_cast<int>(one.where().line()) - here) + " " + one.type() + "."
            + one.method() + ": " + one.message() + "\n";
    }
    return all;
}

auto names_of(nativane::ui ui)
{
    return ui.records({std::string("Ada"), std::string("Bob")}, std::identity());
}

void what_is_no_input_is_told_with_the_line_of_the_signal()
{
    std::string told = errors(__LINE__, [](nativane::ui ui) {
        auto amount = ui.state(100), tip = ui.state(10);
        auto share = amount.map([=](int n) { return n + tip.get(); });
        // The value is the one computed.
        CHECK(share.get() == 110);
        auto twice = tip.map([](int n) { return 2 * n; });
        auto sum = amount.combine(tip, [=](int a, int b) { return a + b + twice.get(); });
        CHECK(sum.get() == 130);
        auto names = names_of(ui);
        auto some = names.map([=](const std::vector<std::string>& all) {
            return all.size() > static_cast<std::size_t>(tip.get());
        });
        CHECK(!some.get());
    });
    CHECK_EQUAL(told, "2 signal.map: " + read_state + "\n6 signal.combine: " + read_signal
            + "\n9 records.map: " + read_state + "\n");

    told = errors(__LINE__, [](nativane::ui ui) {
        auto names = names_of(ui);
        auto chosen = ui.state(std::string("Ada"));
        auto name = chosen.map([=](const std::string& key) { return names.get(key).value(); });
        CHECK(name.get() == "Ada");
        auto count = chosen.map([=](const std::string&) { return names.all().size(); });
        CHECK(count.get() == 2);
        // Its own.
        auto own = names.map([=](const auto& all) { return all.size() == names.all().size(); });
        CHECK(own.get());
    });
    CHECK_EQUAL(told, "3 signal.map: " + read_records + "\n5 signal.map: " + read_records + "\n");
}

void a_line_is_told_of_once()
{
    const std::string told = errors(__LINE__, [](nativane::ui ui) {
        auto amount = ui.state(100), tip = ui.state(10);
        for (int part = 1; part < 4; ++part)
            (void)amount.map([=](int n) { return (n + tip.get() + tip.get()) / part; });
        (void)amount.map([=](int n) { return n - tip.get(); });
    });
    CHECK_EQUAL(told, "3 signal.map: " + read_state + "\n4 signal.map: " + read_state + "\n");
}

void inputs_and_nested_functions_are_read()
{
    const std::string told = errors(__LINE__, [](nativane::ui ui) {
        auto a = ui.state(1), b = ui.state(2);
        auto twice = b.map([=](int n) { return n + b.get(); });
        auto sum = a.combine(twice, [=](int, int) { return a.get() + twice.get(); });
        CHECK(sum.get() == 5);
        b.set(3);
        CHECK(sum.get() == 7);
        // A signal that is made within a function has inputs of its own.
        auto nested = a.map([=](int) {
            return b.map([=](int n) { return n + b.get(); }).handle() != 0;
        });
        CHECK(nested.get());
        // One that is also read there hides an input.
        auto hidden = a.map([=](int n) { return n + b.map(std::negate()).get(); });
        CHECK(hidden.get() == -2);
    });
    CHECK_EQUAL(told, "13 signal.map: " + read_signal + "\n");
}

void it_is_told_once_and_not_at_each_change()
{
    const messages told = run([](nativane::ui ui) {
        auto amount = ui.state(100), tip = ui.state(10);
        auto share = amount.map([=](int n) { return n > 100 ? n + tip.get() : n; });
        auto label = ui.label().text(share.map([](int n) { return std::to_string(n); }));
        ui.window().child(label);
        auto more = [=] { amount.update([](int& n) { ++n; }); };
        run_steps(ui, {more, more, more, [=] { CHECK_EQUAL(text_of(label), "113"); }});
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL((*told)[0], "signal.map: " + read_state);
}

void a_signal_in_a_row_is_told_of_once_for_all_rows()
{
    const messages told = run([](nativane::ui ui) {
        auto names = names_of(ui);
        auto unit = ui.state(std::string("kB"));
        auto list = ui.list().height(200).records(names, [=](nativane::signal<std::string> name) {
            return ui.label().text(name.map([=](const std::string& n) { return n + unit.get(); }));
        });
        ui.window().child(list);
        run_steps(ui, {[=] { names.put("Cleo"); }, [] {}});
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL((*told)[0], "signal.map: " + read_state);
}

void what_computes_no_signal_reads_what_it_likes()
{
    auto seen = std::make_shared<std::string>();
    const messages told = run([=](nativane::ui ui) {
        auto names = names_of(ui);
        auto unit = ui.state(std::string("kB"));
        auto size = unit.map([](const std::string& text) { return text.size(); });
        const auto see = [=](const char* what) {
            CHECK(unit.get().size() == size.get() && names.all().size() == 2 && names.get("Ada"));
            *seen += what;
        };
        see("build ");
        ui.window().child(ui.list().records(names, [=](nativane::signal<std::string> name) {
            see("row ");
            return ui.label().text(name.get());
        }));
        ui.window().child(ui.table().child(ui.table_column()).records(names, [=](const std::string& name) {
            see("cells ");
            return std::vector{name};
        }));
        auto host = ui.native_host().follow(size, [=](std::size_t) { see("follow "); });
        ui.window().child(host);
        auto button = ui.button().on_click([=] {
            see("handler ");
            ui.post([=] { see("posted "); });
            names.sort_by([=](const std::string& a, const std::string& b) {
                see("order ");
                return a > b;
            });
            // A function that computes, called from here.
            CHECK(unit.map([](const std::string& text) { return text.size(); }).get() == 2);
        });
        ui.window().child(button);
        run_steps(ui, {[=] { click(button); }, [] {}, [] {}});
    });
    CHECK(told->empty());
    for (const char* const what : {"build ", "row ", "cells ", "follow ", "handler ", "posted ", "order "})
        CHECK(seen->find(what) != std::string::npos);
}

void a_wrong_change_is_no_second_error()
{
    const std::string told = errors(__LINE__, [](nativane::ui ui) {
        auto a = ui.state(1), b = ui.state(2);
        (void)a.map([=](int n) { b.update([](int& other) { ++other; }); return n; });
    });
    CHECK_EQUAL(told, "2 state.update: nothing can be changed while a signal, a text of a row or an "
                      "order is computed\n");
}

#ifdef __cpp_exceptions
void an_exception_leaves_no_trace()
{
    const std::string told = errors(__LINE__, [](nativane::ui ui) {
        auto a = ui.state(1), b = ui.state(2);
        (void)a.map([](int) -> int { throw std::runtime_error("on purpose"); });
        CHECK(b.get() == 2);
    });
    CHECK_EQUAL(told, "2 signal.map: on purpose\n");
}
#endif

} // namespace

int main()
{
    RUN(what_is_no_input_is_told_with_the_line_of_the_signal);
    RUN(a_line_is_told_of_once);
    RUN(inputs_and_nested_functions_are_read);
    RUN(it_is_told_once_and_not_at_each_change);
    RUN(a_signal_in_a_row_is_told_of_once_for_all_rows);
    RUN(what_computes_no_signal_reads_what_it_likes);
    RUN(a_wrong_change_is_no_second_error);
#ifdef __cpp_exceptions
    RUN(an_exception_leaves_no_trace);
#endif
}
