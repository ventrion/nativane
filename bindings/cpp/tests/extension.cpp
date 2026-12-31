// The handle of an extension: a type of its own, which is used like those of Nativane. The
// tests of the binding for Rust are the model: bindings/extension-test/tests/extension.rs. Without
// a screen the library is a stand-in, and with GTK it shows a widget.

#ifdef SAMPLE_GTK
#include <nativane.hpp>
#include <nativane/gtk.hpp>
#endif
#include <nativane_sample.hpp>

#include "nativane_sample_test.h"

#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "support.hpp"

namespace {

using nativane_sample::stepper;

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
            CHECK_EQUAL(property(number, "kind_name"), "String(\"stepper\")");
            CHECK_EQUAL(property(number, "enabled"), "Bool(false)");
            CHECK(std::string(nva_test_parts(number.handle())).find("more") != std::string::npos);
        }});
    });
    CHECK(told->empty());
    CHECK(nativane_sample_test_count() == 0);
}

void a_property_takes_a_value_or_follows_a_signal_until_the_next_one()
{
    const auto told = run([](nativane::ui ui) {
        const stepper number = stepper(ui).amount(2);
        ui.window().child(number);
        CHECK(nativane_sample_test_amount() == 2);
        const auto first = ui.state(3.0);
        const auto second = ui.state(4);
        number.amount(first);
        CHECK(nativane_sample_test_amount() == 2);
        run_steps(ui, {
            [=] {
                CHECK(nativane_sample_test_amount() == 3);
                CHECK_EQUAL(property(number, "value"), "String(\"3\")");
                number.amount(second.map([](int n) { return n; }));
                first.set(30);
            },
            [=] {
                CHECK(nativane_sample_test_amount() == 4);
                number.amount(5.5);
                CHECK(nativane_sample_test_amount() == 5.5);
                second.set(40);
            },
            [=] {
                CHECK(nativane_sample_test_amount() == 5.5);
                CHECK(nativane_sample_test_given() == 4);
                CHECK_EQUAL(property(number, "value"), "String(\"5.5\")");
                // One that is refused changes nothing.
                number.amount(second).amount(-1);
            },
            [=] { CHECK(nativane_sample_test_amount() == 40); },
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
        nativane_sample_test_begin(7, 0);
        const stepper number(ui);
        number.on_change([](double) { CHECK(false); });
        number.on_change([&](double now) { log.push_back("first " + std::to_string(int(now))); });
        ui.window().child(number);
        run_steps(ui, {
            [&] {
                nativane_sample_test_idle();
                nativane_sample_test_step(1);
            },
            [&, number, held = std::exchange(held, nullptr)]() mutable {
                CHECK(log.size() == 2 && log[0] == "first 7" && log[1] == "first 8");
                CHECK_EQUAL(property(number, "value"), "String(\"8\")");
                number.on_change([&log, number, held = std::exchange(held, nullptr)](double) {
                    number.on_change(
                        [&log](double now) { log.push_back("next " + std::to_string(int(now))); });
                    log.push_back("held " + std::to_string(held.use_count()));
                });
                nativane_sample_test_step(1);
                nativane_sample_test_step(1);
                CHECK(log.size() == 2);
            },
            [&, number] {
                CHECK(log.size() == 4 && log[2] == "held 1" && log[3] == "next 10");
                CHECK(is_held.expired());
#ifdef __cpp_exceptions
                number.on_change([](double) { throw std::runtime_error("no"); });
                nativane_sample_test_step(1);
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
            *given = nativane_sample_test_given();
            nativane_sample_test_step(by);
            nativane_sample_test_step(by);
        };
        run_steps(ui, {
            // The handler sets the state: the widget has it all already.
            [=] {
                number.on_change([=](double now) { state.set(now); });
                steps(1);
            },
            [=] {
                CHECK(state.get() == 3 && nativane_sample_test_amount() == 3);
                CHECK(nativane_sample_test_given() == *given);
                // It changes the value, here to what the state has already.
                number.on_change([=](double now) { state.set(now > 3 ? 3 : now); });
                steps(1);
            },
            [=] {
                CHECK(state.get() == 3 && nativane_sample_test_amount() == 3);
                CHECK(nativane_sample_test_given() == *given + 1);
                CHECK_EQUAL(property(number, "value"), "String(\"3\")");
                // It does nothing: an edit that nobody takes over is undone.
                number.on_change([](double) {});
                steps(1);
            },
            [=] {
                CHECK(nativane_sample_test_amount() == 3);
                CHECK(nativane_sample_test_given() == *given + 1);
                state.set(4);
            },
            // But not without a signal, and the last of two values counts.
            [=] {
                CHECK(nativane_sample_test_amount() == 4);
                number.amount(1).on_change([=](double now) { number.amount(now * 10); });
                steps(1);
            },
            [=] {
                CHECK(nativane_sample_test_amount() == 30);
                CHECK(nativane_sample_test_given() == *given + 1);
                number.on_change([](double) {}).reset();
                CHECK(nativane_sample_test_amount() == 0);
            },
            [=] {
                CHECK_EQUAL(property(number, "value"), "String(\"0\")");
                // One that is given after a call waits for the event of that.
                number.reset().amount(4);
                nativane_sample_test_step(1);
                number.amount(6);
            },
            [=] {
                CHECK(nativane_sample_test_amount() == 6);
                CHECK_EQUAL(property(number, "value"), "String(\"6\")");
                nativane_sample_test_step(1);
            },
            [=] { CHECK(nativane_sample_test_amount() == 7); },
        });
    });
    CHECK(told->empty());
}

void properties_events_and_calls_have_every_type_of_value()
{
    using nativane_sample::tone;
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
            CHECK(nativane_sample_test_wraps() == (is_wrapping ? 1 : 0));
            CHECK_EQUAL(std::string(nativane_sample_test_unit()), with);
            CHECK(nativane_sample_test_tone() == static_cast<std::int32_t>(in));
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
                CHECK(nativane_sample_test_given() == 3);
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
                CHECK(nativane_sample_test_amount() == 102);
            },
            [=] { CHECK_EQUAL(*log, "98 100 limit 102 "); },
        });
    });
    CHECK(told->empty());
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
                nativane_sample_test_step(1);
                number.amount(-1);
            },
            [=] {
                CHECK(nativane_sample_test_amount() == 2);
                // The signal is still followed.
                state.set(8);
            },
            [] { CHECK(nativane_sample_test_amount() == 8); },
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
                nativane_sample_test_step(1);
                nativane_sample_test_step(1);
                CHECK(nativane_sample_test_count() == 1);
            },
            [&, number, window, ui] {
                CHECK(calls == 1 && nativane_sample_test_count() == 0);
                number.amount(2).on_change([](double) {}).reset().width(1);
                window.child(ui.column());
                ui.window().child(stepper(ui)).close();
                CHECK(nativane_sample_test_count() == 1);
            },
            [=] {
                CHECK(nativane_sample_test_count() == 0);
                // The end of the application ends this one.
                stepper(ui).amount(ui.state(1));
            },
        });
    });
    CHECK(nativane_sample_test_count() == 0);
    CHECK(told->size() == 5);
    for (std::size_t i = 0; i < 4; ++i)
        CHECK(told->at(i).substr(0, 8) == "stepper.");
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
            nativane_sample_test_begin(-1, 1);
            stepper(ui).amount(-2).on_change([](double) {}).reset().width(-3);
        },
        error);
    CHECK(status != 0);
    for (const nativane::error& one : error.errors())
        add(one);
    CHECK(all.size() == 2);
    CHECK_EQUAL(all[0], here + " stepper.amount");
    CHECK_EQUAL(all[1], std::to_string(std::stoi(here) + 2) + " stepper.new");
    CHECK(nativane_sample_test_count() == 0);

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

} // namespace

int main()
{
    RUN(it_has_what_every_node_has);
    RUN(a_property_takes_a_value_or_follows_a_signal_until_the_next_one);
    RUN(a_handler_runs_in_the_turn_after_the_event_and_replaces_the_one_before);
    RUN(what_the_user_does_is_not_overwritten_by_what_the_application_has_heard_before);
    RUN(properties_events_and_calls_have_every_type_of_value);
    RUN(an_event_may_have_no_value_and_a_call_several);
    RUN(a_value_that_waited_and_is_refused_changes_nothing);
    RUN(the_instance_is_freed_when_its_node_ends_whatever_ends_that);
    RUN(an_error_names_the_line_of_the_application);
    RUN(an_agent_enters_a_value_and_clicks_a_part);
}
