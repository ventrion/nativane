// The handle of an extension: a type of its own, which is used like those of Nativane. The
// tests of the binding for Rust are the model: bindings/extension-test/tests/extension.rs. Without
// a screen the library is a stand-in, and with GTK it shows a widget.

#ifdef EXTENSION_TEST_GTK
#include <nativane.hpp>
#include <nativane/gtk.hpp>
#endif
#include <nativane_extension_test.hpp>

#include "nativane_extension_test_test.h"

#include <chrono>
#include <cmath>
#include <cstdint>
#include <functional>
#include <memory>
#include <stdexcept>
#include <string>
#include <thread>
#include <tuple>
#include <utility>
#include <vector>

#include "support.hpp"

namespace {

using nativane_extension_test::stepper;

std::string property(const stepper& of, const char* name)
{
    return nva_test_property(of.handle(), name);
}

void it_has_what_every_node_has()
{
    const auto told = run([](nativane::ui ui) {
        const auto menu = ui.menu().child(ui.menu_item().text("Reset"));
        const stepper number = stepper(ui).id("number").width(120).grow(1).enabled(ui.state(false));
        const stepper same = number.accessible_label("Amount").context_menu(menu);
        CHECK(same.focus().scroll_into_view() == number);
        ui.window().child(ui.column().children({number}));
        run_steps(ui, {[=] {
            CHECK_EQUAL(property(number, "id"), "String(\"number\")");
            CHECK_EQUAL(property(number, "kind_name"), "String(\"Stepper\")");
            CHECK_EQUAL(property(number, "enabled"), "Bool(false)");
            CHECK(std::string(nva_test_parts(number.handle())).find("more") != std::string::npos);
        }});
    });
    CHECK(told->empty());
    CHECK(nativane_extension_test_test_count() == 0);
}

void a_property_takes_a_value_or_follows_a_signal_until_the_next_one()
{
    const auto told = run([](nativane::ui ui) {
        const stepper number = stepper(ui).amount(2);
        ui.window().child(number);
        CHECK(nativane_extension_test_test_amount() == 2);
        const auto first = ui.state(3.0);
        const auto second = ui.state(4);
        number.amount(first);
        CHECK(nativane_extension_test_test_amount() == 2);
        run_steps(ui, {
            [=] {
                CHECK(nativane_extension_test_test_amount() == 3);
                CHECK_EQUAL(property(number, "value"), "String(\"3\")");
                number.amount(second.map([](int n) { return n; }));
                first.set(30);
            },
            [=] {
                CHECK(nativane_extension_test_test_amount() == 4);
                number.amount(5.5);
                CHECK(nativane_extension_test_test_amount() == 5.5);
                second.set(40);
            },
            [=] {
                CHECK(nativane_extension_test_test_amount() == 5.5);
                CHECK(nativane_extension_test_test_given() == 4);
                CHECK_EQUAL(property(number, "value"), "String(\"5.5\")");
                // One that is refused changes nothing.
                number.amount(second).amount(-1);
            },
            [=] {
                CHECK(nativane_extension_test_test_amount() == 40);
                // A number for an agent is written as C writes it, in every language.
                number.amount(0.0000001);
                CHECK_EQUAL(property(number, "value"), "String(\"1e-07\")");
                number.amount(HUGE_VAL);
                CHECK_EQUAL(property(number, "value"), "String(\"inf\")");
            },
        });
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0), "stepper.amount: the amount cannot be -1");
}

void a_handler_runs_in_the_turn_after_the_event_and_replaces_the_one_before()
{
    std::vector<std::string> log;
    auto held = std::make_shared<int>(0);
    const std::weak_ptr<int> is_held = held;
    const auto told = run([&](nativane::ui ui) {
        nativane_extension_test_test_begin(7, 0);
        const stepper number(ui);
        number.on_change([](double) { CHECK(false); });
        number.on_change([&](double now) { log.push_back("first " + std::to_string(int(now))); });
        ui.window().child(number);
        run_steps(ui, {
            [&] {
                nativane_extension_test_test_idle();
                nativane_extension_test_test_step(1);
            },
            [&, number, held = std::exchange(held, nullptr)]() mutable {
                CHECK(log.size() == 2 && log[0] == "first 7" && log[1] == "first 8");
                CHECK_EQUAL(property(number, "value"), "String(\"8\")");
                number.on_change([&log, number, held = std::exchange(held, nullptr)](double) {
                    number.on_change(
                        [&log](double now) { log.push_back("next " + std::to_string(int(now))); });
                    log.push_back("held " + std::to_string(held.use_count()));
                });
                nativane_extension_test_test_step(1);
                nativane_extension_test_test_step(1);
                CHECK(log.size() == 2);
            },
            [&, number] {
                CHECK(log.size() == 4 && log[2] == "held 1" && log[3] == "next 10");
                CHECK(is_held.expired());
#ifdef __cpp_exceptions
                number.on_change([](double) { throw std::runtime_error("no"); });
                nativane_extension_test_test_step(1);
#endif
            },
            [] {},
        });
    });
#ifdef __cpp_exceptions
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0).substr(0, 18), "stepper.on_change:");
#endif
}

