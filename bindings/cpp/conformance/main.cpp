// The C++ program of the suite for bindings. What it does and prints is said in
// crates/nativane-conformance/src/bin/nativane-binding/main.rs, the same program
// in Rust, whose interfaces these are.

#include <nativane.hpp>
#if defined(GTK)
#include <nativane/gtk.hpp>
#elif defined(WIN32_BACKEND)
#include <nativane/win32.hpp>
#elif defined(APPKIT)
#include <objc/message.h>
#include <objc/runtime.h>

#include <nativane/appkit.hpp>
#endif

#include <atomic>
#include <cctype>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

#include "every.hpp"
#include "log.hpp"

namespace {

/// A button with its id as text. It writes its click to the log and then does
/// `action`.
template <class F>
nativane::button button(nativane::ui ui, event_log log, std::string id, F action)
{
    return ui.button().id(id).text(id).on_click([=] {
        log.event(id, "click");
        action();
    });
}

void signals(nativane::ui ui)
{
    event_log log(ui);
    auto count = ui.state(0);
    auto name = ui.state("Ada");
    auto code = ui.state("AB");
    auto is_on = ui.state(false);

    auto counted = count.map([](int n) { return std::to_string(n) + " clicks"; });
    auto summary = name.combine(
        count, [](const std::string& of, int n) { return of + ": " + std::to_string(n); });
    // Its text follows the signal, until the button `fix` sets one.
    auto shown = ui.label().id("counted").text(counted);
    // A double, insets, a length and an enum that follow.
    auto bound = ui.column()
                     .id("bound")
                     .gap(count.map([](int n) { return n * 1.0; }))
                     .padding(count)
                     .width(count.map([](int n) { return 200 + n; }))
                     .align(is_on.map([](bool on) {
                         return on ? nativane::align::center : nativane::align::start;
                     }));

    // The handler of this one takes what was entered over into the state.
    auto by_name = ui.text_input().id("name").value(name).on_change([=](std::string text) {
        log.event("name", "change", text);
        name.set(text);
    });
    // And the handler of this one corrects it.
    auto by_code = ui.text_input().id("code").value(code).on_change([=](std::string text) {
        log.event("code", "change", text);
        for (char& c : text)
            c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
        code.set(text);
    });
    auto on = ui.checkbox().id("on").text("On").checked(is_on).on_change([=](bool value) {
        log.event("on", "change", value);
        is_on.set(value);
    });

    auto more = button(ui, log, "more", [=] { count.update([](int& n) { n += 1; }); });
    auto reset = button(ui, log, "reset", [=] { count.set(0); });
    // A value ends the binding.
    auto fix = button(ui, log, "fix", [=] { shown.text("fixed"); });
    auto copy = ui.label().id("copy");
    auto take = button(ui, log, "take", [=] { copy.text(name.get()); });

    ui.window().id("main").child(
        ui.column()
            .child(shown)
            .child(ui.label().id("summary").text(summary))
            .child(bound)
            .child(by_name)
            .child(by_code)
            .child(on)
            // A bool that follows.
            .child(ui.label().id("hint").text("On").visible(is_on))
            .child(ui.button().id("off").text("Off").enabled(is_on.map([](bool value) { return !value; })))
            .children({more, reset, fix, take})
            .child(copy)
            .child(log.label()));
}

void children(nativane::ui ui)
{
    event_log log(ui);
    auto item = [=](const char* id) { return ui.label().id(id).text(id); };
    auto a = item("a"), b = item("b"), c = item("c"), d = item("d"), e = item("e");
    auto list = ui.column().id("list").children(std::vector{a, b}).child(c);
    auto other = ui.row().id("other").children({e});
    auto own = ui.button().id("own").text("own");
    own.on_click([=] {
        log.event("own", "click");
        own.destroy();
    });
    ui.window().id("main").child(
        ui.column()
            .children({list, other})
            .children({
                button(ui, log, "insert", [=] { list.insert(1, d); }),
                // To another parent, and to the end of the same one.
                button(ui, log, "move", [=] { other.child(a); }),
                button(ui, log, "last", [=] { list.child(d); }),
                // What is taken out keeps its state, and can be a child again.
                button(ui, log, "detach", [=] { c.detach(); }),
                button(ui, log, "attach", [=] { other.insert(0, c); }),
                button(ui, log, "destroy", [=] { b.destroy(); }),
                button(ui, log, "clear", [=] { list.clear(); }),
            })
            .child(own)
            .child(log.label()));
}

void windows(nativane::ui ui)
{
    event_log log(ui);
    auto second = ui.state<std::optional<nativane::window>>({});
    auto input = ui.text_input().id("input").accessible_label("Input");
    auto main = ui.window().id("main").title("Main");
    main.on_close_requested([=] { log.event("main", "close_requested"); })
        .child(
            ui.column()
                .children({
                    button(ui, log, "open",
                        [=] {
                            // With the first handler it stays when the user asks to
                            // close it.
                            second.set(ui.window()
                                           .id("second")
                                           .title("Second")
                                           .on_close_requested(
                                               [=] { log.event("second", "close_requested"); })
                                           .on_closed([=] { log.event("second", "closed"); })
                                           .child(ui.label().id("inside").text("Inside")));
                        }),
                    button(ui, log, "shut",
                        [=] {
                            if (auto window = second.get())
                                window->close();
                        }),
                    button(ui, log, "focus", [=] { input.focus(); }),
                    // Closing the last window ends the application, without asking.
                    button(ui, log, "end", [=] { main.close(); }),
                })
                .child(input)
                .child(log.label()));
}

/// A Table of records, with the name as the key. A click on a header sorts, the
/// buttons change the records, and a Label counts them.
void records(nativane::ui ui)
{
    struct file {
        std::string name;
        int size;
    };
    event_log log(ui);
    auto files = ui.records({file{"b", 2}, file{"a", 3}, file{"c", 1}}, &file::name);
    auto chosen = ui.state(std::vector<std::string>{});
    auto table = ui.table()
                     .id("files")
                     .accessible_label("Files")
                     .multiple(true)
                     .height(200)
                     .width(300)
                     .child(ui.table_column().id("name").text("Name").grow(1).on_click([=] {
                         log.event("name", "click");
                         files.sort_by(&file::name);
                     }))
                     .child(ui.table_column().id("size").text("Size").width(90).on_click([=] {
                         log.event("size", "click");
                         files.sort_by(&file::size);
                     }))
                     .records(files,
                         [](const file& f) {
                             return std::vector{f.name, std::to_string(f.size) + " kB"};
                         })
                     .selection(chosen)
                     .on_change([=](const std::vector<std::string>& keys) {
                         log.event("files", "change", keys);
                         chosen.set(keys);
                     })
                     .on_submit([=] { log.event("files", "submit"); });
    auto count = files.map(
        [](const std::vector<file>& all) { return std::to_string(all.size()) + " files"; });
    ui.window().child(
        ui.column()
            .child(table)
            .child(ui.label().id("count").text(count))
            .children({
                button(ui, log, "change",
                    [=] { files.update("b", [](file& f) { f.size = 5; }); }),
                button(ui, log, "add", [=] { files.put({"d", 0}); }),
                button(ui, log, "remove", [=] { files.remove("a"); }),
            })
            .child(log.label()));
}

/// A List of records, with the name as the key. The row of each has two Labels and a
/// Button that doubles the size; further buttons change the records, and a Label counts
/// them.
void list(nativane::ui ui)
{
    struct file {
        std::string name;
        int size;
    };
    event_log log(ui);
    auto files = ui.records({file{"b", 2}, file{"a", 3}, file{"c", 1}}, &file::name);
    auto list = ui.list().id("files").accessible_label("Files").row_height(30).height(200)
                    .width(300)
                    .records(files, [=](nativane::signal<file> item) {
                        const std::string name = item.get().name;
                        const std::string twice = "double-" + name;
                        return ui.row()
                            .child(ui.label().id("name-" + name).text(
                                item.map([](const file& f) { return f.name; })))
                            .child(ui.label().id("size-" + name).text(item.map(
                                [](const file& f) { return std::to_string(f.size) + " kB"; })))
                            .child(ui.button().id(twice).text("Double").on_click([=] {
                                log.event(twice, "click");
                                files.update(item.get().name, [](file& f) { f.size *= 2; });
                            }));
                    });
    auto count = files.map(
        [](const std::vector<file>& all) { return std::to_string(all.size()) + " files"; });
    ui.window().child(
        ui.column()
            .child(list)
            .child(ui.label().id("count").text(count))
            .children({
                button(ui, log, "sort", [=] { files.sort_by(&file::name); }),
                button(ui, log, "add", [=] { files.put({"d", 0}); }),
                button(ui, log, "remove", [=] { files.remove("a"); }),
            })
            .child(log.label()));
}

/// A view with more in it than it shows.
void scrolling(nativane::ui ui)
{
    event_log log(ui);
    std::vector<nativane::label> lines;
    for (int index = 0; index < 20; ++index)
        lines.push_back(ui.label().id("line" + std::to_string(index)).height(50));
    auto first = lines.front(), last = lines.back();
    ui.window().id("main").child(
        ui.column()
            .children({
                button(ui, log, "end", [=] { last.scroll_into_view(); }),
                button(ui, log, "start", [=] { first.scroll_into_view(); }),
            })
            .child(ui.scroll_view().id("view").height(100).child(ui.column().children(lines)))
            .child(log.label()));
}

/// A label with a context menu, which is replaced and taken away.
void context_menu(nativane::ui ui)
{
    event_log log(ui);
    auto menu = [=](const char* id) {
        return ui.menu().child(
            ui.menu_item().id(id).text(id).on_click([=] { log.event(id, "click"); }));
    };
    auto label = ui.label().id("label").text("Label").context_menu(menu("old"));
    ui.window().id("main").child(
        ui.column()
            .child(label)
            .children({
                button(ui, log, "replace", [=] { label.context_menu(menu("new")); }),
                button(ui, log, "remove", [=] { label.remove_context_menu(); }),
            })
            .child(log.label()));
}

/// Ends the application from inside, with a window whose handler would keep it. What
/// is posted before that must not run.
void clipboard(nativane::ui ui)
{
    event_log log(ui);
    auto text = ui.state("");
    auto is_both = ui.state(false);
    auto found = ui.state("");
    const auto paste = [=] {
        ui.paste_text([=](const std::string& pasted) { found.set(found.get() + "[" + pasted + "]"); });
    };
    ui.window().id("main").title("Main").child(
        ui.column()
            .child(ui.text_area().id("text").accessible_label("Text").value(text).on_change(
                [=](const std::string& value) {
                    text.set(value);
                    log.event("text", "change");
                }))
            .child(ui.checkbox().id("both").text("Both").checked(is_both).on_change(
                [=](bool checked) {
                    is_both.set(checked);
                    log.event("both", "change");
                }))
            .children({
                button(ui, log, "copy",
                    [=] {
                        ui.copy_text(text.get());
                        if (is_both.get())
                            paste();
                    }),
                button(ui, log, "paste", paste),
            })
            .child(ui.label().id("found").text(found))
            .child(log.label()));
}

void quit(nativane::ui ui)
{
    event_log log(ui);
    ui.window().id("main").title("Main").child(
        ui.column()
            .children({
                button(ui, log, "open",
                    [=] {
                        ui.window().id("second").title("Second").on_close_requested(
                            [=] { log.event("second", "close_requested"); });
                    }),
                button(ui, log, "quit",
                    [=] {
                        ui.post([] { std::_Exit(3); });
                        ui.quit();
                    }),
            })
            .child(log.label()));
}

/// Mistakes, each in a line of its own and in this order.
void errors(nativane::ui ui)
{
    auto window = ui.window();
    auto column = ui.column();
    window.child(column);
    auto gone = ui.button();
    gone.destroy();
    auto count = ui.state(0);
    auto other = ui.state(0);

    ui.checkbox().width(-4);
    ui.text_input().height(-3);
    ui.label().min_width(-2);
    ui.row().gap(-8);
    column.padding(-1);
    gone.text("too late");
    window.child(ui.label());
    // A function that computes must not set a state.
    auto unused = count.map([=](int n) {
        other.set(1);
        return n;
    });
    throw std::runtime_error("the application's own error");
}

/// An interface without a window, which would never end.
void no_window(nativane::ui ui)
{
    ui.label().text("Alone");
}

/// What the handler for errors needs, once the interface is there.
struct error_list {
    nativane::state<std::string> text;
    nativane::column column;
};

/// Mistakes made while the application runs. The handler for errors adds each as
/// a line to the text of the label `errors`.
int later_errors(nativane::app app)
{
    auto list = std::make_shared<std::optional<error_list>>();
    app.on_error([=](const nativane::error& error) {
        if (!*list)
            return;
        (*list)->text.update([&](std::string& all) { all += std::string(error.what()) + "\n"; });
        // A mistake of the handler itself is printed, and not given to it.
        if (std::string(error.method()) == "width")
            (*list)->column.padding(-1);
    });
    return app.run([=](nativane::ui ui) {
        event_log log(ui);
        auto text = ui.state("");
        auto is_wrong = ui.state(false);
        auto column = ui.column();
        *list = error_list{text, column};

        auto gone = ui.button();
        gone.destroy();
        // The mistake of a later value of a signal.
        auto row = ui.row().gap(is_wrong.map([](bool wrong) { return wrong ? -1 : 2; }));
        auto status = ui.label().id("status").text("started");
        ui.window().id("main").child(
            column
                .children({
                    button(ui, log, "wrong", [=] { column.gap(-1); }),
                    button(ui, log, "gone", [=] { gone.text("x"); }),
                    button(ui, log, "signal", [=] { is_wrong.set(true); }),
                    // The handler for errors makes a mistake when it gets this one.
                    button(ui, log, "inner", [=] { status.width(-1); }),
                    button(ui, log, "more", [=] { status.text("still here"); }),
                })
                .child(row)
                .child(status)
                .child(ui.label().id("errors").text(text))
                .child(log.label()));
    });
}

/// A handler that throws.
int failing_handler(nativane::app app)
{
    auto errors = std::make_shared<std::optional<nativane::state<std::string>>>();
    app.on_error([=](const nativane::error& error) {
        if (*errors)
            (*errors)->update([&](std::string& all) { all += std::string(error.what()) + "\n"; });
    });
    return app.run([=](nativane::ui ui) {
        event_log log(ui);
        *errors = ui.state("");
        auto did = ui.label().id("did");
        auto status = ui.label().id("status").text("started");
        ui.window().id("main").child(
            ui.column()
                .children({
                    button(ui, log, "fail",
                        [=] {
                            did.text("before");
                            throw std::runtime_error("the handler fails");
                        }),
                    button(ui, log, "more", [=] { status.text("still here"); }),
                })
                .children({did, status})
                .child(ui.label().id("errors").text(**errors))
                .child(log.label()));
    });
}

#if defined(GTK)
GtkWidget* drawing(nativane::ui)
{
    return gtk_drawing_area_new();
}
GtkWidget* field(nativane::ui)
{
    return gtk_entry_new();
}
#elif defined(WIN32_BACKEND)
HWND drawing(nativane::ui ui)
{
    return nativane::win32::control(ui, "Static", "", 0, 100, 20);
}
HWND field(nativane::ui ui)
{
    constexpr std::uint32_t tab_stop = 0x00010000; // WS_TABSTOP
    return nativane::win32::control(ui, "Edit", "", tab_stop, 100, 20);
}
#elif defined(APPKIT)
/// `[[[name alloc] init] autorelease]`: the host retains it.
NSView* view(const char* name)
{
    const auto send = reinterpret_cast<id (*)(id, SEL)>(objc_msgSend);
    const id made = send(reinterpret_cast<id>(objc_getClass(name)), sel_registerName("new"));
    return reinterpret_cast<NSView*>(send(made, sel_registerName("autorelease")));
}
NSView* drawing(nativane::ui)
{
    return view("NSView");
}
NSView* field(nativane::ui)
{
    return view("NSTextField");
}
#endif

/// A widget of the platform in a native host, replaced, given the focus and taken
/// out.
void content(nativane::ui ui)
{
#if defined(GTK) || defined(WIN32_BACKEND) || defined(APPKIT)
    event_log log(ui);
    auto host = ui.native_host().id("host").content(drawing(ui));
    ui.window().id("main").child(
        ui.column()
            .child(host)
            .children({
                button(ui, log, "replace", [=] { host.content(field(ui)); }),
                button(ui, log, "focus", [=] { host.focus(); }),
                button(ui, log, "remove", [=] { host.remove_content(); }),
            })
            .child(log.label()));
#else
    // The suite does not run it without the capability.
    ui.window();
#endif
}

/// `start` has another thread hand two texts to that of the application, which
/// appends each to the state that `done` shows.
void post(nativane::ui ui)
{
    event_log log(ui);
    auto done = ui.state("");
    ui.window().id("main").child(
        ui.column()
            .child(ui.button().id("start").text("start").on_click([=] {
                log.event("start", "click");
                std::thread([=] {
                    for (const char* part : {"one ", "two"})
                        ui.post([=] { done.update([=](std::string& all) { all += part; }); });
                }).detach();
            }))
            .child(ui.label().id("done").text(done))
            .child(log.label()));
}

/// `some` posts 500 functions, each of which keeps the application busy for 100
/// microseconds and adds one to the number that `done` shows. `start` has four
/// threads post such functions without a pause, and returns when 1,100 are waiting.
/// The 1,000th that runs ends the application.
void flood(nativane::ui ui)
{
    using clock = std::chrono::steady_clock;
    event_log log(ui);
    auto done = ui.state(0);
    auto waiting = std::make_shared<std::atomic<int>>(0);
    // Only the thread of the application uses it.
    auto ran = std::make_shared<int>(0);
    auto work = [] {
        const auto end = clock::now() + std::chrono::microseconds(100);
        while (clock::now() < end)
            ;
    };
    auto piece = [=] {
        work();
        --*waiting;
        if (++*ran == 1'000)
            ui.quit();
    };
    auto post = [=] {
        for (;;) {
            if (*waiting >= 20'000) {
                std::this_thread::yield();
                continue;
            }
            ++*waiting;
            if (!ui.post(piece))
                return;
        }
    };
    ui.window().id("main").child(
        ui.column()
            .children({
                button(ui, log, "some",
                    [=] {
                        for (int i = 0; i < 500; ++i)
                            ui.post([=] {
                                work();
                                done.set(done.get() + 1);
                            });
                    }),
                button(ui, log, "start",
                    [=] {
                        for (int i = 0; i < 4; ++i)
                            std::thread(post).detach();
                        while (*waiting < 1'100)
                            std::this_thread::yield();
                    }),
            })
            .child(ui.label().id("done").text(
                done.map([](int number) { return std::to_string(number); })))
            .child(log.label()));
}

} // namespace

int main(int count, char** arguments)
{
    const std::string scenario = count > 1 ? arguments[count - 1] : "";
    nativane::app app("dev.nativane.Binding");
    if (scenario == "every")
        return app.run(every);
    if (scenario == "signals")
        return app.run(signals);
    if (scenario == "children")
        return app.run(children);
    if (scenario == "windows")
        return app.run(windows);
    if (scenario == "records")
        return app.run(records);
    if (scenario == "list")
        return app.run(list);
    if (scenario == "scrolling")
        return app.run(scrolling);
    if (scenario == "context_menu")
        return app.run(context_menu);
    if (scenario == "clipboard")
        return app.run(clipboard);
    if (scenario == "quit")
        return app.run(quit);
    if (scenario == "errors")
        return app.run(errors);
    if (scenario == "no_window")
        return app.run(no_window);
    if (scenario == "later_errors")
        return later_errors(app);
    if (scenario == "failing_handler")
        return failing_handler(app);
    if (scenario == "content")
        return app.run(content);
    if (scenario == "post")
        return app.run(post);
    if (scenario == "flood")
        return app.run(flood);
    std::fprintf(stderr, "there is no scenario \"%s\"\n", scenario.c_str());
    return 1;
}
