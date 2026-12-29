#include <nativane.hpp>

#include <algorithm>
#include <cctype>
#include <chrono>
#include <cstddef>
#include <filesystem>
#include <fstream>
#include <functional>
#include <optional>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

namespace {

const std::vector<std::string> kinds{"Vegetable", "Herb", "Flower"};

struct packet {
    int number = 0;
    std::string name;
    std::string kind;
    int seeds = 0;
    int planned = 0; // 0 when the packet is not in the plan
};

struct model_data {
    std::vector<packet> packets; // in the order of their numbers
    std::vector<int> plan;       // numbers, in the order they were put there
    int next_number = 1;
};

struct document {
    model_data model;
    std::string notes;
};

struct sorting {
    int column = 0;
    bool ascending = true;
};

packet* find_packet(model_data& m, int number)
{
    for (auto& p : m.packets)
        if (p.number == number)
            return &p;
    return nullptr;
}

const packet* find_packet(const model_data& m, int number)
{
    for (const auto& p : m.packets)
        if (p.number == number)
            return &p;
    return nullptr;
}

void remove_from_plan(model_data& m, int number)
{
    m.plan.erase(std::remove(m.plan.begin(), m.plan.end(), number), m.plan.end());
    if (auto* p = find_packet(m, number))
        p->planned = 0;
}

std::string lowered(std::string text)
{
    for (char& c : text)
        c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return text;
}

// The name without spaces around it; blank or with ';' is no name.
std::optional<std::string> parse_name(const std::string& text)
{
    const auto first = text.find_first_not_of(" \t");
    if (first == std::string::npos || text.find(';') != std::string::npos)
        return std::nullopt;
    return text.substr(first, text.find_last_not_of(" \t") - first + 1);
}

// Digits only, with a value from `least` to `most`.
std::optional<int> parse_number(const std::string& text, int least, int most)
{
    if (text.empty() || text.find_first_not_of("0123456789") != std::string::npos)
        return std::nullopt;
    const auto first = text.find_first_not_of('0');
    const std::string significant = first == std::string::npos ? "0" : text.substr(first);
    if (significant.size() > 4)
        return std::nullopt;
    const int value = std::stoi(significant);
    if (value < least || value > most)
        return std::nullopt;
    return value;
}

int germination(const std::string& kind)
{
    if (kind == "Vegetable")
        return 90;
    if (kind == "Herb")
        return 80;
    return 70;
}

std::vector<packet> sorted_packets(const model_data& m, sorting how)
{
    auto result = m.packets;
    std::stable_sort(result.begin(), result.end(), [how](const packet& a, const packet& b) {
        int order = 0;
        if (how.column == 0)
            order = lowered(a.name).compare(lowered(b.name));
        else if (how.column == 1)
            order = lowered(a.kind).compare(lowered(b.kind));
        else
            order = (a.seeds > b.seeds) - (a.seeds < b.seeds);
        if (order != 0)
            return how.ascending ? order < 0 : order > 0;
        // Equal packets stand by name, A to Z.
        const int by_name = lowered(a.name).compare(lowered(b.name));
        if (by_name != 0)
            return by_name < 0;
        return a.number < b.number;
    });
    return result;
}

std::string serialized(const model_data& m, const std::string& notes)
{
    std::string text = "seeds 1\n";
    for (const auto& p : m.packets)
        text += p.name + ";" + p.kind + ";" + std::to_string(p.seeds) + ";" +
                std::to_string(p.planned) + "\n";
    return text + "\n" + notes;
}

std::optional<document> parse_document(const std::string& text)
{
    const std::string header = "seeds 1\n";
    if (text.compare(0, header.size(), header) != 0)
        return std::nullopt;
    document doc;
    std::size_t pos = header.size();
    while (true) {
        const auto end = text.find('\n', pos);
        if (end == std::string::npos)
            return std::nullopt;
        const std::string line = text.substr(pos, end - pos);
        pos = end + 1;
        if (line.empty())
            break;
        std::vector<std::string> fields;
        std::size_t start = 0;
        while (true) {
            const auto semi = line.find(';', start);
            if (semi == std::string::npos) {
                fields.push_back(line.substr(start));
                break;
            }
            fields.push_back(line.substr(start, semi - start));
            start = semi + 1;
        }
        if (fields.size() != 4)
            return std::nullopt;
        const auto name = parse_name(fields[0]);
        if (!name || std::find(kinds.begin(), kinds.end(), fields[1]) == kinds.end())
            return std::nullopt;
        const auto seeds = parse_number(fields[2], 1, 9999);
        if (!seeds)
            return std::nullopt;
        const auto planned = parse_number(fields[3], 0, *seeds);
        if (!planned)
            return std::nullopt;
        const int number = doc.model.next_number++;
        doc.model.packets.push_back(packet{number, *name, fields[1], *seeds, *planned});
        if (*planned > 0)
            doc.model.plan.push_back(number);
    }
    doc.notes = text.substr(pos);
    return doc;
}

std::optional<std::string> read_file(const std::string& path)
{
    std::ifstream in(path, std::ios::binary);
    if (!in)
        return std::nullopt;
    std::ostringstream text;
    text << in.rdbuf();
    return text.str();
}

bool write_file(const std::string& path, const std::string& text)
{
    std::ofstream out(path, std::ios::binary | std::ios::trunc);
    if (!out)
        return false;
    out << text;
    out.close();
    return !out.fail();
}

std::string base_name(const std::string& path)
{
    return std::filesystem::path(path).filename().string();
}

void build(nativane::ui ui)
{
    auto model = ui.state(model_data{});
    auto notes = ui.state(std::string{});
    auto dirty = ui.state(false);
    auto sort_state = ui.state(sorting{});
    auto selected = ui.state(std::vector<std::string>{});
    auto testing = ui.state(false);
    auto progress = ui.state(0.0);
    auto result = ui.state(std::string{});
    auto status = ui.state(std::string{});
    auto name_text = ui.state(std::string{});
    auto seeds_text = ui.state(std::string{});
    auto kind = ui.state(std::string{"Vegetable"});

    auto window = ui.window().id("main").width(560).title(dirty.map([](bool changed) {
        return std::string(changed ? "Seed box *" : "Seed box");
    }));
    auto rows = ui.records(std::vector<packet>{}, [](const packet& p) {
        return std::to_string(p.number);
    });
    auto plan_column = ui.column().id("plan-list").gap(6).align(nativane::align::stretch);

    // One row of the plan: its count follows the model.
    auto plan_row = [=](int number) {
        const std::string suffix = std::to_string(number);
        auto row = ui.row().id("plan-row-" + suffix).gap(8).align(nativane::align::center);
        auto label = ui.label().id("plan-" + suffix).grow(1).text(model.map([number](const model_data& m) {
            const packet* p = find_packet(m, number);
            return p ? p->name + ": " + std::to_string(p->planned) : std::string{};
        }));
        auto less = ui.button()
                        .id("less-" + suffix)
                        .text("-")
                        .enabled(model.map([number](const model_data& m) {
                            const packet* p = find_packet(m, number);
                            return p != nullptr && p->planned > 1;
                        }))
                        .on_click([=] {
                            model.update([number](model_data& m) {
                                if (auto* p = find_packet(m, number); p && p->planned > 1)
                                    --p->planned;
                            });
                            dirty.set(true);
                        });
        auto more = ui.button()
                        .id("more-" + suffix)
                        .text("+")
                        .enabled(model.map([number](const model_data& m) {
                            const packet* p = find_packet(m, number);
                            return p != nullptr && p->planned < p->seeds;
                        }))
                        .on_click([=] {
                            model.update([number](model_data& m) {
                                if (auto* p = find_packet(m, number); p && p->planned < p->seeds)
                                    ++p->planned;
                            });
                            dirty.set(true);
                        });
        auto drop = ui.button().id("drop-" + suffix).text("Remove from plan").on_click([=] {
            model.update([number](model_data& m) { remove_from_plan(m, number); });
            dirty.set(true);
            row.destroy();
        });
        return row.child(label).child(less).child(more).child(drop);
    };

    // Shows the model in the table and on the plan.
    auto refresh = [=] {
        const auto m = model.get();
        rows.set(sorted_packets(m, sort_state.get()));
        plan_column.clear();
        for (int number : m.plan)
            plan_column.child(plan_row(number));
    };

    auto has_selection = selected.map([](const std::vector<std::string>& keys) {
        return !keys.empty();
    });
    auto can_plan = selected.combine(model, [](const std::vector<std::string>& keys, const model_data& m) {
        if (keys.empty())
            return false;
        const packet* p = find_packet(m, std::stoi(keys.front()));
        return p != nullptr && p->planned == 0;
    });
    auto can_test = selected.combine(testing, [](const std::vector<std::string>& keys, bool running) {
        return !keys.empty() && !running;
    });
    auto can_copy = model.map([](const model_data& m) { return !m.plan.empty(); });
    auto name_input = ui.text_input()
                          .id("name")
                          .accessible_label("Name")
                          .grow(1)
                          .value(name_text)
                          .on_change([=](const std::string& text) { name_text.set(text); });
    auto seeds_input = ui.text_input()
                           .id("seeds")
                           .accessible_label("Seeds")
                           .grow(1)
                           .value(seeds_text)
                           .on_change([=](const std::string& text) { seeds_text.set(text); });
    auto can_add = name_text.combine(seeds_text, [](const std::string& name, const std::string& seeds) {
        return parse_name(name).has_value() && parse_number(seeds, 1, 9999).has_value();
    });

    auto plan_selected = [=] {
        const auto keys = selected.get();
        if (keys.empty())
            return;
        const int number = std::stoi(keys.front());
        model.update([number](model_data& m) {
            if (auto* p = find_packet(m, number); p && p->planned == 0) {
                p->planned = 1;
                m.plan.push_back(number);
            }
        });
        dirty.set(true);
        refresh();
    };

    auto remove_selected = [=] {
        const auto keys = selected.get();
        if (keys.empty())
            return;
        const int number = std::stoi(keys.front());
        model.update([number](model_data& m) {
            remove_from_plan(m, number);
            m.packets.erase(std::remove_if(m.packets.begin(), m.packets.end(),
                                [number](const packet& p) { return p.number == number; }),
                m.packets.end());
        });
        selected.set(std::vector<std::string>{});
        dirty.set(true);
        refresh();
    };

    auto try_add = [=] {
        const auto name = parse_name(name_text.get());
        const auto seeds = parse_number(seeds_text.get(), 1, 9999);
        if (!name || !seeds)
            return;
        const std::string kind_name = kind.get();
        model.update([name_value = *name, seeds_value = *seeds, kind_name](model_data& m) {
            m.packets.push_back(packet{m.next_number++, name_value, kind_name, seeds_value, 0});
        });
        dirty.set(true);
        name_text.set(std::string{});
        seeds_text.set(std::string{});
        name_input.focus();
        refresh();
    };
    name_input.on_submit(try_add);
    seeds_input.on_submit(try_add);

    auto test = [=] {
        const auto keys = selected.get();
        if (keys.empty())
            return;
        const auto m = model.get();
        const packet* p = find_packet(m, std::stoi(keys.front()));
        if (p == nullptr)
            return;
        const std::string name = p->name;
        const int percent = germination(p->kind);
        testing.set(true);
        progress.set(0.0);
        result.set("Testing " + name + " ...");
        std::thread([=] {
            for (int step = 1; step <= 10; ++step) {
                std::this_thread::sleep_for(std::chrono::milliseconds(200));
                ui.post([=] { progress.set(step * 10.0); });
            }
            ui.post([=] {
                testing.set(false);
                result.set(name + ": " + std::to_string(percent) + " % germinate");
            });
        }).detach();
    };

    auto sort_by = [=](int column) {
        auto how = sort_state.get();
        if (how.column == column)
            how.ascending = !how.ascending;
        else
            how = sorting{column, true};
        sort_state.set(how);
        refresh();
    };
    auto arrow = [=](int column) {
        return sort_state.map([column](sorting how) {
            if (how.column != column)
                return nativane::sort_order::none;
            return how.ascending ? nativane::sort_order::ascending : nativane::sort_order::descending;
        });
    };

    auto load = [=](const std::string& path) {
        const std::string base = base_name(path);
        std::optional<document> doc;
        if (auto text = read_file(path))
            doc = parse_document(*text);
        if (!doc) {
            status.set("Cannot open " + base);
            return;
        }
        model.set(doc->model);
        notes.set(doc->notes);
        dirty.set(false);
        selected.set(std::vector<std::string>{});
        refresh();
        status.set("Opened " + base);
    };

    auto save_to = [=](const std::string& path) {
        const std::string base = base_name(path);
        if (!write_file(path, serialized(model.get(), notes.get()))) {
            status.set("Cannot save " + base);
            return;
        }
        dirty.set(false);
        status.set("Saved " + base);
    };

    auto new_box = [=] {
        model.set(model_data{});
        notes.set(std::string{});
        dirty.set(false);
        selected.set(std::vector<std::string>{});
        refresh();
    };

    // Runs the action at once, or after the user has agreed to discard the changes.
    auto guarded = [=](std::function<void()> action) {
        if (!dirty.get()) {
            action();
            return;
        }
        ui.message()
            .id("discard")
            .title("Discard the changes?")
            .confirm("Discard")
            .on_confirm(action)
            .cancel("Cancel")
            .open(window);
    };

    auto open_file = [=] {
        ui.open_dialog()
            .id("open-dialog")
            .extensions({"txt"})
            .on_confirm([=](const std::vector<std::string>& paths) { load(paths.front()); })
            .open(window);
    };

    auto save_as = [=] {
        ui.save_dialog()
            .id("save-dialog")
            .file_name("seeds.txt")
            .extensions({"txt"})
            .on_confirm([=](const std::string& path) { save_to(path); })
            .open(window);
    };

    auto copy_plan = [=] {
        const auto m = model.get();
        std::string text;
        bool first = true;
        for (int number : m.plan) {
            const packet* p = find_packet(m, number);
            if (p == nullptr)
                continue;
            if (!first)
                text += "\n";
            first = false;
            text += p->name + ": " + std::to_string(p->planned);
        }
        ui.copy_text(text);
        status.set("Copied");
    };

    auto paste = [=] {
        ui.paste_text([=](const std::string& pasted) {
            if (pasted.empty())
                return;
            notes.update([pasted](std::string& current) {
                if (!current.empty())
                    current += "\n";
                current += pasted;
            });
            dirty.set(true);
        });
    };

    // Table, with its menu items.
    auto table = ui.table()
                     .id("packets")
                     .accessible_label("Packets")
                     .grow(1)
                     .selection(selected)
                     .on_change([=](const std::vector<std::string>& keys) { selected.set(keys); })
                     .child(ui.table_column().id("col-name").text("Name").grow(1).sort(arrow(0))
                                .on_click([=] { sort_by(0); }))
                     .child(ui.table_column().id("col-kind").text("Kind").grow(1).sort(arrow(1))
                                .on_click([=] { sort_by(1); }))
                     .child(ui.table_column().id("col-seeds").text("Seeds").width(90)
                                .text_align(nativane::text_align::end).sort(arrow(2))
                                .on_click([=] { sort_by(2); }))
                     .records(rows, [](const packet& p) {
                         return std::vector<std::string>{p.name, p.kind, std::to_string(p.seeds)};
                     });
    table.context_menu(ui.menu()
                           .child(ui.menu_item().id("ctx-plan").text("Add to plan")
                                      .enabled(can_plan).on_click(plan_selected))
                           .child(ui.menu_item().id("ctx-remove").text("Remove")
                                      .enabled(has_selection).on_click(remove_selected)));

    auto kind_select = ui.select()
                           .id("kind")
                           .accessible_label("Kind")
                           .options(kinds)
                           .value(kind)
                           .on_change([=](const std::string& value) { kind.set(value); });
    auto add = ui.button().id("add").text("Add").enabled(can_add).on_click(try_add);
    auto form = ui.grid()
                    .columns(2)
                    .gap(8)
                    .align(nativane::align::center)
                    .child(ui.label().text("Name"))
                    .child(name_input)
                    .child(ui.label().text("Kind"))
                    .child(kind_select.grow(1))
                    .child(ui.label().text("Seeds"))
                    .child(seeds_input);
    auto test_button = ui.button().id("test").text("Germination test").enabled(can_test).on_click(test);
    auto progress_bar = ui.progress_bar().id("progress").accessible_label("Germination").value(progress);
    auto result_label = ui.label().id("result").text(result);

    auto packets_page = ui.column()
                            .padding(12)
                            .gap(10)
                            .align(nativane::align::stretch)
                            .child(table)
                            .child(form)
                            .child(ui.row().justify(nativane::justify::end).child(add))
                            .child(ui.row().child(test_button))
                            .child(progress_bar)
                            .child(result_label);

    auto notes_area = ui.text_area()
                          .id("notes")
                          .accessible_label("Notes")
                          .grow(1)
                          .value(notes)
                          .on_change([=](const std::string& text) {
                              notes.set(text);
                              dirty.set(true);
                          });
    auto copy = ui.button().id("copy").text("Copy plan").enabled(can_copy).on_click(copy_plan);
    auto paste_button = ui.button().id("paste").text("Paste into notes").on_click(paste);
    auto plan_page = ui.column()
                         .padding(12)
                         .gap(10)
                         .align(nativane::align::stretch)
                         .child(plan_column)
                         .child(ui.label().text("Notes"))
                         .child(notes_area)
                         .child(ui.row().gap(8).children({copy, paste_button}));

    auto tabs = ui.tabs()
                    .id("tabs")
                    .grow(1)
                    .child(ui.tab().text("Packets").key("packets").child(packets_page))
                    .child(ui.tab().text("Plan").key("plan").child(plan_page));

    auto body = ui.column()
                    .padding(16)
                    .gap(8)
                    .align(nativane::align::stretch)
                    .child(tabs)
                    .child(ui.label().id("status").text(status));

    auto menu_plan = ui.menu_item().id("menu-plan").text("Add to plan").shortcut("Ctrl+P")
                         .enabled(can_plan).on_click(plan_selected);
    auto menu_remove = ui.menu_item().id("menu-remove").text("Remove").shortcut("Delete")
                           .enabled(has_selection).on_click(remove_selected);
    auto file_menu = ui.menu()
                         .text("File")
                         .child(ui.menu_item().id("new").text("New").shortcut("Ctrl+N")
                                    .on_click([=] { guarded(new_box); }))
                         .child(ui.menu_item().id("open").text("Open…").shortcut("Ctrl+O")
                                    .on_click([=] { guarded(open_file); }))
                         .child(ui.menu_item().id("save").text("Save as…").shortcut("Ctrl+S")
                                    .on_click(save_as))
                         .child(ui.separator())
                         .child(ui.menu_item().id("quit").role(nativane::menu_role::quit));
    auto packet_menu = ui.menu().text("Packet").child(menu_plan).child(menu_remove);

    window.child(body).child(file_menu).child(packet_menu);
    window.on_close_requested([=] { guarded([=] { window.close(); }); });

    refresh();
}

} // namespace

int main()
{
    return nativane::app("org.example.SeedBox").run(build);
}