void what_the_user_does_is_not_overwritten_by_what_the_application_has_heard_before()
{
    const auto told = run([](nativane::ui ui) {
        const auto state = ui.state(1.0);
        const stepper number = stepper(ui).amount(state);
        ui.window().child(number);
        const auto given = std::make_shared<int>(0);
        const auto steps = [=](double by) {
            *given = nativane_extension_test_test_given();
            nativane_extension_test_test_step(by);
            nativane_extension_test_test_step(by);
        };
        run_steps(ui, {
            // The handler sets the state: the widget has it all already.
            [=] {
                number.on_change([=](double now) { state.set(now); });
                steps(1);
            },
            [=] {
                CHECK(state.get() == 3 && nativane_extension_test_test_amount() == 3);
                CHECK(nativane_extension_test_test_given() == *given);
                // It changes the value, here to what the state has already.
                number.on_change([=](double now) { state.set(now > 3 ? 3 : now); });
                steps(1);
            },
            [=] {
                CHECK(state.get() == 3 && nativane_extension_test_test_amount() == 3);
                CHECK(nativane_extension_test_test_given() == *given + 1);
                CHECK_EQUAL(property(number, "value"), "String(\"3\")");
                // It does nothing: an edit that nobody takes over is undone.
                number.on_change([](double) {});
                steps(1);
            },
            [=] {
                CHECK(nativane_extension_test_test_amount() == 3);
                CHECK(nativane_extension_test_test_given() == *given + 1);
                state.set(4);
            },
            // But not without a signal, and the last of two values counts.
            [=] {
                CHECK(nativane_extension_test_test_amount() == 4);
                number.amount(1).on_change([=](double now) { number.amount(now * 10); });
                steps(1);
            },
            [=] {
                CHECK(nativane_extension_test_test_amount() == 30);
                CHECK(nativane_extension_test_test_given() == *given + 1);
                number.on_change([](double) {}).reset();
                CHECK(nativane_extension_test_test_amount() == 0);
            },
            [=] {
                CHECK_EQUAL(property(number, "value"), "String(\"0\")");
                // One that is given after a call waits for the event of that.
                number.reset().amount(4);
                nativane_extension_test_test_step(1);
                number.amount(6);
            },
            [=] {
                CHECK(nativane_extension_test_test_amount() == 6);
                CHECK_EQUAL(property(number, "value"), "String(\"6\")");
                nativane_extension_test_test_step(1);
            },
            [=] { CHECK(nativane_extension_test_test_amount() == 7); },
        });
    });
    CHECK(told->empty());
}

void properties_events_and_calls_have_every_type_of_value()
{
    using nativane_extension_test::tone;
    std::vector<std::string> log;
    const auto told = run([&](nativane::ui ui) {
        const auto wraps = ui.state(true);
        const auto unit = ui.state(std::string("m"));
        const auto look = ui.state(tone::strong);
        const stepper number = stepper(ui).wraps(wraps).unit(unit).tone(look);
        number.on_wraps_change([=, &log](bool now) {
            log.push_back(now ? "wraps" : "stops");
            wraps.set(now);
        });
        number.on_unit_change([=, &log](const std::string& now) {
            log.push_back(now);
            unit.set(now);
        });
        number.on_tone_change([=, &log](tone now) {
            log.push_back(name_of(now));
            look.set(now);
        });
        ui.window().child(number);
        const auto expect = [](bool is_wrapping, const std::string& with, tone in) {
            CHECK(nativane_extension_test_test_wraps() == (is_wrapping ? 1 : 0));
            CHECK_EQUAL(std::string(nativane_extension_test_test_unit()), with);
            CHECK(nativane_extension_test_test_tone() == static_cast<std::int32_t>(in));
        };
        run_steps(ui, {
            [=, &log] {
                expect(true, "m", tone::strong);
                number.wrap(false).rename("km").paint(tone::plain);
                expect(false, "km", tone::plain);
                CHECK(log.empty());
            },
            [=, &log] {
                CHECK((log == std::vector<std::string>{"stops", "km", "plain"}));
                CHECK(!wraps.get() && unit.get() == "km" && look.get() == tone::plain);
                CHECK(nativane_extension_test_test_given() == 3);
                number.wraps(true).unit("s").tone(tone::strong);
                expect(true, "s", tone::strong);
            },
            [=] {
                number.unit("a unit that is too long").tone(static_cast<tone>(7));
                expect(true, "s", tone::strong);
            },
        });
    });
    CHECK(told->size() == 2);
    CHECK_EQUAL(told->at(0),
        "stepper.unit: the unit \"a unit that is too long\" is too long");
    CHECK_EQUAL(told->at(1), "stepper.tone: there is no such tone");
}

