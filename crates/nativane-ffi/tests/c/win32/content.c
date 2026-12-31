/* Windows of the program in a NativeHost: whose they are and when, what is refused,
   and what the procedure of such a window may call. */

/* All of it, with macros such as `min`, `near` and `small`, which the headers of
   Nativane have to bear. */
#include <windows.h>

#include <commctrl.h>
#include <math.h>
#include <olectl.h>

#include "nativane_win32.h"

#include "../every.h"
#include "../support.h"

static struct {
    nva_app app;
    nva_node window, column, host, other, label;
    nva_signal source;
    int number, refused, clicks;
    HWND button;
} at;

static void start(void)
{
    memset(&at, 0, sizeof at);
    at.app = test_app();
    at.window = nva_window_new(at.app);
    at.column = nva_column_new(at.app);
    at.host = nva_native_host_new(at.app);
    at.other = nva_native_host_new(at.app);
    at.label = nva_label_new(at.app);
    CHECK(nva_node_append(at.window, at.column) == NVA_OK);
    CHECK(nva_node_append(at.column, at.host) == NVA_OK);
    CHECK(nva_node_append(at.column, at.other) == NVA_OK);
    CHECK(nva_node_append(at.column, at.label) == NVA_OK);
}

static HWND control(const char *class_name, const char *text)
{
    HWND made = nva_win32_control(at.app, class_name, NVA_STRLEN, text, NVA_STRLEN, WS_TABSTOP,
                                  120, 40);
    CHECK(made != NULL);
    return made;
}

static nva_status put(nva_node host, HWND window)
{
    return nva_win32_native_host_set_content(host, window);
}

/* Whether it is as nva_win32_control has made it: a child of HWND_MESSAGE. */
static int is_free(HWND window)
{
    HWND child = NULL;
    while ((child = FindWindowExW(HWND_MESSAGE, child, NULL, NULL)) != NULL)
        if (child == window)
            return !IsWindowVisible(window);
    return 0;
}

/* The first step runs in the turn that shows the window, so nothing is there yet. */
static void nothing(void)
{
}

/* ---- Whose they are ---- */

static HWND first, second, third;

static void they_are_in(void)
{
    CHECK(IsWindowVisible(first) && IsWindowVisible(second));
    CHECK(GetParent(first) != GetParent(second));
    /* The one that is there may be given again. */
    CHECK(put(at.host, first) == NVA_OK && IsWindowVisible(first));
    third = control("Static", "Third");
    CHECK(put(at.host, third) == NVA_OK);
    CHECK(is_free(first) && IsWindowVisible(third));
    CHECK(nva_win32_native_host_remove_content(at.host) == NVA_OK && is_free(third));
    CHECK(nva_win32_native_host_remove_content(at.host) == NVA_OK);
    CHECK(put(at.host, first) == NVA_OK && IsWindowVisible(first));
    /* It goes out of the node, not with it. */
    CHECK(nva_node_destroy(at.host) == NVA_OK);
    CHECK(DestroyWindow(third));
}

static void one_was_let_go(void)
{
    CHECK(is_free(first) && IsWindowVisible(second));
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void a_window_belongs_to_the_program(void)
{
    start();
    first = control("Static", "First");
    second = control("Edit", "Second \xc3\xa9");
    wchar_t text[16];
    CHECK(GetWindowTextW(second, text, 16) == 8 && wcscmp(text, L"Second \x00e9") == 0);
    CHECK(is_free(first) && is_free(second));
    CHECK(put(at.host, first) == NVA_OK && put(at.other, second) == NVA_OK);
    RUN_STEPS(at.app, nothing, they_are_in, one_was_let_go);
    CHECK(is_free(first) && is_free(second));
    CHECK(DestroyWindow(first) && DestroyWindow(second));

    /* An application that never ran. */
    start();
    first = control("Static", "First");
    CHECK(put(at.host, first) == NVA_OK);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
    CHECK(is_free(first) && DestroyWindow(first));
}

/* ---- What is refused ---- */

static void count_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    CHECK(status != NVA_OK && is_returned);
    at.refused++;
}

static HWND make(const char *class_name, double width, double height)
{
    return nva_win32_control(at.app, class_name, NVA_STRLEN, NULL, 0, 0, width, height);
}

