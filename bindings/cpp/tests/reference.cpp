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

#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <string>
#include <thread>

extern "C" {
// Does what a user does, such as "click". See crates/nativane-ffi/tests/c/support.h.
nva_status nva_test_perform(nva_node node, const char* action);
}

namespace {

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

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
    auto column = ui.column()
                      .padding(16)
                      .gap(8)
                      .align(nativane::align::stretch)
                      .justify(nativane::justify::center)
                      .child(ui.label().text("Name"))
                      .child(ui.text_input().accessible_label("Name"))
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

nativane::label label(nativane::ui ui)
{
    // snippet: Label
    auto files = ui.state(3);
    auto status = ui.label().id("status").text(
        files.map([](int count) { return std::to_string(count) + " files"; }));
    // end: Label
    return status;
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

nativane::table table(nativane::ui ui)
{
    // snippet: Table
    auto chosen = ui.state(std::vector<std::string>{});
    auto files = ui.table()
                     .id("files")
                     .accessible_label("Files")
                     .child(ui.table_column().text("Name").grow(1))
                     .child(ui.table_column().text("Size").width(90).text_align(
                         nativane::text_align::end))
                     .on_change([=](const std::vector<std::string>& keys) { chosen.set(keys); });
    // end: Table
    return files;
}

nativane::table sorted_table(nativane::ui ui)
{
    // snippet: TableColumn
    auto by_name = ui.table_column().id("by_name").text("Name").grow(1);
    by_name.on_click([=] { by_name.sort(nativane::sort_order::ascending); });
    // end: TableColumn
    return ui.table().accessible_label("Sorted files").child(by_name);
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
        window.child(ui.column().children({dialog(ui, window), column(ui), row(ui), scroll_view(ui), label(ui),
            button(ui), text_input(ui), checkbox(ui), toggle(ui), slider(ui), progress_bar(ui),
            select(ui), table(ui), sorted_table(ui), separator(ui), states(ui), children(ui)}));
        message(ui, window);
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

// Clicks as soon as the platform shows the button.
void click(nativane::ui ui, nativane::button button)
{
    ui.post([=] {
        if (nva_test_perform(button.handle(), "click") != NVA_OK)
            click(ui, button);
    });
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
        click(ui, quit);
    });
    CHECK(status == 0 && closed == 2);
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
    gtk_range_set_value(reinterpret_cast<GtkRange*>(scale), volume.get());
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
    quitting_closes_every_window();
#if defined(GTK)
    a_widget_of_gtk_is_shown();
#elif defined(WIN32_BACKEND)
    a_calendar_of_windows_is_shown();
#endif
}