void an_event_may_have_no_value_and_a_call_several()
{
    const auto told = run([](nativane::ui ui) {
        const auto log = std::make_shared<std::string>();
        const auto state = ui.state(96.0);
        const stepper number = stepper(ui).amount(state);
        number.on_change([=](double now) {
            *log += std::to_string(static_cast<int>(now)) + " ";
            state.set(now);
        });
        number.on_limit([=] { *log += "limit "; });
        ui.window().child(number);
        run_steps(ui, {
            [=] {
                number.step(2, 3);
                CHECK(nativane_extension_test_test_amount() == 102);
            },
            [=] { CHECK_EQUAL(*log, "98 100 limit 102 "); },
        });
    });
    CHECK(told->empty());
}

void a_drawing_goes_to_the_library_with_all_that_is_in_it()
{
    using namespace nativane_extension_test;
    const auto told = run([](nativane::ui ui) {
        const stepper number = stepper(ui);
        ui.window().child(number);
        stepper_drawing drawing;
        drawing.dot({1.5, -2}, 3, {0xff0000ff, -2})
            .panel({1, 2, 3, 4}, true, tone::strong)
            .sign("n\u00e9", {{5, 6}}, "\u20ac b", {{7, 8}, {9, 10}}, 0.5)
            .clear();
        CHECK(number.draw(drawing) == number);
        const std::vector<double> expected{2, 1.5, -2, 3, 0xff0000ff, -2, 3, 1, 2, 3, 4, 1, 2, 40, 3, 1,
            5, 6, 5, 2, 7, 8, 9, 10, 0.5, 1};
        const auto has = [=] {
            const double* numbers = nullptr;
            const std::size_t count = nativane_extension_test_test_numbers(&numbers);
            CHECK(std::vector<double>(numbers, numbers + count) == expected);
            CHECK_EQUAL(std::string(nativane_extension_test_test_text()), "n\u00e9\u20ac b");
        };
        has();
        CHECK(number.count() == 4);
        CHECK(number.find("\u20ac") == std::tuple(3.0, false));
        CHECK(number.find(" b") == std::tuple(6.0, true));
        // What is refused leaves the drawing as it was, and a result that is none is zero.
        for (int i = 0; i < 100; ++i)
            drawing.clear();
        run_steps(ui, {[=]() mutable {
            number.draw(drawing);
            CHECK(number.find("") == std::tuple(0.0, false));
            has();
        }});
    });
    CHECK((*told == std::vector<std::string>{
        "stepper.draw: the drawing is too large", "stepper.find: nothing is everywhere"}));
}

void a_value_that_waited_and_is_refused_changes_nothing()
{
    const auto told = run([](nativane::ui ui) {
        const auto state = ui.state(1.0);
        const stepper number = stepper(ui).amount(state);
        number.on_change([=](double now) { state.set(now); });
        ui.window().child(number);
        run_steps(ui, {
            [=] {
                nativane_extension_test_test_step(1);
                number.amount(-1);
            },
            [=] {
                CHECK(nativane_extension_test_test_amount() == 2);
                // The signal is still followed.
                state.set(8);
            },
            [] { CHECK(nativane_extension_test_test_amount() == 8); },
        });
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0), "stepper.amount: the amount cannot be -1");
}

void an_agent_reads_what_the_widget_keeps_and_not_what_it_was_given()
{
    const auto told = run([](nativane::ui ui) {
        const auto state = ui.state(1.0);
        const stepper number = stepper(ui).amount(state);
        ui.window().child(number);
        const auto shows = [=](double amount, const char* value) {
            CHECK(nativane_extension_test_test_amount() == amount);
            CHECK_EQUAL(property(number, "value"), value);
        };
        run_steps(ui, {
            // The signal says 1, and the widget has gone from there to 8.
            [] { nativane_extension_test_test_lead(8); },
            [=] {
                CHECK(nativane_extension_test_test_calls() == 2);
                shows(8, "String(\"8\")");
                state.set(2);
            },
            [=] {
                shows(2, "String(\"2\")");
                // What it was led to is no longer what it has.
                state.set(8);
            },
            [=] {
                shows(8, "String(\"8\")");
                nativane_extension_test_test_lead(9);
            },
            [=] {
                // A value takes the place of the signal also then.
                number.amount(8);
                shows(9, "String(\"9\")");
                state.set(3);
            },
            [=] {
                shows(9, "String(\"9\")");
                nativane_extension_test_test_lead(10);
                number.amount(9);
            },
            [=] {
                shows(10, "String(\"10\")");
                number.amount(4);
                shows(4, "String(\"4\")");
                nativane_extension_test_test_lead(5);
            },
            [=] {
                shows(5, "String(\"5\")");
                // A status that there is not is as 0.
                nativane_extension_test_test_keep_with(2);
                number.amount(4);
                CHECK_EQUAL(property(number, "value"), "String(\"4\")");
                nativane_extension_test_test_keep_with(NATIVANE_EXTENSION_TEST_KEPT);
            },
        });
    });
    CHECK(told->empty());
}

