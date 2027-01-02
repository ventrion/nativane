// The C++ code of the skill for coding agents (`skills/nativane`): `cargo xtask
// gen` copies what stands between the markers into its reference. Here each part
// runs.

#include <nativane.hpp>
#if defined(GTK)
#include <nativane/gtk.hpp>
#elif defined(WIN32_BACKEND)
#include <windows.h>

#include <nativane/win32.hpp>
#endif

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <span>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

#include "support.hpp"

extern "C" nva_node nva_test_child(nva_node node, size_t index);

namespace {

nativane::window settings_window(nativane::ui ui)
{
    // snippet: Window
    auto window = ui.window().id("settings").title("Settings").width(320);
    auto is_asked = ui.state(false);
    window
        .child(ui.column().padding(16).child(
            ui.label().text("Close the window again to leave.").visible(is_asked)))
        // With this handler the window stays open until `close` is called.
        .on_close_requested([=] {
            if (is_asked.get())
                window.close();
            is_asked.set(true);
        })
        // Runs when the window is closed. The application ends with its last one.
        .on_closed([] { std::cout << "closed\n"; });
    // end: Window
    return window;
}

nativane::column column(nativane::ui ui)
{
    // snippet: Column
    auto name = ui.text_input();
    auto column = ui.column()
                      .padding(16)
                      .gap(8)
                      .align(nativane::align::stretch)
                      .justify(nativane::justify::center)
                      // The text of the label is the name of the field, also for
                      // screen readers.
                      .child(ui.label().text("Name").names(name))
                      .child(name)
                      // One node can leave the `align` of its container.
                      .child(ui.button().text("Save").align_self(nativane::align_self::end));
    // end: Column
    return column;
}

nativane::row row(nativane::ui ui)
{
    // snippet: Row
    auto row = ui.row()
                   .gap(8)
                   .align(nativane::align::center)
                   .child(ui.text_input().accessible_label("Search").grow(1))
                   .child(ui.button().text("Find"));
    // end: Row
    return row;
}

nativane::grid grid(nativane::ui ui)
{
    // snippet: Grid
    auto news = ui.state(false);
    // Cells are filled row by row. The column of the fields has `grow` and takes
    // the rest of the width, that of the labels is as wide as the widest.
    auto name = ui.text_input(), city = ui.text_input();
    auto form = ui.grid()
                    .columns(2)
                    .gap(8)
                    .padding(16)
                    .align(nativane::align::center)
                    .child(ui.label().text("Name").names(name))
                    .child(name.grow(1))
                    .child(ui.label().text("City").names(city))
                    .child(city.grow(1))
                    // Takes both columns of a row of its own, and makes neither wider.
                    .child(ui.checkbox()
                               .text("Send me news")
                               .checked(news)
                               .on_change([news](bool is_checked) { news.set(is_checked); })
                               .column_span(2));
    // end: Grid
    return form;
}

nativane::column scroll_view(nativane::ui ui)
{
    // snippet: ScrollView
    auto lines = ui.column();
    // Lower than its content, it scrolls. With `grow` it takes the room there is.
    auto log = ui.scroll_view().id("log").height(200).child(lines);
    auto add = ui.button().text("Add a line").on_click([=] {
        auto line = ui.label().text("One more");
        lines.child(line);
        // Shows the new line, also if the user has scrolled up.
        line.scroll_into_view();
    });
    auto column = ui.column().align(nativane::align::stretch).child(log).child(add);
    // end: ScrollView
    return column;
}

nativane::tabs tabs(nativane::ui ui)
{
    // snippet: Tabs
    auto server = ui.column().padding(16).gap(8);
    auto general = ui.column().padding(16).child(ui.checkbox().text("Start at login"));
    auto page = ui.state(std::string("general"));
    // Which page is shown. Without a `value` it is the first, and the user
    // chooses: an application needs this only to know or to change the page.
    auto settings = ui.tabs().id("settings").value(page).on_change([=](std::string key) {
        page.set(std::move(key));
    });
    settings.child(ui.tab().text("General").key("general").child(general));
    settings.child(ui.tab().text("Server").key("server").child(server));
    // Shows the other page. What is on the first one stays as it is.
    page.set("server");
    // end: Tabs
    return settings;
}

nativane::tabs tab(nativane::ui ui)
{
    // snippet: Tab
    auto unread = ui.state(3);
    // The `key` stays the same while the text changes. Without one, the text is the key.
    auto inbox = ui.tab().key("inbox").text(
        unread.map([](int count) { return "Inbox (" + std::to_string(count) + ")"; }));
    inbox.child(ui.scroll_view().child(ui.column()));
    auto sent = ui.tab().text("Sent").child(ui.column());
    auto mail = ui.tabs().value("Sent").child(inbox).child(sent);
    // end: Tab
    return mail;
}

nativane::column label(nativane::ui ui)
{
    // snippet: Label
    // The heading of a page, for the eyes and for screen readers.
    auto title = ui.label().text("Downloads").style(nativane::text_style::title);
    auto files = ui.state(3);
    auto status = ui.label().id("status").text(
        files.map([](int count) { return std::to_string(count) + " files"; }));
    // end: Label
    return ui.column().child(title).child(status);
}

nativane::button button(nativane::ui ui)
{
    // snippet: Button
    auto saved = ui.state(0);
    auto save = ui.button()
                    .id("save")
                    .text("Save")
                    .enabled(saved.map([](int count) { return count < 3; }))
                    .on_click([=] { saved.update([](int& count) { count += 1; }); });
    // end: Button
    return save;
}

nativane::text_input text_input(nativane::ui ui)
{
    // snippet: TextInput
    auto name = ui.state(std::string{});
    auto entered = ui.state(std::string{});
    auto input = ui.text_input()
                     .id("name")
                     .accessible_label("Name")
                     .placeholder("Your name")
                     .value(name)
                     // The state takes over what the user types. Without this, no
                     // edit stays.
                     .on_change([=](const std::string& text) { name.set(text); })
                     // Enter.
                     .on_submit([=] { entered.set(name.get()); });
    // end: TextInput
    return input;
}

nativane::text_area text_area(nativane::ui ui)
{
    // snippet: TextArea
    auto notes = ui.state(std::string{"Milk\nBread"});
    auto area = ui.text_area()
                    .id("notes")
                    .accessible_label("Notes")
                    // Four lines high without this.
                    .grow(1)
                    .value(notes)
                    .on_change([=](const std::string& text) { notes.set(text); });
    // end: TextArea
    return area;
}

nativane::checkbox checkbox(nativane::ui ui)
{
    // snippet: Checkbox
    auto is_accepted = ui.state(false);
    auto terms = ui.checkbox()
                     .id("terms")
                     .text("I accept the terms")
                     .checked(is_accepted)
                     .on_change([=](bool is_checked) { is_accepted.set(is_checked); });
    // end: Checkbox
    return terms;
}

nativane::slider slider(nativane::ui ui)
{
    // snippet: Slider
    auto volume = ui.state(30.0);
    auto slider = ui.slider()
                      .id("volume")
                      .accessible_label("Volume")
                      .step(5)
                      .value(volume)
                      .on_change([=](double value) { volume.set(value); });
    // end: Slider
    return slider;
}

nativane::progress_bar progress_bar(nativane::ui ui)
{
    // snippet: ProgressBar
    auto done = ui.state(3.0);
    auto progress = ui.progress_bar().id("upload").accessible_label("Upload").maximum(8).value(done);
    // end: ProgressBar
    return progress;
}

/// A picture of 48 by 24 pixels, crates/nativane/tests/logo.png.
constexpr unsigned char logo_png[] = {
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x30, 0x00, 0x00, 0x00, 0x18, 0x08, 0x02, 0x00, 0x00, 0x00, 0x33, 0x9f, 0xe9,
    0x8b, 0x00, 0x00, 0x00, 0x2e, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0xed, 0xce, 0x41, 0x0d, 0x00,
    0x30, 0x08, 0x04, 0xb0, 0x63, 0x32, 0xd1, 0x89, 0x40, 0x54, 0x2c, 0xe1, 0xd1, 0x2a, 0x68, 0xa5,
    0x27, 0x97, 0xbc, 0x1c, 0x23, 0x24, 0x24, 0x24, 0x24, 0x24, 0x24, 0x24, 0x24, 0x24, 0x24, 0x24,
    0xf4, 0xd7, 0x02, 0xa8, 0x39, 0x01, 0x3e, 0xae, 0x66, 0x00, 0xdc, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
};

nativane::image image(nativane::ui ui, std::span<const std::byte> file)
{
    // snippet: Image
    auto logo = ui.image().id("logo").accessible_label("Logo of Example").data(file).width(120);
    // end: Image
    return logo;
}

nativane::toggle toggle(nativane::ui ui)
{
    // snippet: Toggle
    auto is_dark = ui.state(false);
    auto dark = ui.toggle()
                    .id("dark")
                    .text("Dark mode")
                    .checked(is_dark)
                    .on_change([=](bool is_on) { is_dark.set(is_on); });
    // end: Toggle
    return dark;
}

nativane::button dialog(nativane::ui ui, nativane::window window)
{
    // snippet: Dialog
    auto name = ui.state("notes.txt");
    auto rename = [=] {
        auto text = ui.state(name.get());
        auto dialog = ui.dialog().title("Rename");
        auto cancel = ui.button().text("Cancel").on_click([=] { dialog.close(); });
        // Enter presses it, also in the text input.
        auto confirm = ui.button().text("Rename").primary(true).on_click([=] {
            name.set(text.get());
            dialog.close();
        });
        dialog.child(ui.column()
                .padding(16)
                .gap(12)
                .align(nativane::align::stretch)
                .child(ui.text_input().accessible_label("Name").value(text).on_change(
                    [=](const std::string& value) { text.set(value); }))
                .child(ui.row()
                        .gap(8)
                        .justify(nativane::justify::end)
                        .children({cancel, confirm})));
        // Returns at once. Until the dialog is closed, the user cannot operate `window`.
        dialog.open(window);
    };
    auto button = ui.button().id("rename").text("Rename").on_click(rename);
    // end: Dialog
    return button;
}

void message(nativane::ui ui, nativane::window window)
{
    auto save = [] { std::puts("saved"); };
    // snippet: Message
    window.on_close_requested([=] {
        ui.message()
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm([=] {
                save();
                window.close();
            })
            .reject("Don't save")
            .on_reject([=] { window.close(); })
            // Without a handler, all stays as it is.
            .cancel("Cancel")
            // Returns at once: what follows the answer is in the handlers.
            .open(window);
    });
    // end: Message
}

nativane::button open_dialog(nativane::ui ui, nativane::window window)
{
    auto load = [](const std::string &path) { std::puts(path.c_str()); };
    // snippet: OpenDialog
    auto open = [=] {
        ui.open_dialog()
            .extensions({"txt", "md"})
            .multiple(true)
            // Runs only if the user has chosen something, so `paths` has at least one.
            .on_confirm([=](const std::vector<std::string> &paths) {
                for (const auto &path : paths) {
                    load(path);
                }
            })
            // Returns at once: the platform shows its dialog after this turn.
            .open(window);
    };
    auto button = ui.button().id("open").text("Open…").on_click(open);
    // end: OpenDialog
    return button;
}

void save_dialog(nativane::ui ui, nativane::window window)
{
    auto save = [](const std::string &path) { std::puts(path.c_str()); };
    // snippet: SaveDialog
    auto save_as = [=] {
        ui.save_dialog()
            .file_name("notes.txt")
            .extensions({"txt"})
            .on_confirm([=](const std::string &path) {
                // The platform has asked already whether to replace a file.
                save(path);
                window.close();
            })
            // Without a handler for `cancel`, all stays as it is.
            .open(window);
    };
    window.on_close_requested([=] {
        ui.message()
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save…")
            .on_confirm(save_as)
            .reject("Don't save")
            .on_reject([=] { window.close(); })
            .cancel("Cancel")
            .open(window);
    });
    // end: SaveDialog
}

void menus(nativane::ui ui, nativane::window window, nativane::state<bool> is_changed)
{
    auto save = [=] { is_changed.set(false); };
    // snippet: Menu
    window.child(
        ui.menu()
            .text("File")
            .child(ui.menu_item()
                    .text("Save")
                    .shortcut("Ctrl+S")
                    .enabled(is_changed)
                    .on_click(save))
            .child(ui.separator())
            // Asks each window to close, as its button does.
            .child(ui.menu_item().role(nativane::menu_role::quit)));
    window.child(
        ui.menu()
            .text("Edit")
            .child(ui.menu_item().role(nativane::menu_role::undo))
            .child(ui.menu_item().role(nativane::menu_role::redo))
            .child(ui.separator())
            .child(ui.menu_item().role(nativane::menu_role::cut))
            .child(ui.menu_item().role(nativane::menu_role::copy))
            .child(ui.menu_item().role(nativane::menu_role::paste)));
    // end: Menu
}

nativane::menu_item menu_item(nativane::ui ui)
{
    // snippet: MenuItem
    auto wraps = ui.state(true);
    auto item = ui.menu_item()
                    .text("Wrap lines")
                    .checked(wraps)
                    // `checked` shows a mark and nothing else: the handler changes it.
                    .on_click([=] { wraps.update([](bool& on) { on = !on; }); });
    // end: MenuItem
    return item;
}

nativane::select select(nativane::ui ui)
{
    // snippet: Select
    auto paper = ui.state(std::string("A4"));
    auto format = ui.select()
                      .id("format")
                      .accessible_label("Paper")
                      .options({"A4", "Letter", "Legal"})
                      .value(paper)
                      .on_change([=](const std::string& name) { paper.set(name); });
    // end: Select
    return format;
}

nativane::radio_group radio_group(nativane::ui ui)
{
    // snippet: RadioGroup
    auto sides = ui.state(std::string("One"));
    auto printed = ui.radio_group()
                       .id("sides")
                       .accessible_label("Sides")
                       .options({"One", "Both"})
                       .value(sides)
                       .on_change([=](const std::string& name) { sides.set(name); });
    // end: RadioGroup
    return printed;
}

struct file {
    std::string path;
    std::string name;
    int size;
};

std::vector<file> read_folder()
{
    return {{"src/main.rs", "main.rs", 12}, {"src/lib.rs", "lib.rs", 4}};
}

std::vector<std::string> opened;

void open(const std::vector<std::string>& paths)
{
    opened = paths;
}

nativane::table table(nativane::ui ui)
{
    // snippet: Table
    // Each has a key, a text that no other one has.
    auto files = ui.records(read_folder(), &file::path);
    // The keys of the selected records.
    auto chosen = ui.state(std::vector<std::string>{});
    auto table = ui.table()
                     .id("files")
                     .accessible_label("Files")
                     .multiple(true)
                     .child(ui.table_column().text("Name").grow(1))
                     .child(ui.table_column().text("Size").width(90))
                     .records(files,
                         [](const file& f) {
                             return std::vector{f.name, std::to_string(f.size) + " kB"};
                         })
                     .on_change([=](const std::vector<std::string>& keys) { chosen.set(keys); })
                     // Enter, or a double click.
                     .on_submit([=] { open(chosen.get()); });
    auto count = files.map(
        [](const std::vector<file>& all) { return std::to_string(all.size()) + " files"; });
    // Changes one row, and copies nothing else.
    files.update("src/main.rs", [](file& f) { f.size = 13; });
    // A right click selects the row first, so it is among the chosen ones.
    auto remove = ui.menu_item().text("Delete").on_click([=] {
        for (const auto& key : chosen.get())
            files.remove(key);
    });
    table.context_menu(ui.menu().child(remove));
    // end: Table
    ui.label().text(count);
    return table;
}

struct task {
    std::string key;
    std::string title;
    bool is_done = false;
};

std::vector<task> read_tasks()
{
    return {{"1", "Buy milk"}, {"2", "Call Ada"}};
}

nativane::list list(nativane::ui ui)
{
    // snippet: List
    auto tasks = ui.records(read_tasks(), &task::key);
    // Builds the row of one record, whose signal it gets. `ui.state` is an error in
    // there: what has to last belongs into the record.
    auto list = ui.list().id("tasks").accessible_label("Tasks").grow(1);
    list.records(tasks, [=](nativane::signal<task> item) {
        return ui.checkbox()
            .text(item.map([](const task& t) { return t.title; }))
            .checked(item.map([](const task& t) { return t.is_done; }))
            .on_change([=](bool on) {
                tasks.update(item.get().key, [=](task& t) { t.is_done = on; });
            });
    });
    // end: List
    return list;
}

nativane::table sorted_table(nativane::ui ui)
{
    // snippet: TableColumn
    auto files = ui.records(read_folder(), &file::path);
    auto name = ui.table_column().id("name").text("Name").grow(1);
    auto size = ui.table_column().id("size").text("Size").width(90);
    size.text_align(nativane::text_align::end);
    // The application sorts, and says where the arrow is.
    name.on_click([=] {
        files.sort_by(&file::name);
        name.sort(nativane::sort_order::ascending);
        size.sort(nativane::sort_order::none);
    });
    size.on_click([=] {
        files.sort_by([](const file& a, const file& b) { return a.size > b.size; });
        size.sort(nativane::sort_order::descending);
        name.sort(nativane::sort_order::none);
    });
    // end: TableColumn
    auto table = ui.table().accessible_label("Sorted files").child(name).child(size);
    return table.records(files,
        [](const file& f) { return std::vector{f.name, std::to_string(f.size) + " kB"}; });
}

nativane::separator separator(nativane::ui ui)
{
    // snippet: Separator
    auto line = ui.separator().id("line");
    // end: Separator
    return line;
}

nativane::column states(nativane::ui ui)
{
    // snippet: states
    auto name = ui.state(std::string{});
    auto is_accepted = ui.state(false);

    // Derived signals are computed, not set. `map` has one input, `combine` two.
    auto greeting = name.map([](const std::string& text) { return "Hello, " + text; });
    auto is_complete = name.combine(is_accepted,
        [](const std::string& text, bool accepted) { return !text.empty() && accepted; });

    auto input = ui.text_input().accessible_label("Name").value(name).on_change(
        [=](const std::string& text) { name.set(text); });
    auto terms = ui.checkbox()
                     .text("I accept the terms")
                     .checked(is_accepted)
                     .on_change([=](bool is_checked) { is_accepted.set(is_checked); });
    auto clear = ui.button().text("Clear").on_click([=] {
        name.set("");
        // `update` gets a copy of the value to change.
        is_accepted.update([](bool& accepted) { accepted = false; });
    });
    // Capture by value: `[=]`, never `[&]`.
    auto greet = ui.button().text("Greet").enabled(is_complete).on_click([=] {
        std::cout << "complete: " << is_complete.get() << ", " << name.get() << '\n';
    });
    auto column = ui.column()
                      .child(input)
                      .child(terms)
                      .child(ui.label().text(greeting))
                      .child(clear)
                      .child(greet);
    // end: states
    return column;
}

nativane::column children(nativane::ui ui)
{
    // snippet: children
    auto list = ui.column().gap(4);
    auto first = ui.label().text("First");
    auto second = ui.label().text("Second");
    list.children({first, second});
    list.insert(0, ui.label().text("Before the first"));
    // Takes a node out. It keeps its state and can be a child again.
    second.detach();
    list.child(second);
    // Destroys a node: using it again is an error.
    first.destroy();
    // Destroys all children.
    list.clear();
    // end: children
    return list;
}

void every_kind_of_node_runs()
{
    int errors = 0;
    nativane::app app("dev.nativane.Reference");
    app.on_error([&](const nativane::error& error) {
        std::cerr << error.what() << '\n';
        ++errors;
    });
    const int status = app.run([](nativane::ui ui) {
        settings_window(ui);
        auto window = ui.window();
        window.child(ui.column().children({dialog(ui, window), column(ui), row(ui), grid(ui), scroll_view(ui), tabs(ui), tab(ui), label(ui),
            button(ui), text_input(ui), text_area(ui), checkbox(ui), toggle(ui), slider(ui), progress_bar(ui),
            image(ui, std::as_bytes(std::span(logo_png))),
            select(ui), radio_group(ui), table(ui), sorted_table(ui), list(ui), separator(ui), states(ui),
            children(ui)}));
        message(ui, window);
        open_dialog(ui, window).destroy();
        save_dialog(ui, window);
        menus(ui, window, ui.state(true));
        window.child(ui.menu().child(menu_item(ui)));
        ui.post([=] { ui.quit(); });
    });
    CHECK(status == 0 && errors == 0);
}

void a_thread_brings_its_result_into_the_interface()
{
    std::string last;
    const int result = nativane::app("dev.nativane.Reference").run([&](nativane::ui ui) {
        // snippet: threads
        auto status = ui.state(std::string{"Loading ..."});
        ui.label().text(status);
        std::thread download([=] {
            // `post` runs the function on the thread of the application. It
            // returns false once that has ended: then stop working.
            ui.post([=] { status.set("Done"); });
        });
        // end: threads
        download.join();
        ui.window().child(ui.label().text(status.map([&last, ui](const std::string& text) {
            last = text;
            if (text == "Done")
                ui.quit();
            return text;
        })));
    });
    CHECK(result == 0 && last == "Done");
}

void wrong_calls_are_returned_together()
{
    // snippet: errors
    // Two wrong calls: the use of a destroyed node, and a value out of range.
    const auto build = [](nativane::ui ui) {
        auto gone = ui.label();
        gone.destroy();
        gone.text("too late");
        ui.window().child(ui.column().gap(-1));
    };
    nativane::app app("dev.nativane.Notes");
    // Gets the errors that arise after the interface was built.
    app.on_error([](const nativane::error& error) { std::cerr << error.what() << '\n'; });
    nativane::run_error result;
    // `status` is the exit status for `main`.
    const int status = app.run(build, result);
    // All wrong calls of the build function: nothing was shown.
    for (const nativane::error& error : result.errors())
        std::cerr << error.what() << '\n';
    // end: errors
    CHECK(status != 0 && result.errors().size() == 2);
}

/// A step that clicks as soon as the platform shows the button, and says why if it does not.
std::function<void()> click_on(nativane::button button)
{
    return [=] {
        const bool is_clicked = nva_test_perform(button.handle(), "click") == NVA_OK;
        if (shown_by_now(is_clicked) && !is_clicked)
            click(button);
    };
}

void a_link_is_copied_and_pasted()
{
    std::string found;
    const int status = nativane::app("dev.nativane.Reference").run([&](nativane::ui ui) {
        // snippet: clipboard
        auto copy = ui.button().text("Copy link").on_click(
            [=] { ui.copy_text("https://nativane.dev"); });
        auto address = ui.state("");
        auto paste = ui.button().text("Paste address").on_click([=] {
            // Runs later, once. Without a text, or if the user refuses, it is empty.
            ui.paste_text([=](const std::string& text) {
                if (!text.empty())
                    address.set(text);
            });
        });
        // end: clipboard
        ui.window().child(ui.row().children({copy, paste}));
        // One after the other: what tries again for itself may come after the other one.
        run_steps(ui, {
            click_on(copy),
            click_on(paste),
            [=, &found] {
                if (shown_by_now(!address.get().empty()))
                    found = address.get();
            },
        });
    });
    CHECK(status == 0);
    CHECK_EQUAL(found, "https://nativane.dev");
}

void quitting_closes_every_window()
{
    int closed = 0;
    const int status = nativane::app("dev.nativane.Reference").run([&](nativane::ui ui) {
        // snippet: quit
        auto quit = ui.button().text("Quit").on_click([=] { ui.quit(); });
        // end: quit
        ui.window().on_closed([&] { ++closed; }).child(quit);
        ui.window().on_closed([&] { ++closed; });
        run_steps(ui, {
            click_on(quit),
            // The application ends before this has waited long enough.
            [] {
                if (!shown_by_now(false))
                    return;
                std::cerr << "the button has not ended the application\n";
                std::exit(1);
            },
        });
    });
    CHECK(status == 0 && closed == 2);
}

/// The example of the proposal, as it stands there.
void a_table_of_files()
{
    const int status = nativane::app("dev.nativane.Reference").run([](nativane::ui ui) {
        // clang-format off
        // snippet: records
        auto files = ui.records(read_folder(), [](const file& f) { return f.path; });
        auto chosen = ui.state(std::vector<std::string>{});

        auto table = ui.table().grow(1)
            .child(ui.table_column().text("Name").grow(1)
                       .on_click([=] { files.sort_by(&file::name); }))
            .child(ui.table_column().text("Size").width(90).text_align(nativane::text_align::end)
                       .on_click([=] { files.sort_by(&file::size); }))
            .records(files, [](const file& f) {
                return std::vector{f.name, std::to_string(f.size) + " kB"};
            })
            .on_change([=](const std::vector<std::string>& keys) { chosen.set(keys); })
            .on_submit([=] { open(chosen.get()); });

        // It follows the selection and the records.
        auto total = ui.label().text(
            files.selected(chosen).map([](const std::vector<file>& found) {
                int size = 0;
                for (const file& f : found)
                    size += f.size;
                return std::to_string(size) + " kB selected";
            }));

        files.update("src/main.rs", [](file& f) { f.size = 14; });
        // end: records
        // clang-format on
        ui.window().child(ui.column().child(table).child(total));
        const auto shows = [=](std::string_view rows) {
            return shown_by_now(std::string_view(nva_test_rows(table.handle())).ends_with(rows));
        };
        const auto check_shows = [=](std::string_view rows) {
            CHECK(std::string_view(nva_test_rows(table.handle())).ends_with(rows));
        };
        run_steps(ui, {
            [=] {
                const auto rows = " in view, src/main.rs=main.rs|14 kB, src/lib.rs=lib.rs|4 kB";
                if (!shows(rows))
                    return;
                check_shows(rows);
                perform(table.handle(), "select src/main.rs");
            },
            // The header of the column "Name".
            [=] { perform(nva_test_child(table.handle(), 0), "click"); },
            [=] {
                const auto rows = " in view, src/lib.rs=lib.rs|4 kB, *src/main.rs=main.rs|14 kB";
                if (!shows(rows))
                    return;
                check_shows(rows);
                CHECK_EQUAL(text_of(total), "14 kB selected");
                perform(table.handle(), "submit");
            },
        });
        opened.clear();
    });
    CHECK(status == 0);
    CHECK(opened == std::vector<std::string>{"src/main.rs"});
}

/// The example of the proposal for a List, as it stands there.
void a_list_of_tasks()
{
    const int status = nativane::app("dev.nativane.Reference").run([](nativane::ui ui) {
        // clang-format off
        // snippet: list-records
        auto tasks = ui.records(read_tasks(), &task::key);
        auto open = tasks.map([](const std::vector<task>& all) {
            return std::to_string(std::ranges::count(all, false, &task::is_done)) + " open";
        });

        auto list = ui.list().row_height(30).height(200);
        // The row is built once. What may change is bound to the signal of the record.
        list.records(tasks, [=](nativane::signal<task> item) {
            return ui.row()
                .child(ui.checkbox()
                    .text(item.map([](const task& t) { return t.title; }))
                    .checked(item.map([](const task& t) { return t.is_done; }))
                    .on_change([=](bool on) {
                        tasks.update(item.get().key, [=](task& t) { t.is_done = on; });
                    }))
                .child(ui.button().text("Remove").on_click([=] {
                    tasks.remove(item.get().key);
                }));
        });

        tasks.put({"3", "Water the plants"});
        tasks.sort_by(&task::title);
        list.scroll_to("3");
        // end: list-records
        // clang-format on
        ui.window().child(ui.column().child(list).child(ui.label().text(open)));
        run_steps(ui, {
            [=] {
                if (!shown_by_now(nva_test_child(list.handle(), 2) != 0))
                    return;
                // The first of each row is its checkbox.
                perform(nva_test_child(nva_test_child(list.handle(), 0), 0), "toggle");
            },
            [=] { CHECK_EQUAL(open.get(), "2 open"); },
        });
    });
    CHECK(status == 0);
}

#ifdef WIN32_BACKEND
void a_calendar_of_windows_is_shown()
{
    HWND shown = nullptr;
    const int status = nativane::app("dev.nativane.Reference").run([&](nativane::ui ui) {
        // snippet: win32
        // With <windows.h> and <nativane/win32.hpp>: the class of the control, its text,
        // its styles, and its natural size.
        HWND calendar = nativane::win32::control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165);
        auto host = ui.native_host().accessible_label("Calendar").content(calendar);
        // end: win32
        shown = calendar;
        ui.window().child(host);
        ui.quit();
    });
    CHECK(status == 0 && DestroyWindow(shown) != 0);
}
#endif

