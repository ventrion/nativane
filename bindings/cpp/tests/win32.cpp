// Windows of Win32 in an interface: whose they are, and their errors.

// All of it, with macros such as `min`, `near` and `small`, which the headers of
// Nativane have to bear.
#include <windows.h>

#include <commctrl.h>
#include <olectl.h>

#include <nativane.hpp>
#include <nativane/win32.hpp>

#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

namespace {

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

bool is_shown(HWND window)
{
    return IsWindowVisible(window) != 0;
}

/// Sets the state behind `data` when the text field that it is put on has changed.
LRESULT CALLBACK on_message(HWND window, UINT message, WPARAM word, LPARAM more, UINT_PTR id,
    DWORD_PTR data)
{
    if (message == OCM__BASE + WM_COMMAND && HIWORD(word) == EN_CHANGE) {
        wchar_t text[32];
        GetWindowTextW(window, text, 32);
        reinterpret_cast<nativane::state<int>*>(data)->set(lstrlenW(text));
    }
    if (message == WM_NCDESTROY) {
        RemoveWindowSubclass(window, on_message, id);
        delete reinterpret_cast<nativane::state<int>*>(data);
    }
    return DefSubclassProc(window, message, word, more);
}

} // namespace

int main()
{
    HWND first = nullptr;
    HWND second = nullptr;
    int length = 0;
    std::vector<std::string> errors;
    nativane::app app("org.example.Test");
    app.on_error([&](const nativane::error& error) { errors.emplace_back(error.what()); });
    const int status = app.run([&](nativane::ui ui) {
        auto entered = ui.state(0);
        first = nativane::win32::control(ui, "Static", "First", 0, 80, 20);
        second = nativane::win32::control(ui, "Edit", "", WS_TABSTOP, 80, 20);
        SetWindowSubclass(second, on_message, 1,
            reinterpret_cast<DWORD_PTR>(new nativane::state<int>(entered)));
        auto host = ui.native_host().grow(1).content(first);
        auto unused = ui.native_host();
        ui.window().child(host);

        // Once the window is there, each in a turn of its own.
        ui.post([&, ui, host, unused, entered] {
            ui.post([&, ui, host, unused, entered] {
                CHECK(is_shown(first));
                host.content(second);
                CHECK(!is_shown(first) && is_shown(second));
                SetWindowTextW(second, L"four");
                length = entered.get();
                unused.content(first).remove_content();
                CHECK(IsWindow(first));
                unused.destroy();
                unused.content(first);
                (void)nativane::win32::control(ui, "NoSuchClass", "", 0, 80, 20);
                ui.quit();
            });
        });
    });
    CHECK(status == 0);
    CHECK(length == 4);
    // They are still there, and in no window.
    CHECK(IsWindow(first) && IsWindow(second) && !is_shown(second));
    CHECK(DestroyWindow(first) && DestroyWindow(second));
    CHECK(errors.size() == 2);
    CHECK(errors[0].find("native_host.content: the node was destroyed") != std::string::npos);
    CHECK(errors[1].find("win32.control: ") != std::string::npos);
    CHECK(errors[1].find("NoSuchClass") != std::string::npos);
}