void a_handler_that_takes_over_what_the_widget_keeps_gives_nothing_back()
{
    const auto told = run([](nativane::ui ui) {
        const auto state = ui.state(1.0);
        const stepper number = stepper(ui).amount(state);
        number.on_change([=](double now) { state.set(now); });
        ui.window().child(number);
        run_steps(ui, {
            [] { nativane_extension_test_test_lead(8); },
            [=] {
                CHECK(state.get() == 8);
                CHECK(nativane_extension_test_test_calls() == 1);
                CHECK_EQUAL(property(number, "value"), "String(\"8\")");
                state.set(1);
            },
            [=] {
                // It is known to have it still, also after a value that is refused.
                CHECK(nativane_extension_test_test_calls() == 2);
                CHECK_EQUAL(property(number, "value"), "String(\"8\")");
                number.amount(-1);
                CHECK_EQUAL(property(number, "value"), "String(\"8\")");
                state.set(8);
            },
            [=] {
                CHECK(nativane_extension_test_test_calls() == 3);
                CHECK(nativane_extension_test_test_amount() == 8);
                CHECK_EQUAL(property(number, "value"), "String(\"8\")");
            },
        });
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0), "stepper.amount: the amount cannot be -1");
}

void the_instance_is_freed_when_its_node_ends_whatever_ends_that()
{
    int calls = 0;
    const auto told = run([&](nativane::ui ui) {
        const stepper number = stepper(ui).amount(ui.state(1));
        const auto window = ui.window().child(ui.label());
        ui.window().child(number);
        number.on_change([&calls, number](double) {
            ++calls;
            number.destroy();
        });
        run_steps(ui, {
            [] {
                nativane_extension_test_test_step(1);
                nativane_extension_test_test_step(1);
                CHECK(nativane_extension_test_test_count() == 1);
            },
            [&, number, window, ui] {
                CHECK(calls == 1 && nativane_extension_test_test_count() == 0);
                number.amount(2).on_change([](double) {}).reset().width(1);
                window.child(ui.column());
                ui.window().child(stepper(ui)).close();
                CHECK(nativane_extension_test_test_count() == 1);
            },
            [=] {
                CHECK(nativane_extension_test_test_count() == 0);
                // The end of the application ends this one.
                stepper(ui).amount(ui.state(1));
            },
        });
    });
    CHECK(nativane_extension_test_test_count() == 0);
    CHECK(told->size() == 5);
    for (std::size_t i = 0; i < 4; ++i)
        CHECK(told->at(i).substr(0, 8) == "stepper.");
}

/// With an event that only the package hears.
class asked : public stepper {
public:
    using stepper::stepper;

    template <class F>
    asked on_ask(F&& handler,
        std::source_location where = std::source_location::current()) const
    {
        hear<nativane::nothing>("on_ask", std::forward<F>(handler),
            &nativane_extension_test_stepper_test_on_ask, where);
        return *this;
    }

    void ask(std::source_location where = std::source_location::current()) const
    {
        call("ask", &nativane_extension_test_stepper_test_ask_of, where);
    }
};

void an_internal_event_is_heard_at_once_and_only_computes()
{
    int asked_times = 0;
    const auto told = run([&](nativane::ui ui) {
        const auto state = ui.state(0);
        const asked number = asked(ui);
        ui.window().child(number);
        number.on_ask([&, number, state] {
            // The library may be called, but it is not heard within itself.
            nativane_extension_test_test_ask();
            number.amount(++asked_times);
            // While the interface is built, an error would keep it from being shown.
            if (asked_times > 1)
                state.set(1);
        });
        nativane_extension_test_test_ask();
        CHECK(asked_times == 1 && nativane_extension_test_test_amount() == 1);
        run_steps(ui, {
            [&] {
                // Its error comes in the next turn, in which a handler may set a state.
                nativane_extension_test_test_ask();
                CHECK(asked_times == 2);
            },
            [=] {
                CHECK(state.get() == 0);
#ifdef __cpp_exceptions
                number.on_ask([] { throw std::runtime_error("no"); });
                nativane_extension_test_test_ask();
                nativane_extension_test_test_ask();
#endif
            },
            [&, number] {
                // Another function takes the place of the one before, also while that runs.
                number.on_ask([&, number] { number.on_ask([&] { asked_times = 7; }); });
                nativane_extension_test_test_ask();
                CHECK(asked_times == 2);
                nativane_extension_test_test_ask();
                CHECK(asked_times == 7);
            },
        });
    });
    const std::string refused
        = "state.set: nothing can be changed while a signal, a text of a row or an order is "
          "computed";
#ifdef __cpp_exceptions
    CHECK(told->size() == 3);
    CHECK_EQUAL(told->at(1), "stepper.on_ask: no");
#else
    CHECK(told->size() == 1);
#endif
    CHECK_EQUAL(told->at(0), refused);
}