static void what_cannot_be_hosted_is_refused(void)
{
    start();
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    HWND window = control("Static", "");
    nva_node stale = nva_native_host_new(at.app);
    CHECK(nva_node_destroy(stale) == NVA_OK);
    CHECK_REFUSED(put(at.label, window), NVA_ERROR_KIND);
    CHECK_REFUSED(put(stale, window), NVA_ERROR_HANDLE);
    CHECK_REFUSED(put(at.app, window), NVA_ERROR_HANDLE);
    CHECK_REFUSED(put(at.host, NULL), NVA_ERROR_VALUE);
    CHECK_TEXT(nva_last_error_message(), "the window is NULL");
    CHECK_REFUSED(nva_win32_native_host_remove_content(at.label), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_win32_native_host_remove_content(stale), NVA_ERROR_HANDLE);

    /* A number that is no window, one with a frame, one that has a parent. */
    CHECK_REFUSED(put(at.host, (HWND)(intptr_t)3), NVA_ERROR_VALUE);
    HWND own = CreateWindowExW(0, L"Static", L"", WS_OVERLAPPED, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    CHECK_REFUSED(put(at.host, own), NVA_ERROR_VALUE);
    CHECK(SetParent(window, own) != NULL);
    CHECK_REFUSED(put(at.host, window), NVA_ERROR_VALUE);
    CHECK(GetAncestor(window, GA_PARENT) == own);
    CHECK(DestroyWindow(own) && !IsWindow(window));
    CHECK_REFUSED(put(at.host, window), NVA_ERROR_VALUE);
    CHECK(at.refused == 10);

    /* No such class, and sizes that are none. */
    CHECK(make("NoSuchClass", 10, 10) == NULL && nva_last_error() == NVA_ERROR_VALUE);
    CHECK(strstr(nva_last_error_message(), "NoSuchClass") != NULL);
    CHECK(make("Static", NAN, 10) == NULL && nva_last_error() == NVA_ERROR_VALUE);
    CHECK(make("Static", 10, -1) == NULL && nva_last_error() == NVA_ERROR_VALUE);
    CHECK(make(NULL, 10, 10) == NULL && nva_last_error() == NVA_ERROR_VALUE);
    CHECK(at.refused == 14);

    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERFACE);
    CHECK(make("Static", 10, 10) == NULL && nva_last_error() == NVA_ERROR_ENDED);
}

/* ---- Another thread ---- */

struct foreign {
    HANDLE made, done;
    HWND window;
};

/* A window as content has to be, but of a thread that stays until it is done. */
static DWORD WINAPI keep_a_window(void *user_data)
{
    struct foreign *foreign = user_data;
    foreign->window = CreateWindowExW(0, L"Static", L"", WS_CHILD, 0, 0, 10, 10, HWND_MESSAGE,
                                      NULL, NULL, NULL);
    SetEvent(foreign->made);
    CHECK(WaitForSingleObject(foreign->done, 20000) == WAIT_OBJECT_0);
    CHECK(DestroyWindow(foreign->window));
    return 0;
}

