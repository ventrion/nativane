#include <nativane.hpp>

#include <algorithm>
#include <chrono>
#include <cstddef>
#include <optional>
#include <string>
#include <thread>
#include <utility>
#include <vector>

namespace {

struct Expense {
    int number;
    std::string what;
    long long cents;
    bool shared;
};

struct Removed {
    std::size_t index;
    Expense expense;
};

using expenses_t = std::vector<Expense>;
using removed_t = std::vector<Removed>;

std::string trimmed(const std::string& text)
{
    const auto first = text.find_first_not_of(" \t");
    if (first == std::string::npos)
        return {};
    return text.substr(first, text.find_last_not_of(" \t") - first + 1);
}

std::string money(long long cents)
{
    std::string fraction = std::to_string(cents % 100);
    if (fraction.size() < 2)
        fraction.insert(0, "0");
    return std::to_string(cents / 100) + "." + fraction;
}

// Accepts "12", "12.5", "0.01" and ".5"; rejects signs, commas, exponents and zero.
std::optional<long long> parse_amount(const std::string& text)
{
    const auto dot = text.find('.');
    const std::string whole = text.substr(0, dot);
    const std::string fraction = dot == std::string::npos ? "" : text.substr(dot + 1);
    if (dot != std::string::npos && (fraction.empty() || fraction.size() > 2))
        return std::nullopt;
    if (whole.empty() && dot == std::string::npos)
        return std::nullopt;
    if (whole.size() > 12)
        return std::nullopt;
    for (const char c : whole)
        if (c < '0' || c > '9')
            return std::nullopt;
    for (const char c : fraction)
        if (c < '0' || c > '9')
            return std::nullopt;

    long long value = whole.empty() ? 0 : std::stoll(whole) * 100;
    if (!fraction.empty()) {
        value += (fraction[0] - '0') * 10;
        if (fraction.size() == 2)
            value += fraction[1] - '0';
    }
    if (value <= 0)
        return std::nullopt;
    return value;
}

// One row of the list. Its checkbox writes into the state; its button removes
// the expense and remembers where it was, for Undo.
nativane::row make_row(nativane::ui ui, const Expense& e,
    nativane::state<expenses_t> expenses, nativane::state<removed_t> removed,
    nativane::state<bool> asked)
{
    const std::string suffix = std::to_string(e.number);
    const int number = e.number;
    auto row = ui.row().id("expense-" + suffix).gap(8).align(nativane::align::center);
    auto text = ui.label().id("text-" + suffix).grow(1).text(e.what + ": " + money(e.cents));
    auto shared = ui.checkbox()
                      .id("shared-" + suffix)
                      .text("Shared")
                      .checked(e.shared)
                      .on_change([=](bool is_shared) {
                          expenses.update([=](expenses_t& all) {
                              for (auto& item : all)
                                  if (item.number == number)
                                      item.shared = is_shared;
                          });
                      });
    auto remove = ui.button().id("delete-" + suffix).text("Delete").on_click([=] {
        const expenses_t all = expenses.get();
        const auto found = std::find_if(all.begin(), all.end(),
            [number](const Expense& item) { return item.number == number; });
        if (found == all.end())
            return;
        const Removed gone{static_cast<std::size_t>(found - all.begin()), *found};
        removed.update([=](removed_t& stack) { stack.push_back(gone); });
        expenses.update([number](expenses_t& all_now) {
            std::erase_if(all_now, [number](const Expense& item) { return item.number == number; });
        });
        asked.set(false);
        row.destroy();
    });
    row.child(text).child(shared).child(remove);
    return row;
}

void build(nativane::ui ui)
{
    auto expenses = ui.state(expenses_t{});
    auto removed = ui.state(removed_t{});
    auto made = ui.state(0);
    auto people = ui.state(2);
    auto asked = ui.state(false);
    auto what_text = ui.state(std::string{});
    auto amount_text = ui.state(std::string{});
    auto rate_milli = ui.state(0LL);
    auto fetching = ui.state(false);

    auto total = expenses.map([](const expenses_t& all) {
        long long sum = 0;
        for (const auto& item : all)
            sum += item.cents;
        return sum;
    });
    auto shared_total = expenses.map([](const expenses_t& all) {
        long long sum = 0;
        for (const auto& item : all)
            if (item.shared)
                sum += item.cents;
        return sum;
    });
    auto each = shared_total.combine(people, [](long long shared, int count) {
        // Half a cent is rounded up.
        return "Each pays: " + money((2 * shared + count) / (2 * count));
    });

    auto list = ui.column().id("list").gap(4).align(nativane::align::stretch);

    auto what = ui.text_input()
                    .id("what")
                    .accessible_label("What was paid")
                    .placeholder("What was paid")
                    .grow(2)
                    .value(what_text)
                    .on_change([=](const std::string& text) { what_text.set(text); });
    auto amount = ui.text_input()
                      .id("amount")
                      .accessible_label("Amount")
                      .placeholder("Amount")
                      .grow(1)
                      .value(amount_text)
                      .on_change([=](const std::string& text) { amount_text.set(text); });
    auto valid = what_text.combine(amount_text, [](const std::string& what_now, const std::string& amount_now) {
        return !trimmed(what_now).empty() && parse_amount(amount_now).has_value();
    });

    auto add = [=] {
        const auto cents = parse_amount(amount_text.get());
        const std::string what_now = trimmed(what_text.get());
        if (what_now.empty() || !cents)
            return;
        made.update([](int& count) { count += 1; });
        const Expense e{made.get(), what_now, *cents, true};
        expenses.update([=](expenses_t& all) { all.push_back(e); });
        list.child(make_row(ui, e, expenses, removed, asked));
        what_text.set("");
        amount_text.set("");
        asked.set(false);
        what.focus();
    };
    amount.on_submit(add);

    auto undo = ui.button()
                    .id("undo")
                    .text("Undo delete")
                    .enabled(removed.map([](const removed_t& stack) { return !stack.empty(); }))
                    .on_click([=] {
                        const removed_t stack = removed.get();
                        if (stack.empty())
                            return;
                        const Removed back = stack.back();
                        removed.update([](removed_t& now) { now.pop_back(); });
                        const std::size_t index = std::min(back.index, expenses.get().size());
                        expenses.update([=](expenses_t& all) {
                            all.insert(all.begin() + static_cast<std::ptrdiff_t>(index), back.expense);
                        });
                        list.insert(index, make_row(ui, back.expense, expenses, removed, asked));
                        asked.set(false);
                    });

    auto people_label = ui.label().id("people").text(
        people.map([](int count) { return "People: " + std::to_string(count); }));
    auto fewer = ui.button()
                     .id("fewer")
                     .text("Fewer")
                     .enabled(people.map([](int count) { return count > 1; }))
                     .on_click([=] { people.update([](int& count) { count -= 1; }); });
    auto more = ui.button()
                    .id("more")
                    .text("More")
                    .enabled(people.map([](int count) { return count < 9; }))
                    .on_click([=] { people.update([](int& count) { count += 1; }); });

    auto fetching_now = fetching.map([](bool busy) { return !busy; });
    auto convert = ui.button()
                       .id("convert")
                       .text("In dollars")
                       .enabled(fetching_now)
                       .on_click([=] {
                           fetching.set(true);
                           // Stands in for a slow service: the window stays usable meanwhile.
                           std::thread([=] {
                               std::this_thread::sleep_for(std::chrono::seconds(2));
                               ui.post([=] {
                                   rate_milli.set(1100);
                                   fetching.set(false);
                               });
                           }).detach();
                       });
    auto dollars_for_total = rate_milli.combine(total, [](long long rate, long long cents) {
        if (rate == 0)
            return std::string{};
        return money((cents * rate + 500) / 1000) + " USD";
    });
    auto dollars = ui.label().id("dollars").text(
        fetching.combine(dollars_for_total, [](bool busy, const std::string& shown) {
            return busy ? std::string("Fetching the rate ...") : shown;
        }));

    auto warning = ui.label().id("warning").visible(asked).text(
        expenses.map([](const expenses_t& all) {
            const auto count = all.size();
            return "Close again to discard " + std::to_string(count) +
                (count == 1 ? " expense" : " expenses");
        }));

    auto quit = ui.button().id("quit").text("Quit").on_click([=] { ui.quit(); });

    auto window = ui.window().id("main").title("Trip expenses").width(480);
    window.on_close_requested([=] {
        if (expenses.get().empty() || asked.get()) {
            window.close();
            return;
        }
        asked.set(true);
    });

    window.child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(ui.row()
                       .gap(8)
                       .align(nativane::align::center)
                       .child(what)
                       .child(amount)
                       .child(ui.button()
                                  .id("add")
                                  .text("Add")
                                  .enabled(valid)
                                  .on_click(add)))
            .child(list)
            .child(ui.row().gap(8).child(undo))
            .child(ui.label().id("total").text(
                total.map([](long long cents) { return "Total: " + money(cents); })))
            .child(ui.row()
                       .gap(8)
                       .align(nativane::align::center)
                       .child(fewer)
                       .child(people_label)
                       .child(more))
            .child(ui.label().id("each").text(each))
            .child(ui.row()
                       .gap(8)
                       .align(nativane::align::center)
                       .child(convert)
                       .child(dollars.grow(1)))
            .child(warning)
            .child(ui.row().gap(8).child(quit)));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.TripExpenses").run(build);
}
