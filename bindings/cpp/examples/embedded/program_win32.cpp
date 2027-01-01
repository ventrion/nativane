// A page of an application that exists already: the window, its list and its loop are
// those of any program of Win32, and the page "Appearance" comes from Nativane.
#define NOMINMAX
#include <windows.h>

#include <nativane/win32.hpp>

#include <algorithm>

#include "page.hpp"

namespace {

/// The pages, in the order of the list.
HWND list, general, page;

// snippet: embedded-win32
/// Adds the page that Nativane shows.
nativane::running add_appearance(HWND window)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        page = appearance(ui).widget();
        SetParent(page, window);
    });
}

/// Gives the list its place, and the pages theirs: in `WM_SIZE`, and in a `WM_NOTIFY` with
/// `NVA_WIN32_SIZE_CHANGED`, when the page needs another size than before.
void arrange(HWND window)
{
    RECT area{};
    GetClientRect(window, &area);
    const int side = 160 * static_cast<int>(GetDpiForWindow(window)) / 96;
    MoveWindow(list, 0, 0, side, area.bottom, TRUE);
    // What does not fit is cut off, so the page is never lower than it has to be.
    const int width = area.right - side;
    const int height =
        std::max<int>(area.bottom, nativane::win32::sizes(page, width).least_height);
    for (const HWND one : {general, page})
        MoveWindow(one, side, 0, width, height, TRUE);
}
// end: embedded-win32

/// Shows a page and chooses it in the list.
void choose(LRESULT chosen)
{
    SendMessageW(list, LB_SETCURSEL, static_cast<WPARAM>(chosen), 0);
    ShowWindow(general, chosen == 0 ? SW_SHOW : SW_HIDE);
    ShowWindow(page, chosen == 1 ? SW_SHOW : SW_HIDE);
}

LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    switch (message) {
    case WM_SIZE:
        arrange(window);
        return 0;
    case WM_NOTIFY:
        if (reinterpret_cast<const NMHDR*>(lparam)->code == NVA_WIN32_SIZE_CHANGED)
            arrange(window);
        return 0;
    case WM_COMMAND:
        if (reinterpret_cast<HWND>(lparam) == list && HIWORD(wparam) == LBN_SELCHANGE)
            choose(SendMessageW(list, LB_GETCURSEL, 0, 0));
        return 0;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    default:
        return DefWindowProcW(window, message, wparam, lparam);
    }
}

/// The window with its list and its own page, not shown yet.
HWND create_window()
{
    WNDCLASSW kind{};
    kind.lpfnWndProc = procedure;
    kind.hCursor = LoadCursor(nullptr, IDC_ARROW);
    kind.hbrBackground = reinterpret_cast<HBRUSH>(static_cast<INT_PTR>(COLOR_WINDOW + 1));
    kind.lpszClassName = L"Preferences";
    RegisterClassW(&kind);
    const HWND window = CreateWindowExW(0, L"Preferences", L"Preferences",
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, 560, 320, nullptr,
        nullptr, nullptr, nullptr);
    // Sizes are in pixels of the screen, whose scale the window knows once it is there.
    const UINT dpi = GetDpiForWindow(window);
    SetWindowPos(window, nullptr, 0, 0, MulDiv(560, dpi, 96), MulDiv(320, dpi, 96),
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    NONCLIENTMETRICSW look{};
    look.cbSize = sizeof look;
    SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, sizeof look, &look, 0, dpi);
    // The controls have it until the process ends.
    const HFONT font = CreateFontIndirectW(&look.lfMessageFont);
    const auto child = [=](const wchar_t* of, const wchar_t* text, DWORD style) {
        const HWND made = CreateWindowExW(
            0, of, text, WS_CHILD | style, 0, 0, 0, 0, window, nullptr, nullptr, nullptr);
        SendMessageW(made, WM_SETFONT, reinterpret_cast<WPARAM>(font), FALSE);
        return made;
    };
    list = child(L"ListBox", L"",
        WS_VISIBLE | WS_TABSTOP | WS_BORDER | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT);
    for (const wchar_t* const name : {L"General", L"Appearance"})
        SendMessageW(list, LB_ADDSTRING, 0, reinterpret_cast<LPARAM>(name));
    general = child(L"Static", L"A page of Win32", 0);
    return window;
}

} // namespace

int main()
{
    // Most programs say this in their manifest.
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    const HWND window = create_window();
    // The page ends with the window.
    const nativane::running running = add_appearance(window);
    if (!running)
        return 1;
    choose(1);
    ShowWindow(window, SW_SHOWNORMAL);
    MSG message;
    while (GetMessageW(&message, nullptr, 0, 0) > 0) {
        // Tab goes into the page and out of it, as among the controls of the window.
        if (!IsDialogMessageW(window, &message)) {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    return 0;
}
