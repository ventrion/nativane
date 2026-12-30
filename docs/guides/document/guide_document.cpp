// The program of the guide "A document": a small text editor.

#include <nativane.hpp>

#include <filesystem>
#include <fstream>
#include <functional>
#include <iterator>
#include <string>
#include <vector>

namespace {

using next = std::function<void()>;

// Nativane has paths in UTF-8, which std::filesystem has to be told.
std::filesystem::path to_path(const std::string& path)
{
    return std::u8string(path.begin(), path.end());
}

// snippet: document
// What the application knows. It is copied into every handler: all of it are
// small handles.
struct document {
    nativane::ui ui;
    nativane::window window;
    nativane::state<std::string> text;
    // The path of the file, or empty before there is one.
    nativane::state<std::string> path;
    nativane::state<bool> is_changed;
    // end: document

    // snippet: leave
    // Asks what to do with changes, if there are any, and then goes on.
    void leave(next then) const
    {
        if (!is_changed.get())
            return then();
        ui.message()
            .id("unsaved")
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm([doc = *this, then] { doc.save(then); })
            .reject("Don't save")
            .on_reject(then)
            .cancel("Cancel")
            .open(window);
    }

    void clear() const { show("", ""); }
    // end: leave

    // snippet: save
    void save(next then = [] {}) const
    {
        if (!path.get().empty())
            return write(path.get(), then);
        ui.save_dialog()
            .id("save-dialog")
            .file_name("note.txt")
            .extensions({"txt"})
            .on_confirm([doc = *this, then](const std::string& to) { doc.write(to, then); })
            .open(window);
    }

    void write(const std::string& to, const next& then) const
    {
        std::ofstream file(to_path(to), std::ios::binary);
        file << text.get();
        file.close();
        if (!file)
            return tell("Cannot save the file", to);
        path.set(to);
        is_changed.set(false);
        then();
    }
    // end: save

    // snippet: open
    void open() const
    {
        ui.open_dialog()
            .id("open-dialog")
            .extensions({"txt"})
            .on_confirm([doc = *this](const std::vector<std::string>& paths) {
                doc.read(paths.front());
            })
            .open(window);
    }

    void read(const std::string& from) const
    {
        std::ifstream file(to_path(from), std::ios::binary);
        if (!file)
            return tell("Cannot open the file", from);
        std::istreambuf_iterator<char> begin(file), end;
        show(std::string(begin, end), from);
    }

    void show(const std::string& content, const std::string& from) const
    {
        text.set(content);
        path.set(from);
        is_changed.set(false);
    }

    void tell(const char* title, const std::string& about) const
    {
        ui.message().id("error").title(title).text(about).open(window);
    }
    // end: open
};

void build(nativane::ui ui)
{
    document doc{ui, ui.window().id("main").width(480).height(320), ui.state(""),
        ui.state(""), ui.state(false)};

    // snippet: window
    auto text = ui.text_area()
                    .id("text")
                    .accessible_label("Text")
                    .grow(1)
                    .value(doc.text)
                    .on_change([=](const std::string& content) {
                        doc.text.set(content);
                        doc.is_changed.set(true);
                    })
                    .focus();
    auto title = doc.path.combine(doc.is_changed, [](const std::string& path, bool is_changed) {
        auto name = path.substr(path.find_last_of("/\\") + 1);
        if (name.empty())
            name = "Untitled";
        return is_changed ? name + " (changed)" : name;
    });
    auto content = ui.column().padding(8).align(nativane::align::stretch).child(text);
    doc.window.title(title).child(content);
    // end: window

    // snippet: menu
    auto item = [=](const char* id, const char* label, const char* keys, next then) {
        return ui.menu_item().id(id).text(label).shortcut(keys).on_click(then);
    };
    doc.window.child(
        ui.menu()
            .text("File")
            .child(item("menu-new", "New", "Ctrl+N",
                [=] { doc.leave([=] { doc.clear(); }); }))
            .child(item("menu-open", "Open…", "Ctrl+O",
                [=] { doc.leave([=] { doc.open(); }); }))
            .child(item("menu-save", "Save", "Ctrl+S", [=] { doc.save(); }))
            .child(ui.separator())
            .child(ui.menu_item().id("menu-quit").role(nativane::menu_role::quit)));
    // end: menu

    // snippet: close
    // The button of the window and "Quit" both ask here.
    doc.window.on_close_requested([=] { doc.leave([=] { doc.window.close(); }); });
    // end: close
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideDocument").run(build);
}