void an_event_that_waits_does_not_run_after_an_internal_event_has_ended_its_node()
{
    int changed = 0;
    const auto told = run([&](nativane::ui ui) {
        const asked number(ui);
        ui.window().child(number);
        number.on_ask([=] { number.destroy(); });
        number.on_change([&](double) { ++changed; });
        run_steps(ui, {
            [] {
                // It waits for its turn when the code of the package ends the node.
                nativane_extension_test_test_step(1);
                nativane_extension_test_test_ask();
            },
        });
    });
    CHECK(told->empty());
    CHECK(changed == 0);
}

void an_instance_is_never_freed_within_an_internal_event()
{
    const auto make = [](nativane::ui ui, bool is_around, bool has_failed) {
        const auto around = ui.column();
        const asked number(ui);
        ui.window().child(ui.column().child(around.child(number)));
        number.on_ask([=] {
            is_around ? around.destroy() : number.destroy();
#ifdef __cpp_exceptions
            if (has_failed)
                throw std::runtime_error("a fault");
#endif
            (void)has_failed;
        });
        return number;
    };
    const auto freed_within = &nativane_extension_test_test_freed_within;
    const auto told = run([&](nativane::ui ui) {
        ui.window().child(ui.label());
        run_steps(ui, {
            [=] {
                // Its own code has destroyed the node, or what is around it.
                make(ui, false, false);
                nativane_extension_test_test_ask();
                CHECK(freed_within() == -1);
            },
            [=] {
                CHECK(freed_within() == 0);
                make(ui, true, false);
                nativane_extension_test_test_ask();
                CHECK(freed_within() == -1);
            },
            [=] {
                CHECK(freed_within() == 0);
                make(ui, false, true);
                nativane_extension_test_test_ask();
                CHECK(freed_within() == -1);
            },
            [=] {
                CHECK(freed_within() == 0);
                // In a call of the application the library is not done before that has
                // returned.
                make(ui, false, false).ask();
                CHECK(freed_within() == 0);
            },
            [=] {
                // No turn comes any more.
                make(ui, false, false);
                ui.quit();
                nativane_extension_test_test_ask();
                CHECK(freed_within() == -1);
            },
        });
    });
    CHECK(freed_within() == 0 && nativane_extension_test_test_count() == 0);
#ifdef __cpp_exceptions
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0), "stepper.on_ask: a fault");
#else
    CHECK(told->empty());
#endif
}

void an_error_names_the_line_of_the_application()
{
    std::vector<std::string> all;
    const auto add = [&](const nativane::error& one) {
        CHECK_EQUAL(one.where().file_name(), __FILE__);
        all.push_back(std::to_string(one.where().line()) + " " + one.type() + "." + one.method());
    };
    const std::string here = std::to_string(__LINE__ + 5);
    nativane::app wrong("org.example.Test");
    nativane::run_error error;
    const int status = wrong.run(
        [](nativane::ui ui) {
            stepper(ui).amount(-1);
            nativane_extension_test_test_begin(-1, 1);
            stepper(ui).amount(-2).on_change([](double) {}).reset().width(-3);
        },
        error);
    CHECK(status != 0);
    for (const nativane::error& one : error.errors())
        add(one);
    CHECK(all.size() == 2);
    CHECK_EQUAL(all[0], here + " stepper.amount");
    CHECK_EQUAL(all[1], std::to_string(std::stoi(here) + 2) + " stepper.new");
    CHECK(nativane_extension_test_test_count() == 0);

    // In a later value of a signal, that of the call which was given the signal.
    all.clear();
    unsigned line = 0;
    nativane::app later("org.example.Test");
    later.on_error(add);
    const int ended = later.run([&](nativane::ui ui) {
        const auto amount = ui.state(1);
        line = __LINE__ + 1;
        ui.window().child(stepper(ui).amount(amount));
        run_steps(ui, {[=] { amount.set(-7); }, [] {}});
    });
    CHECK(ended == 0 && all.size() == 1);
    CHECK_EQUAL(all[0], std::to_string(line) + " stepper.amount");
}

