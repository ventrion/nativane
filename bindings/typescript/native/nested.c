/* For the tests alone: has the platform run a loop of its own, as it does while a menu is
   open or the user drags the border of a window. What is compiled depends on the backend:
   NATIVANE_TEST_GTK, NATIVANE_TEST_WIN32 or NATIVANE_TEST_APPKIT. There is no such loop
   without a screen. */
#define NAPI_VERSION 9
#include "loop.h"

#include <stdint.h>

/* How long that loop runs at most, and how long until it begins, in ms. */
static double length;
#define UNTIL_THEN 20
static bool is_nested, is_to_end;

#if defined(NATIVANE_TEST_GTK)
#include <glib.h>

static gboolean look(gpointer loop)
{
    length -= 5;
    if (length > 0 && !is_to_end)
        return G_SOURCE_CONTINUE;
    g_main_loop_quit(loop);
    return G_SOURCE_REMOVE;
}

static gboolean nest(gpointer data)
{
    (void)data;
    GMainLoop *loop = g_main_loop_new(NULL, FALSE);
    g_timeout_add(5, look, loop);
    is_nested = true;
    g_main_loop_run(loop);
    is_nested = false;
    g_main_loop_unref(loop);
    return G_SOURCE_REMOVE;
}

static bool begin(void)
{
    g_timeout_add(UNTIL_THEN, nest, NULL);
    return true;
}
#elif defined(NATIVANE_TEST_WIN32)
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static void CALLBACK nest(HWND window, UINT message, UINT_PTR timer, DWORD time)
{
    (void)window;
    (void)message;
    (void)time;
    KillTimer(NULL, timer);
    ULONGLONG end = GetTickCount64() + (ULONGLONG)length;
    is_nested = true;
    while (GetTickCount64() < end && !is_to_end) {
        MSG next;
        MsgWaitForMultipleObjects(0, NULL, FALSE, 5, QS_ALLINPUT);
        while (PeekMessageW(&next, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&next);
            DispatchMessageW(&next);
        }
    }
    is_nested = false;
}

static bool begin(void)
{
    return SetTimer(NULL, 0, UNTIL_THEN, nest) != 0;
}
#elif defined(NATIVANE_TEST_APPKIT)
#include <CoreFoundation/CoreFoundation.h>

static void nest(CFRunLoopTimerRef timer, void *data)
{
    (void)timer;
    (void)data;
    CFAbsoluteTime end = CFAbsoluteTimeGetCurrent() + length / 1000;
    is_nested = true;
    while (CFAbsoluteTimeGetCurrent() < end && !is_to_end)
        CFRunLoopRunInMode(CFSTR("NSEventTrackingRunLoopMode"), 0.05, false);
    is_nested = false;
}

static bool begin(void)
{
    CFRunLoopTimerRef timer = CFRunLoopTimerCreate(NULL,
            CFAbsoluteTimeGetCurrent() + UNTIL_THEN / 1000.0, 0, 0, 0, nest, NULL);
    CFRunLoopAddTimer(CFRunLoopGetMain(), timer, kCFRunLoopCommonModes);
    CFRelease(timer);
    return true;
}
#else
static bool begin(void)
{
    return false;
}
#endif

/* testNested(ms): false if there is no platform. */
napi_value nativane_test_nested(napi_env env, napi_callback_info info)
{
    size_t count = 1;
    napi_value argument, result;
    if (napi_get_cb_info(env, info, &count, &argument, NULL, NULL) != napi_ok || count != 1
            || napi_get_value_double(env, argument, &length) != napi_ok)
        return NULL;
    is_to_end = false;
    return napi_get_boolean(env, begin(), &result) == napi_ok ? result : NULL;
}

/* testIsNested(): whether that loop is under way. */
napi_value nativane_test_is_nested(napi_env env, napi_callback_info info)
{
    (void)info;
    napi_value result;
    return napi_get_boolean(env, is_nested, &result) == napi_ok ? result : NULL;
}

/* testEndNested(): ends it now. */
napi_value nativane_test_end_nested(napi_env env, napi_callback_info info)
{
    (void)env;
    (void)info;
    is_to_end = true;
    return NULL;
}
