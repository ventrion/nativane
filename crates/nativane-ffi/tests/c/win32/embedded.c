/* A program with windows and a loop of its own that shows Windows of the library in
   them. */

/* Without the old sockets, which those of the tests would clash with. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "nativane_win32.h"

#include "../support.h"

#define WIDGET HWND
#define AROUND HWND

/* What a window of the program was told. */
static struct {
    int changes;
    int least_width, least_height, natural_width, natural_height;
} at;

static WIDGET widget_of(nva_node window)
{
    return nva_win32_window_widget(window);
}

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    if (message == WM_NOTIFY && ((const NMHDR *)lparam)->code == NVA_WIN32_SIZE_CHANGED) {
        HWND widget = ((const NMHDR *)lparam)->hwndFrom;
        CHECK(GetParent(widget) == window);
        at.changes++;
        CHECK(nva_win32_sizes(widget, -1, &at.least_width, &at.least_height, &at.natural_width,
                              &at.natural_height) == NVA_OK);
        return 0;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

static AROUND around_new(void)
{
    HWND window = CreateWindowExW(0, L"Around", L"Around", WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                                  20, 20, 400, 300, NULL, NULL, NULL, NULL);
    CHECK(window != NULL);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    return window;
}

static void around_put(AROUND around, WIDGET widget)
{
    CHECK(SetParent(widget, around) != NULL);
    CHECK(MoveWindow(widget, 0, 0, 300, 200, TRUE));
    ShowWindow(widget, SW_SHOW);
}

static void around_end(AROUND around)
{
    CHECK(DestroyWindow(around));
}

static void pass(void)
{
    MSG message;
    MsgWaitForMultipleObjects(0, NULL, FALSE, 10, QS_ALLINPUT);
    while (PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

#include "../embedded.h"

/* The thread keeps its awareness of the scale, or the widget would not go into a window
   that the program has made before. Call it first, as nva_app_new changes that. */
static void the_program_keeps_its_awareness(void)
{
    DPI_AWARENESS_CONTEXT before = GetThreadDpiAwarenessContext();
    AROUND around = around_new();
    struct page page;
    page_new(&page);
    CHECK(AreDpiAwarenessContextsEqual(before, GetThreadDpiAwarenessContext()));
    around_put(around, widget_of(page.window));
    CHECK(nva_app_start(page.app) == NVA_OK);
    CHECK(AreDpiAwarenessContextsEqual(before, GetThreadDpiAwarenessContext()));
    page_click(&page);
    around_end(around);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
}

static void write_more(struct page *page)
{
    CHECK(nva_button_set_text(page->button, "Save this and all the others", NVA_STRLEN) == NVA_OK);
}

static void the_program_asks_for_the_size(void)
{
    struct page page;
    int least = -1, natural = -1, height = -1;
    AROUND around = page_shown(&page);
    HWND widget = widget_of(page.window);
    page.act = write_more;
    CHECK(nva_win32_sizes(widget, -1, NULL, NULL, &natural, NULL) == NVA_OK);
    CHECK(natural > 0);
    at.changes = 0;
    page_click(&page);
    LOOP_UNTIL(at.changes > 0);
    CHECK(at.natural_width > natural && at.natural_height > 0);
    CHECK(at.least_width > 0 && at.least_width <= at.natural_width);
    CHECK(nva_win32_sizes(widget, 1000, &least, &height, NULL, NULL) == NVA_OK);
    CHECK(least == at.least_width && height == at.least_height);

    /* What is left is a window without content, which the program destroys. */
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    CHECK(IsWindow(widget) && GetParent(widget) == around);
    CHECK(nva_win32_sizes(widget, -1, &least, &height, &natural, NULL) == NVA_OK);
    CHECK(least == 0 && height == 0 && natural == 0);
    around_end(around);
    CHECK(!IsWindow(widget));
    natural = -1;
    CHECK(nva_win32_sizes(NULL, 10, NULL, NULL, &natural, NULL) == NVA_OK && natural == 0);
}

int main(void)
{
    WNDCLASSW class = {0};
    class.lpfnWndProc = procedure;
    class.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    class.lpszClassName = L"Around";
    CHECK(RegisterClassW(&class));
    the_program_keeps_its_awareness();
    test_embedded();
    the_program_asks_for_the_size();
    nobody_quits();
    return 0;
}