void an_agent_enters_a_value_and_clicks_a_part()
{
    const auto told = run([](nativane::ui ui) {
        const auto amount = ui.state(3.0);
        const stepper number = stepper(ui).amount(amount);
        number.on_change([=](double now) { amount.set(now); });
        ui.window().child(number);
        run_steps(ui, {
            [=] { perform(number.handle(), "type 12"); },
            [=] {
                // The event comes after the turn in which the agent acts.
                if (!shown_by_now(amount.get() == 12))
                    return;
                CHECK(amount.get() == 12);
                perform(number.handle(), "part more");
            },
            [=] {
                // The event comes after the turn in which the agent acts.
                if (!shown_by_now(amount.get() == 13))
                    return;
                CHECK(amount.get() == 13);
                perform(number.handle(), "type many");
            },
            [=] { CHECK(amount.get() == 13); },
        });
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0), "stepper.enter: \"many\" is no number");
}

void an_event_takes_its_turn_among_the_posted_functions()
{
    std::vector<std::string> log;
    const auto told = run([&](nativane::ui ui) {
        const stepper number = stepper(ui).on_change([&](double) { log.push_back("heard"); });
        ui.window().child(number);
        run_steps(ui, {
            [&, ui] {
                ui.post([&] { log.push_back("before"); });
                nativane_extension_test_test_step(1);
                ui.post([&] { log.push_back("after"); });
            },
            [&] { CHECK((log == std::vector<std::string>{"before", "heard", "after"})); },
        });
    });
    CHECK(told->empty());
}

/// Has the last instance do this whenever it learns that an event was handled. It has to
/// live for as long.
void on_heard(std::function<void()>& run)
{
    nativane_extension_test_test_on_heard(
        [](void* data) -> std::int32_t {
            (*static_cast<std::function<void()>*>(data))();
            return 0;
        },
        &run);
}

std::string heard() { return nativane_extension_test_test_heard(); }

void the_library_learns_that_an_event_was_handled_after_all_that_this_has_caused()
{
    std::vector<std::string> log;
    std::function<void()> look;
    const auto told = run([&](nativane::ui ui) {
        // The handler rounds the number, which comes to the widget by three states.
        const auto first = ui.state(0.0), second = ui.state(0.0), third = ui.state(0.0);
        const stepper number = stepper(ui).amount(third).on_change([&, first](double now) {
            log.push_back("handler" + heard());
            first.set(std::round(now));
        });
        number.follow(first, [=](double now) { second.set(now); });
        number.follow(second, [=](double now) { third.set(now); });
        ui.window().child(number);
        look = [&, number] { log.push_back(property(number, "value")); };
        on_heard(look);
        run_steps(ui, {
            [] { nativane_extension_test_test_step(3.4); },
            [] {},
            [&, ui, number] {
                CHECK((log == std::vector<std::string>{"handler", "String(\"3\")"}));
                CHECK_EQUAL(heard(), "change 3;");
                // What the handler itself has posted comes before it too.
                log.clear();
                number.on_change([&, ui](double) { ui.post([&] { log.push_back("posted"); }); });
                nativane_extension_test_test_step(1);
            },
            [] {},
            [&] { CHECK((log == std::vector<std::string>{"posted", "String(\"3\")"})); },
        });
    });
    CHECK(told->empty());
}

void the_library_learns_of_each_event_once_and_without_a_handler()
{
    const auto told = run([](nativane::ui ui) {
        const stepper number(ui);
        ui.window().child(number);
        run_steps(ui, {
            [] {
                nativane_extension_test_test_step(60);
                nativane_extension_test_test_step(40);
                nativane_extension_test_test_step(-1);
            },
            [] {},
            [=] {
                CHECK_EQUAL(heard(), "change 99;change 99;limit 99;change 99;");
                // A handler that replaces itself takes none away, nor does one that fails.
                number.on_change([=](double) {
                    number.on_change([](double) {
#ifdef __cpp_exceptions
                        throw std::runtime_error("no");
#endif
                    });
                });
                nativane_extension_test_test_step(1);
                nativane_extension_test_test_step(-2);
                number.amount(5).rename("kg").wrap(true);
            },
            [] {},
            [] {
                CHECK_EQUAL(heard(),
                    "change 99;change 99;limit 99;change 99;change 5;limit 5;change 5;");
            },
        });
    });
#ifdef __cpp_exceptions
    CHECK(told->size() == 1);
#else
    CHECK(told->empty());
#endif
}

void much_that_is_posted_does_not_bring_it_before_the_handler()
{
    std::vector<std::string> log;
    std::function<void()> look = [&] { log.push_back("heard"); };
    const auto told = run([&](nativane::ui ui) {
        ui.window().child(stepper(ui).on_change([&](double) { log.push_back("handler"); }));
        on_heard(look);
        const auto work = [&](const char* name) {
            return [&log, name] {
                // Each takes more than all of a turn has.
                const auto end = std::chrono::steady_clock::now() + std::chrono::milliseconds(9);
                while (std::chrono::steady_clock::now() < end) {
                }
                log.push_back(name);
            };
        };
        run_steps(ui, {
            [=] {
                ui.post(work("before"));
                ui.post(work("before"));
                nativane_extension_test_test_step(1);
                ui.post(work("after"));
                ui.post(work("after"));
            },
            [] {},
            [&] {
                CHECK((log == std::vector<std::string>{
                           "before", "before", "handler", "after", "after", "heard"}));
            },
        });
    });
    CHECK(told->empty());
}

