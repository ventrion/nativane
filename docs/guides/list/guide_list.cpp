// The program of the guide "A list with controls in its rows": a shopping list.

#include <nativane.hpp>

#include <algorithm>
#include <memory>
#include <string>
#include <vector>

namespace {

// snippet: record
struct item {
    std::string key;
    std::string name;
    bool is_bought = false;
};

item make_item(int number, const char* name)
{
    return {std::to_string(number), name};
}
// end: record

// snippet: row
// Builds the row of one record. It runs when the row comes into view.
nativane::row make_row(nativane::ui ui, nativane::records<item> items,
    nativane::signal<item> record, std::shared_ptr<std::string> wanted)
{
    // The key of a record never changes, so it can be read once.
    const auto key = record.get().key;
    auto bought = ui.checkbox()
                      .id("bought-" + key)
                      .accessible_label("Bought")
                      .checked(record.map([](const item& i) { return i.is_bought; }))
                      .on_change([=](bool is_bought) {
                          items.update(key, [=](item& i) { i.is_bought = is_bought; });
                      });
    auto name = ui.text_input()
                    .id("name-" + key)
                    .accessible_label("Name")
                    .grow(1)
                    .value(record.map([](const item& i) { return i.name; }))
                    .on_change([=](const std::string& text) {
                        items.update(key, [=](item& i) { i.name = text; });
                    });
    // snippet: focus
    if (*wanted == key) {
        wanted->clear();
        name.focus();
    }
    // end: focus
    auto remove = ui.button().id("remove-" + key).text("Remove").on_click([=] {
        items.remove(key);
    });
    return ui.row()
        .gap(8)
        .align(nativane::align::center)
        .child(bought)
        .child(name)
        .child(remove);
}
// end: row

void build(nativane::ui ui)
{
    // snippet: records
    std::vector<item> first{make_item(1, "Bread"), make_item(2, "Milk"), make_item(3, "Apples")};
    auto items = ui.records(first, &item::key);
    auto left = items.map([](const std::vector<item>& all) {
        return std::to_string(std::ranges::count(all, false, &item::is_bought)) + " to buy";
    });
    // end: records

    // snippet: list
    // The key of the row whose name field gets the focus when it is built.
    auto wanted = std::make_shared<std::string>();
    auto list = ui.list().id("items").accessible_label("Shopping list").grow(1);
    list.records(items, [=](nativane::signal<item> record) {
        return make_row(ui, items, record, wanted);
    });
    // end: list

    // snippet: add
    auto made = ui.state(3);
    auto add = ui.button().id("add").text("Add item").on_click([=] {
        const int number = made.get() + 1;
        made.set(number);
        // First say who gets the focus, then add the record and show its row.
        const auto key = std::to_string(number);
        *wanted = key;
        items.put(make_item(number, ""));
        list.scroll_to(key);
    });
    // end: add

    // snippet: window
    ui.window()
        .id("main")
        .title("Shopping")
        .width(360)
        .height(320)
        .child(ui.column()
                .padding(12)
                .gap(8)
                .align(nativane::align::stretch)
                .child(list)
                .child(ui.row()
                        .gap(8)
                        .align(nativane::align::center)
                        .child(ui.label().id("left").text(left).grow(1))
                        .child(add)));
    // end: window
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideList").run(build);
}