static void a_window_of_another_thread_is_refused(void)
{
    start();
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    struct foreign foreign = {CreateEventW(NULL, TRUE, FALSE, NULL),
                              CreateEventW(NULL, TRUE, FALSE, NULL), NULL};
    CHECK(foreign.made != NULL && foreign.done != NULL);
    HANDLE thread = CreateThread(NULL, 0, keep_a_window, &foreign, 0, NULL);
    CHECK(thread != NULL && WaitForSingleObject(foreign.made, 20000) == WAIT_OBJECT_0);
    CHECK(foreign.window != NULL);
    CHECK_REFUSED(put(at.host, foreign.window), NVA_ERROR_VALUE);
    CHECK(at.refused == 1 && is_free(foreign.window));
    CHECK(SetEvent(foreign.done) && WaitForSingleObject(thread, 20000) == WAIT_OBJECT_0);
    CHECK(CloseHandle(thread) && CloseHandle(foreign.made) && CloseHandle(foreign.done));
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

/* Every function of nativane_win32.h, as misuse.c calls those of nativane.h. */
static DWORD WINAPI call_every_function(void *user_data)
{
    HWND window = user_data;
    CHECK(make("Static", 10, 10) == NULL && nva_last_error() == NVA_ERROR_THREAD);
    CHECK_REFUSED(put(at.host, window), NVA_ERROR_THREAD);
    CHECK_REFUSED(nva_win32_native_host_remove_content(at.host), NVA_ERROR_THREAD);
    return 0;
}

static HWND hosted;

/* While it runs, as the window is in the host only then. */
static void another_thread_calls(void)
{
    HANDLE thread = CreateThread(NULL, 0, call_every_function, hosted, 0, NULL);
    CHECK(thread != NULL && WaitForSingleObject(thread, 20000) == WAIT_OBJECT_0);
    CHECK(CloseHandle(thread));
    /* Nobody is told, and the host keeps its window. */
    CHECK(at.refused == 0 && IsWindowVisible(hosted));
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void calls_from_another_thread_are_refused(void)
{
    start();
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    hosted = control("Static", "");
    CHECK(put(at.host, hosted) == NVA_OK);
    RUN_STEPS(at.app, nothing, another_thread_calls);
    CHECK(is_free(hosted) && DestroyWindow(hosted));
}

/* ---- Classes of the program ---- */

static void a_class_of_the_program_is_found(void)
{
    /* With the module of the program, not that of the library, and not global. */
    WNDCLASSEXW of = {.cbSize = sizeof of,
                      .lpfnWndProc = DefWindowProcW,
                      .hInstance = GetModuleHandleW(NULL),
                      .lpszClassName = L"MyCanvas"};
    CHECK(RegisterClassExW(&of) != 0);
    start();
    HWND window = control("MyCanvas", "");
    CHECK(put(at.host, window) == NVA_OK);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
    CHECK(DestroyWindow(window) && UnregisterClassW(of.lpszClassName, of.hInstance));
}

/* ---- What the procedure of a window may call ---- */

static void pass_number(void *user_data, nva_value out)
{
    char text[16];
    (void)user_data;
    snprintf(text, sizeof text, "%d", at.number);
    CHECK(nva_value_set_string(out, text, NVA_STRLEN) == NVA_OK);
}

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM word, LPARAM more, UINT_PTR id,
                                  DWORD_PTR data)
{
    (void)id;
    (void)data;
    /* What a button tells its parent comes back to it. */
    if (message == OCM__BASE + WM_COMMAND && HIWORD(word) == BN_CLICKED) {
        at.clicks++;
        CHECK(nva_source_changed(at.source) == NVA_OK);
        at.number++;
        CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_STATE);
        CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_STATE);
        /* There is no callback that this could be about. */
        CHECK_REFUSED(nva_callback_fail("", 0), NVA_ERROR_STATE);
        /* It is in its own procedure. */
        CHECK(nva_win32_native_host_remove_content(at.host) == NVA_OK);
        CHECK(put(at.other, window) == NVA_OK);
    }
    return DefSubclassProc(window, message, word, more);
}

static void click_the_button(void)
{
    /* When this callback has returned, so that the click comes from the loop. */
    CHECK(PostMessageW(at.button, BM_CLICK, 0, 0));
}

static void the_label_follows(void)
{
    CHECK(at.clicks == 1);
    CHECK_TEXT(nva_test_property(at.label, "text"), "String(\"1\")");
    CHECK(IsWindowVisible(at.button));
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void a_procedure_changes_the_interface(void)
{
    start();
    /* For the calls that are refused. */
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    at.source = nva_source_new(at.app);
    CHECK(nva_label_bind_text(at.label, &at.source, 1, pass_number, NULL, NULL) == NVA_OK);
    at.button = control("Button", "Mine");
    CHECK(SetWindowSubclass(at.button, procedure, 1, 0));
    CHECK(put(at.host, at.button) == NVA_OK);
    RUN_STEPS(at.app, nothing, click_the_button, nothing, the_label_follows);
    CHECK(DestroyWindow(at.button));
}

static void the_library_stays_loaded(void)
{
    /* The windows of the next application would run code that is gone. */
    HMODULE library = NULL;
    CHECK(GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                                 GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                             (LPCWSTR)(void *)nva_app_new, &library));
    for (int i = 0; i < 100; i++)
        FreeLibrary(library);
    CHECK(nva_abi_version() == NVA_ABI_VERSION);
}

static void no_function_is_left_out(void)
{
    static const char *const tested[] = {
        "nva_win32_control",
        "nva_win32_native_host_set_content",
        "nva_win32_native_host_remove_content",
        /* In embedded.c. */
        "nva_win32_window_widget",
        "nva_win32_sizes",
    };
#define WIN32_FUNCTION(name)                                           \
    do {                                                               \
        int found = 0;                                                 \
        for (size_t i = 0; i < sizeof tested / sizeof *tested; i++)    \
            found |= strcmp(tested[i], #name) == 0;                    \
        CHECK(found && "a test for " #name);                           \
    } while (0);
    EVERY_WIN32_FUNCTION(WIN32_FUNCTION)
#undef WIN32_FUNCTION
}

int main(void)
{
    no_function_is_left_out();
    a_window_belongs_to_the_program();
    what_cannot_be_hosted_is_refused();
    a_window_of_another_thread_is_refused();
    calls_from_another_thread_are_refused();
    a_class_of_the_program_is_found();
    a_procedure_changes_the_interface();
    the_library_stays_loaded();
    return 0;
}