void the_library_does_not_learn_of_it_once_the_node_has_ended()
{
    // The handler ends the node, or what it has posted does, or it ends the application.
    for (const int way : {0, 1, 2}) {
        const auto told = run([=](nativane::ui ui) {
            const stepper number(ui);
            number.on_change([=](double) {
                if (way == 0)
                    number.destroy();
                else if (way == 1)
                    ui.post([=] { number.destroy(); });
                else
                    ui.quit();
            });
            ui.window().child(ui.column().child(number));
            run_steps(ui, {
                [] { nativane_extension_test_test_step(1); },
                [] {},
                [] { CHECK(nativane_extension_test_test_count() == 0); },
            });
        });
        CHECK_EQUAL(heard(), "");
        CHECK(told->empty());
    }
}

void the_library_may_be_called_when_it_learns_of_an_event()
{
    std::function<void()> give;
    const auto told = run([&](nativane::ui ui) {
        const stepper number(ui);
        ui.window().child(number);
        give = [=] { number.amount(20); };
        run_steps(ui, {
            [] {
                // It tells of another event within it.
                nativane_extension_test_test_when_heard(2, 0);
                nativane_extension_test_test_step(1);
            },
            [] {},
            [] {},
            [] {},
            [&] {
                CHECK_EQUAL(heard(), "change 1;change 3;");
                on_heard(give);
                nativane_extension_test_test_step(1);
            },
            [] {},
            [=] {
                CHECK(nativane_extension_test_test_amount() == 20);
                CHECK_EQUAL(property(number, "value"), "String(\"20\")");
                nativane_extension_test_test_when_heard(0, 1);
                nativane_extension_test_test_step(1);
            },
            [] {},
            [] {},
        });
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0), "stepper.change_heard: it has ended");
}

void a_value_of_an_enum_that_is_unknown_runs_no_handler()
{
    using nativane_extension_test::tone;
    std::vector<std::string> log;
    std::vector<std::string> all;
    unsigned handled = 0, made = 0;
    nativane::app app("org.example.Test");
    app.on_error([&](const nativane::error& one) {
        all.push_back(std::to_string(one.where().line()) + " " + one.type() + "." + one.method()
            + ": " + one.message());
    });
    const int status = app.run([&](nativane::ui ui) {
        const stepper number = stepper(ui).tone(ui.state(tone::plain));
        handled = __LINE__ + 1;
        number.on_tone_change([&](tone now) { log.push_back(name_of(now)); });
        ui.window().child(number);
        run_steps(ui, {
            [] {
                nativane_extension_test_test_tell_tone(7);
                nativane_extension_test_test_tell_tone(2);
            },
            [&] {
                CHECK((log == std::vector<std::string>{"strong"}));
                // The signal is compared as after every event.
                nativane_extension_test_test_tell_tone(7);
            },
            [&, ui, number] {
                CHECK(nativane_extension_test_test_tone() == static_cast<std::int32_t>(tone::plain));
                number.destroy();
                // Without a handler, the line that has made the node.
                made = __LINE__ + 1;
                const stepper other(ui);
                ui.window().child(other);
                nativane_extension_test_test_tell_tone(8);
            },
            [] {},
        });
    });
    CHECK(status == 0 && all.size() == 3);
    const auto expected = [](unsigned line, const char* value) {
        return std::to_string(line) + " stepper.on_tone_change: the library tells the value "
            + value + ", which this binding does not know";
    };
    CHECK_EQUAL(all[0], expected(handled, "7"));
    CHECK_EQUAL(all[1], expected(handled, "7"));
    CHECK_EQUAL(all[2], expected(made, "8"));
}

/// The contract forbids a call of a function within `free`, which must not end the program.
void a_library_that_tells_within_free_is_tolerated()
{
    const auto told = run([](nativane::ui ui) {
        const stepper number = stepper(ui).on_change([](double) { CHECK(false); });
        ui.window().child(number);
        run_steps(ui, {
            [=] {
                nativane_extension_test_test_tell_on_free();
                number.destroy();
            },
            [] { CHECK(nativane_extension_test_test_count() == 0); },
        });
    });
    CHECK(told->empty());
}

void another_thread_is_refused_before_anything_is_touched()
{
    const auto told = run([](nativane::ui ui) {
        const stepper number = stepper(ui).amount(2);
        ui.window().child(number);
        run_steps(ui, {
            [=] {
                const std::string text = printed([&] {
                    std::thread([=] { number.amount(3).reset().on_change([](double) {}); }).join();
                });
                for (const char* method : {"stepper.amount: ", "stepper.reset: ",
                         "stepper.on_change: "})
                    CHECK(text.find(method) != std::string::npos);
            },
            [] { CHECK(nativane_extension_test_test_amount() == 2); },
        });
    });
    CHECK(told->empty());
}