#ifdef GTK
nativane::column volume_control(nativane::ui ui)
{
    // snippet: NativeHost
    // With <nativane/gtk.hpp>, and `nativane::gtk` to link in CMake.
    auto volume = ui.state(50.0);
    GtkWidget* scale = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0, 100, 1);
    // What happens in the widget comes into the interface through a state. GTK
    // keeps a copy of the handle and deletes it with the connection.
    g_signal_connect_data(scale, "value-changed",
        reinterpret_cast<GCallback>(+[](GtkRange* range, gpointer data) {
            static_cast<nativane::state<double>*>(data)->set(gtk_range_get_value(range));
        }),
        new nativane::state<double>(volume),
        [](gpointer data, GClosure*) { delete static_cast<nativane::state<double>*>(data); },
        GConnectFlags{});
    // A widget asks for little space, so say what it gets.
    auto host = ui.native_host().id("volume").accessible_label("Volume").width(200).content(scale);
    // And the state into the widget.
    host.follow(volume, [scale](double value) {
        gtk_range_set_value(reinterpret_cast<GtkRange*>(scale), value);
    });
    // end: NativeHost
    auto label = ui.label().text(volume.map(
        [](double value) { return std::to_string(static_cast<int>(value)) + " %"; }));
    return ui.column().child(host).child(label);
}

void a_widget_of_gtk_is_shown()
{
    int errors = 0;
    nativane::app app("dev.nativane.Reference");
    app.on_error([&](const nativane::error&) { ++errors; });
    const int status = app.run([](nativane::ui ui) {
        ui.window().child(volume_control(ui));
        ui.post([=] { ui.quit(); });
    });
    CHECK(status == 0 && errors == 0);
}
#endif

} // namespace

int main()
{
    every_kind_of_node_runs();
    a_thread_brings_its_result_into_the_interface();
    wrong_calls_are_returned_together();
    a_link_is_copied_and_pasted();
    quitting_closes_every_window();
    a_table_of_files();
    a_list_of_tasks();
#if defined(GTK)
    a_widget_of_gtk_is_shown();
#elif defined(WIN32_BACKEND)
    a_calendar_of_windows_is_shown();
#endif
}
