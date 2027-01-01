// A small browser: an address, a page, and what the user does there. "Notes" shows HTML of
// the application instead, which sends what is typed in it.

// The header of the platform comes first.
#if defined(__APPLE__)
#include <nativane/appkit.hpp>
#else
#include <nativane/gtk.hpp>
#endif
#include <nativane_browser.hpp>

#include <algorithm>
#include <format>
#include <string>

// snippet: program
using nativane_browser::browser;

constexpr const char* notes = R"html(<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>)html";

// The characters of a text in UTF-8: all bytes but those that go on with one.
auto characters(const std::string& text)
{
    return std::ranges::count_if(text, [](char byte) { return (byte & 0xC0) != 0x80; });
}

int main(int argc, char** argv)
{
    return nativane::app("dev.nativane.Browser").run([=](nativane::ui ui) {
        // Without an address on the command line it begins with the notes.
        const std::string first = argc > 1 ? argv[1] : "";
        auto address = ui.state(first);
        auto typed = ui.state(first);
        auto title = ui.state("");
        auto problem = ui.state("");

        auto page = browser(ui).id("page").accessible_label("Page").address(address).grow(1);
        if (first.empty())
            page.html(notes);
        page.on_address([=](const std::string& now) {
                address.set(now);
                typed.set(now);
                problem.set("");
            })
            .on_title([=](const std::string& now) { title.set(now); })
            .on_error([=](const std::string& why) { problem.set(why); })
            // It opens no window; here the page takes the place of the one before.
            .on_new_window([=](const std::string& wanted) { address.set(wanted); })
            .on_message([=](const std::string& note) {
                page.send(std::format("{} characters", characters(note)));
            });

        auto go = ui.text_input()
                      .id("address")
                      .accessible_label("Address")
                      .value(typed)
                      .on_change([=](std::string text) { typed.set(text); })
                      .on_submit([=] {
                          problem.set("");
                          if (typed.get() == address.get())
                              page.reload();
                          else
                              address.set(typed.get());
                      })
                      .grow(1);
        auto button = [&](const char* id, const char* text) {
            return ui.button().id(id).text(text);
        };
        auto bar = ui.row()
                       .gap(8)
                       .child(button("back", "Back").on_click([=] { page.back(); }))
                       .child(button("forward", "Forward").on_click([=] { page.forward(); }))
                       .child(button("reload", "Reload").on_click([=] { page.reload(); }))
                       .child(go)
                       .child(button("notes", "Notes").on_click([=] {
                           typed.set("");
                           address.set("");
                           page.html(notes);
                       }));
        auto status = ui.label().id("problem").text(problem);
        ui.window().id("main").title(title).width(720).height(520).child(
            ui.column().padding(12).gap(8).child(bar).child(page).child(status));
    });
}
// end: program