/// A binding that was written for the next version of the library.
struct newer_library : nativane_extension_test::detail::stepper_library {
    static constexpr std::uint32_t needs = NATIVANE_EXTENSION_TEST_VERSION + 1;
};

struct newer : nativane::extension<newer, newer_library> {
    static constexpr const char* kind_name = "newer";
    static constexpr const char* described_name = "Newer";
    explicit newer(const nativane::ui& ui,
        std::source_location where = std::source_location::current())
        : extension(ui, where)
    {
    }
};

void a_library_that_does_not_serve_is_an_error_of_new()
{
    const auto told = run([](nativane::ui ui) {
        ui.window();
        run_steps(ui, {[=] {
            newer(ui).width(1).destroy();
            CHECK(nativane_extension_test_test_count() == 0);
        }});
    });
    CHECK(told->size() == 1);
    CHECK_EQUAL(told->at(0), "newer.new: the library has the version 0.1, and this needs 0.2");
}

/// One whose widget is shown by a function that says that there is no screen.
struct unseen_library : nativane_extension_test::detail::stepper_library {
    static nva_status show(nva_node, void*) { return NVA_ERROR_CAPABILITY; }
};

struct unseen : nativane::extension<unseen, unseen_library> {
    static constexpr const char* kind_name = "unseen";
    static constexpr const char* described_name = "Unseen";
    explicit unseen(const nativane::ui& ui,
        std::source_location where = std::source_location::current())
        : extension(ui, where)
    {
    }
};

void without_a_screen_the_instance_is_made_and_its_widget_is_not_shown()
{
    // The stand-in has nothing that could be shown.
    nativane_extension_test_test_show_something(1);
    const auto told = run([](nativane::ui ui) {
        ui.window().child(unseen(ui));
        run_steps(ui, {[] { CHECK(nativane_extension_test_test_count() == 1); }});
    });
    nativane_extension_test_test_show_something(0);
    CHECK(told->empty());
}

void it_follows_a_signal_of_the_application()
{
    std::vector<int> followed;
    const auto told = run([&](nativane::ui ui) {
        const auto level = ui.state(2);
        const stepper number = stepper(ui);
        CHECK(number.follow(level, [&](int now) { followed.push_back(now); }).amount(1) == number);
        ui.window().child(number);
        run_steps(ui, {
            [=] { level.set(3); },
            [&] { CHECK((followed == std::vector<int>{2, 3})); },
        });
    });
    CHECK(told->empty());
}

} // namespace

int main()
{
    RUN(it_has_what_every_node_has);
    RUN(a_property_takes_a_value_or_follows_a_signal_until_the_next_one);
    RUN(a_handler_runs_in_the_turn_after_the_event_and_replaces_the_one_before);
    RUN(what_the_user_does_is_not_overwritten_by_what_the_application_has_heard_before);
    RUN(properties_events_and_calls_have_every_type_of_value);
    RUN(an_event_may_have_no_value_and_a_call_several);
    RUN(a_drawing_goes_to_the_library_with_all_that_is_in_it);
    RUN(a_value_that_waited_and_is_refused_changes_nothing);
    RUN(an_agent_reads_what_the_widget_keeps_and_not_what_it_was_given);
    RUN(a_handler_that_takes_over_what_the_widget_keeps_gives_nothing_back);
    RUN(the_instance_is_freed_when_its_node_ends_whatever_ends_that);
    RUN(an_internal_event_is_heard_at_once_and_only_computes);
    RUN(an_event_that_waits_does_not_run_after_an_internal_event_has_ended_its_node);
    RUN(an_instance_is_never_freed_within_an_internal_event);
    RUN(an_error_names_the_line_of_the_application);
    RUN(an_agent_enters_a_value_and_clicks_a_part);
    RUN(an_event_takes_its_turn_among_the_posted_functions);
    RUN(the_library_learns_that_an_event_was_handled_after_all_that_this_has_caused);
    RUN(the_library_learns_of_each_event_once_and_without_a_handler);
    RUN(much_that_is_posted_does_not_bring_it_before_the_handler);
    RUN(the_library_does_not_learn_of_it_once_the_node_has_ended);
    RUN(the_library_may_be_called_when_it_learns_of_an_event);
    RUN(a_value_of_an_enum_that_is_unknown_runs_no_handler);
    RUN(a_library_that_tells_within_free_is_tolerated);
    RUN(another_thread_is_refused_before_anything_is_touched);
    RUN(a_library_that_does_not_serve_is_an_error_of_new);
    RUN(without_a_screen_the_instance_is_made_and_its_widget_is_not_shown);
    RUN(it_follows_a_signal_of_the_application);
}
