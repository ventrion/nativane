/* An application from its start to its end: a window with controls, an event,
   errors on the way, and the callbacks that are released. */

#include <math.h>
#include <pthread.h>

#include "support.h"

struct counter {
    nva_app app;
    nva_node window, button, reset;
    int clicks, errors, released;
    nva_status last;
};

static void released(void *user_data)
{
    ((struct counter *)user_data)->released++;
}

static void click(void *user_data, nva_node node)
{
    struct counter *counter = user_data;
    char text[32];
    CHECK(node == counter->button);
    snprintf(text, sizeof text, "%d clicks", ++counter->clicks);
    CHECK(nva_button_set_text(node, text, strlen(text)) == NVA_OK);
}

static void failed(void *user_data, nva_status status, nva_bool is_returned)
{
    struct counter *counter = user_data;
    CHECK(is_returned);
    counter->errors++;
    counter->last = status;
}

static void finish(void *user_data)
{
    struct counter *counter = user_data;
    CHECK(counter->clicks == 1);
    CHECK_TEXT(nva_test_property(counter->button, "text"), "String(\"1 clicks\")");

    /* What fails now goes to the handler, and the application runs on. */
    CHECK(counter->errors == 0);
    CHECK_REFUSED(nva_button_set_width(counter->button, -8), NVA_ERROR_VALUE);
    CHECK(counter->errors == 1 && counter->last == NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_app_run(counter->app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_destroy(counter->app), NVA_ERROR_STATE);

    /* A node takes its handlers along. */
    CHECK(counter->released == 0);
    CHECK(nva_node_destroy(counter->reset) == NVA_OK);
    CHECK(counter->released == 1);
    CHECK_REFUSED(nva_button_set_text(counter->reset, "", 0), NVA_ERROR_HANDLE);
    CHECK(nva_node_close(counter->window) == NVA_OK);
}

static void act(void *user_data)
{
    struct counter *counter = user_data;
    CHECK(nva_test_perform(counter->button, "click") == NVA_OK);
    CHECK(nva_app_post(counter->app, finish, counter, NULL) == NVA_OK);
}

/* In a turn of its own, after the one that shows the interface. */
static void start(void *user_data)
{
    struct counter *counter = user_data;
    CHECK(nva_app_post(counter->app, act, counter, NULL) == NVA_OK);
}

static void runs_until_the_window_is_closed(void)
{
    struct counter counter = {0};
    nva_app app = counter.app = test_app();
    nva_node window = counter.window = nva_window_new(app);
    nva_node column = nva_column_new(app);
    nva_node button = counter.button = nva_button_new(app);
    counter.reset = nva_button_new(app);

    CHECK(nva_window_set_title(window, "Counter", NVA_STRLEN) == NVA_OK);
    CHECK(nva_window_set_width(window, 320) == NVA_OK);
    CHECK(nva_column_set_gap(column, 8) == NVA_OK);
    CHECK(nva_column_set_padding(column, 1, 2, 3, 4) == NVA_OK);
    CHECK(nva_column_set_align(column, NVA_ALIGN_CENTER) == NVA_OK);
    CHECK(nva_column_set_justify(column, NVA_JUSTIFY_END) == NVA_OK);
    CHECK(nva_button_set_text(button, "Clicks and more", 6) == NVA_OK);
    CHECK(nva_button_set_enabled(counter.reset, 0) == NVA_OK);
    CHECK(nva_button_set_width(button, 120) == NVA_OK);
    CHECK(nva_button_set_width(counter.reset, NVA_AUTO) == NVA_OK);
    CHECK(nva_button_on_click(button, click, &counter, released) == NVA_OK);
    CHECK(nva_button_on_click(counter.reset, click, &counter, released) == NVA_OK);
    CHECK(nva_node_append(column, button) == NVA_OK);
    CHECK(nva_node_append(column, counter.reset) == NVA_OK);
    CHECK(nva_node_append(window, column) == NVA_OK);
    CHECK(nva_app_on_error(app, failed, &counter, released) == NVA_OK);

    CHECK_TEXT(nva_test_property(window, "title"), "String(\"Counter\")");
    CHECK_TEXT(nva_test_property(column, "padding"),
               "Insets(Insets { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 })");
    CHECK_TEXT(nva_test_property(column, "align"), "Enum(Align(Center))");
    CHECK_TEXT(nva_test_property(column, "justify"), "Enum(Justify(End))");
    CHECK_TEXT(nva_test_property(button, "text"), "String(\"Clicks\")");
    CHECK_TEXT(nva_test_property(button, "width"), "Length(Length(Some(120.0)))");
    CHECK_TEXT(nva_test_property(counter.reset, "width"), "Length(Length(None))");
    CHECK_TEXT(nva_test_property(counter.reset, "enabled"), "Bool(false)");

    CHECK(nva_app_post(app, start, &counter, NULL) == NVA_OK);
    CHECK(nva_app_run(app) == NVA_OK);
    CHECK(counter.clicks == 1);
    CHECK(counter.released == 3);
    CHECK_REFUSED(nva_button_set_text(button, "", 0), NVA_ERROR_ENDED);
}

static void nothing(void *user_data, nva_node node)
{
    (void)node;
    ((struct data *)user_data)->counts->calls++;
}

static void nothing_posted(void *user_data)
{
    ((struct data *)user_data)->counts->calls++;
}

static void a_wrong_call_changes_nothing_and_prevents_the_start(void)
{
    struct counts counts = {0, 0};
    nva_app app = test_app(), other = test_app();
    nva_node window = nva_window_new(app), column = nva_column_new(app);
    nva_node button = nva_button_new(app);
    char utf16[] = {'\xff', '\xfe', 'a'};

    CHECK_REFUSED(nva_column_set_gap(column, NAN), NVA_ERROR_VALUE);
    CHECK_TEXT(nva_last_error_message(), "property \"gap\" takes finite numbers, not NaN");
    CHECK_TEXT(nva_last_error_function(), "nva_column_set_gap");
    CHECK_REFUSED(nva_column_set_padding(column, 0, INFINITY, 0, 0), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_column_set_align(column, 0), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_column_set_align(column, NVA_JUSTIFY_END), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_button_set_text(button, NULL, 1), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_button_set_text(button, NULL, NVA_STRLEN), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_button_set_text(button, utf16, sizeof utf16), NVA_ERROR_VALUE);
    CHECK(nva_button_set_text(button, NULL, 0) == NVA_OK);
    CHECK_REFUSED(nva_button_set_text(column, "", 0), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_button_set_text(app, "", 0), NVA_ERROR_HANDLE);
    CHECK_REFUSED(nva_button_set_text(UINT64_MAX, "", 0), NVA_ERROR_HANDLE);
    CHECK_REFUSED(nva_node_append(window, nva_button_new(other)), NVA_ERROR_OTHER_APPLICATION);
    CHECK_REFUSED(nva_node_append(button, column), NVA_ERROR_TREE);
    CHECK(nva_button_new(button) == 0 && nva_last_error() == NVA_ERROR_HANDLE);
    CHECK_REFUSED(nva_app_has(app, 99), NVA_ERROR_VALUE);

    /* With 0 the message stays that of the cause. */
    CHECK_REFUSED(nva_column_set_gap(column, -8), NVA_ERROR_VALUE);
    CHECK(nva_button_set_text(0, "", 0) == NVA_ERROR_HANDLE);
    CHECK(nva_last_error() == NVA_ERROR_VALUE);

    /* A refused callback is released before the call returns. */
    CHECK_REFUSED(nva_button_on_click(column, nothing, data_new(&counts), data_release),
                  NVA_ERROR_KIND);
    CHECK(counts.releases == 1);
    /* So is one that is replaced, or taken away. */
    CHECK(nva_button_on_click(button, nothing, data_new(&counts), data_release) == NVA_OK);
    CHECK(nva_button_on_click(button, nothing, data_new(&counts), data_release) == NVA_OK);
    CHECK(counts.releases == 2);
    CHECK(nva_button_on_click(button, NULL, NULL, NULL) == NVA_OK);
    CHECK(counts.releases == 3);

    /* A failed start releases the rest, also what was posted. */
    CHECK(nva_button_on_click(button, nothing, data_new(&counts), data_release) == NVA_OK);
    CHECK(nva_app_post(app, nothing_posted, data_new(&counts), data_release) == NVA_OK);
    CHECK_REFUSED(nva_app_run(app), NVA_ERROR_INTERFACE);
    CHECK(strstr(nva_last_error_message(), "nva_column_set_gap: property \"gap\"") != NULL);
    CHECK(counts.releases == 5 && counts.calls == 0);
    CHECK_REFUSED(nva_app_run(app), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_app_post(app, nothing_posted, data_new(&counts), data_release),
                  NVA_ERROR_ENDED);
    CHECK(counts.releases == 6 && counts.calls == 0);
    CHECK(nva_app_destroy(other) == NVA_OK);
}

static void the_header_and_the_library_have_to_fit(void)
{
    CHECK(nva_abi_version() == NVA_ABI_VERSION);
    CHECK(nva_app_new(NVA_ABI_VERSION + 1, "org.example.Test", NVA_STRLEN) == 0);
    CHECK(nva_last_error() == NVA_ERROR_VERSION);
    /* What follows from that ends with the message of the cause. */
    CHECK(nva_app_run(0) == NVA_ERROR_HANDLE);
    CHECK(strstr(nva_last_error_message(), "built for version") != NULL);
    CHECK(nva_app_new(NVA_ABI_VERSION, "Test", NVA_STRLEN) == 0);
    CHECK(nva_last_error() == NVA_ERROR_VALUE);

    nva_app app = test_app();
    CHECK_REFUSED(nva_app_run(app), NVA_ERROR_INTERFACE);
}

struct work {
    struct counts *counts;
    nva_app app;
    nva_node window, label;
};

static void close_window(void *user_data)
{
    struct work *work = user_data;
    work->counts->calls++;
    CHECK(nva_node_close(work->window) == NVA_OK);
}

static void *on_another_thread(void *user_data)
{
    struct work *work = user_data;
    CHECK(nva_last_error() == NVA_OK);
    CHECK_REFUSED(nva_label_set_text(work->label, "", 0), NVA_ERROR_THREAD);
    CHECK_REFUSED(nva_app_run(work->app), NVA_ERROR_THREAD);
    CHECK(nva_window_new(work->app) == 0);
    CHECK(nva_app_post(work->app, close_window, work, NULL) == NVA_OK);
    return NULL;
}

static void another_thread_only_posts(void)
{
    struct counts counts = {0, 0};
    struct work work = {&counts, test_app(), 0, 0};
    pthread_t thread;
    work.window = nva_window_new(work.app);
    work.label = nva_label_new(work.app);
    CHECK(nva_node_append(work.window, work.label) == NVA_OK);
    CHECK(pthread_create(&thread, NULL, on_another_thread, &work) == 0);
    CHECK(nva_app_run(work.app) == NVA_OK);
    CHECK(pthread_join(thread, NULL) == 0);
    CHECK(counts.calls == 1);
}

int main(void)
{
    the_header_and_the_library_have_to_fit();
    a_wrong_call_changes_nothing_and_prevents_the_start();
    runs_until_the_window_is_closed();
    another_thread_only_posts();
    return 0;
}
