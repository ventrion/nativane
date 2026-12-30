// The program of the guide "Many records": the stock of a warehouse.

#include <nativane.hpp>

#include <string>
#include <vector>

namespace {

// snippet: record
struct item {
    std::string key;
    std::string name;
    int count;
};

// 10,000 items with made-up names and counts.
std::vector<item> stock()
{
    const char* kinds[] = {"Bolt", "Nut", "Washer", "Screw", "Hinge"};
    std::vector<item> items;
    for (int n = 0; n < 10'000; ++n) {
        auto number = std::to_string(n);
        auto name = kinds[n % 5] + (" " + std::string(5 - number.size(), '0') + number);
        items.push_back({number, name, n * 37 % 500});
    }
    return items;
}
// end: record

// snippet: sort-by
// A click on the header of `column` sorts the records and moves the arrow.
template <typename Member>
void sort_by(nativane::records<item> items, nativane::table_column column,
    nativane::table_column other, Member member)
{
    column.on_click([=] {
        items.sort_by(member);
        column.sort(nativane::sort_order::ascending);
        other.sort(nativane::sort_order::none);
    });
}
// end: sort-by

void build(nativane::ui ui)
{
    // snippet: table
    auto items = ui.records(stock(), &item::key);
    auto by_name = ui.table_column().id("by-name").text("Name").grow(1);
    auto by_count = ui.table_column()
                        .id("by-count")
                        .text("Count")
                        .width(90)
                        .text_align(nativane::text_align::end);
    auto table = ui.table()
                     .id("stock")
                     .accessible_label("Stock")
                     .multiple(true)
                     .grow(1)
                     .child(by_name)
                     .child(by_count)
                     .records(items, [](const item& i) {
                         return std::vector{i.name, std::to_string(i.count)};
                     });
    // end: table

    // snippet: sort
    sort_by(items, by_name, by_count, &item::name);
    sort_by(items, by_count, by_name, &item::count);
    // end: sort

    // snippet: selection
    auto chosen = ui.state(std::vector<std::string>{});
    table.selection(chosen).on_change(
        [=](const std::vector<std::string>& keys) { chosen.set(keys); });
    auto restock = ui.button()
                       .id("restock")
                       .text("Add 100")
                       .enabled(chosen.map([](const auto& keys) { return !keys.empty(); }))
                       .on_click([=] {
                           for (const auto& key : chosen.get())
                               items.update(key, [](item& i) { i.count += 100; });
                       });
    auto marked = ui.label().id("chosen").grow(1).text(chosen.map(
        [](const auto& keys) { return std::to_string(keys.size()) + " chosen"; }));
    // end: selection

    // snippet: all
    auto total = items.map([](const std::vector<item>& all) {
        int pieces = 0;
        for (const auto& i : all)
            pieces += i.count;
        return std::to_string(all.size()) + " items, " + std::to_string(pieces) + " pieces";
    });
    auto ends = ui.state("");
    auto report = ui.button().id("report").text("Report").on_click([=] {
        const auto all = items.all();
        if (!all.empty())
            ends.set("From " + all.front().name + " to " + all.back().name);
    });
    // end: all

    // snippet: window
    auto buttons = ui.row()
                       .gap(8)
                       .align(nativane::align::center)
                       .child(restock)
                       .child(marked)
                       .child(report);
    ui.window().id("main").title("Stock").width(420).height(420).child(
        ui.column()
            .padding(12)
            .gap(8)
            .align(nativane::align::stretch)
            .child(table)
            .child(buttons)
            .child(ui.label().id("total").text(total))
            .child(ui.label().id("ends").text(ends)));
    // end: window
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideRecords").run(build);
}
