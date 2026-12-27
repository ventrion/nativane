// A list of tasks: add one with Enter, tick it off, remove it, count the open
// ones, and show only those.
// snippet: tasks
#include <nativane.hpp>

#include <algorithm>
#include <map>
#include <string>

namespace {

// Whether each task is done, by its number.
using tasks_by_number = std::map<int, bool>;

std::string trimmed(const std::string& text)
{
    const auto first = text.find_first_not_of(" \t");
    if (first == std::string::npos)
        return {};
    return text.substr(first, text.find_last_not_of(" \t") - first + 1);
}

// snippet: row
// One row of the list. What removes it takes its data out of the state too.
nativane::row task_row(nativane::ui ui, int number, const std::string& title,
    nativane::state<tasks_by_number> tasks, nativane::state<bool> is_open_only)
{
    const std::string suffix = std::to_string(number);
    auto row = ui.row().id("task-" + suffix).gap(8).align(nativane::align::center);
    return row
        .visible(is_open_only.combine(tasks,
            [number](bool open_only, const tasks_by_number& all) {
                const auto task = all.find(number);
                return !(open_only && task != all.end() && task->second);
            }))
        .child(ui.checkbox()
                   .id("done-" + suffix)
                   .text(title)
                   .grow(1)
                   .on_change([=](bool is_done) {
                       tasks.update([=](tasks_by_number& all) { all[number] = is_done; });
                   }))
        .child(ui.button().id("remove-" + suffix).text("Remove").on_click([=] {
            tasks.update([=](tasks_by_number& all) { all.erase(number); });
            row.destroy();
        }));
}
// end: row

void build(nativane::ui ui)
{
    auto made = ui.state(0);
    auto tasks = ui.state(tasks_by_number{});
    auto draft = ui.state(std::string{});
    auto is_open_only = ui.state(false);

    auto list = ui.column().id("list").gap(4).align(nativane::align::stretch);
    auto input = ui.text_input()
                     .id("new")
                     .accessible_label("New task")
                     .placeholder("What is to do?")
                     .grow(1)
                     .value(draft)
                     .on_change([=](const std::string& text) { draft.set(text); })
                     .focus();

    // The same for Enter in the input and for the button.
    auto add = [=] {
        const std::string title = trimmed(draft.get());
        if (title.empty())
            return;
        const int number = made.get() + 1;
        made.set(number);
        tasks.update([=](tasks_by_number& all) { all[number] = false; });
        list.child(task_row(ui, number, title, tasks, is_open_only));
        draft.set("");
        input.focus();
    };
    input.on_submit(add);

    auto open = tasks.map([](const tasks_by_number& all) {
        return std::count_if(all.begin(), all.end(), [](const auto& task) { return !task.second; });
    });

    ui.window().id("main").title("Tasks").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(ui.row().gap(8).child(input).child(
                ui.button()
                    .id("add")
                    .text("Add")
                    .enabled(draft.map(
                        [](const std::string& text) { return !trimmed(text).empty(); }))
                    .on_click(add)))
            .child(list)
            .child(ui.row()
                       .gap(8)
                       .align(nativane::align::center)
                       .child(ui.label().id("count").grow(1).text(
                           open.map([](auto count) { return std::to_string(count) + " open"; })))
                       .child(ui.checkbox()
                                  .id("open-only")
                                  .text("Open only")
                                  .on_change([=](bool is_on) { is_open_only.set(is_on); }))));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.Tasks").run(build);
}
// end: tasks
