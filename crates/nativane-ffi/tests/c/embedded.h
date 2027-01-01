/* What holds for an embedded Window on every platform. A file for one platform
   defines the following before it includes this one, and calls `test_embedded`.

   - WIDGET, a pointer: the widget of a Window, and `widget_of(window)` for it.
   - AROUND, a window of the program: `around_new`, `around_put` for a widget, and
     `around_end`, which destroys it.
   - `pass`, which has the loop of the program do what waits, and waits a moment. */
#ifndef NATIVANE_TEST_EMBEDDED_H
#define NATIVANE_TEST_EMBEDDED_H

#include <pthread.h>
#include <time.h>

#include "inspecting.h"

/* Runs the loop of the program until this holds. */
#define LOOP_UNTIL(condition)                   \
    do {                                        \
        time_t since = time(NULL);              \
        while (!(condition)) {                  \
            CHECK(time(NULL) - since < 20);     \
            pass();                             \
        }                                       \
    } while (0)

struct page {
    nva_app app;
    nva_node window, button;
    int clicks, closed, tasks;
    /* Its handler for errors is released last. */
    int ended;
    /* Nothing of it is to run any more. */
    int is_left;
    /* What a click does. */
    void (*act)(struct page *page);
};

static void page_error(void *user_data, nva_status status, nva_bool is_returned)
{
    CHECK(!((struct page *)user_data)->is_left);
    (void)status;
    CHECK(is_returned);
}

static void page_ended(void *user_data)
{
    CHECK(!((struct page *)user_data)->is_left);
    ((struct page *)user_data)->ended++;
}

static void page_closed(void *user_data, nva_node window)
{
    struct page *page = user_data;
    CHECK(!page->is_left);
    CHECK(window == page->window);
    CHECK(!page->ended);
    page->closed++;
}

static void page_clicked(void *user_data, nva_node button)
{
    struct page *page = user_data;
    CHECK(button == page->button);
    page->clicks++;
    if (page->act != NULL)
        page->act(page);
}

static void page_task(void *user_data)
{
    ((struct page *)user_data)->tasks++;
}

/* A page with one button, in its first state. */
static void page_new(struct page *page)
{
    *page = (struct page){0};
    page->app = nva_app_new_within(NVA_ABI_VERSION, "org.example.Page", NVA_STRLEN);
    CHECK(page->app != 0);
    CHECK(nva_app_on_error(page->app, page_error, page, page_ended) == NVA_OK);
    page->window = nva_window_new(page->app);
    page->button = nva_button_new(page->app);
    CHECK(nva_button_set_text(page->button, "Save", NVA_STRLEN) == NVA_OK);
    CHECK(nva_button_on_click(page->button, page_clicked, page, NULL) == NVA_OK);
    CHECK(nva_window_on_closed(page->window, page_closed, page, NULL) == NVA_OK);
    CHECK(nva_node_append(page->window, page->button) == NVA_OK);
}

/* The same, shown in a window of the program. */
static AROUND page_shown(struct page *page)
{
    page_new(page);
    WIDGET widget = widget_of(page->window);
    CHECK(widget != NULL);
    CHECK(nva_app_start(page->app) == NVA_OK);
    AROUND around = around_new();
    around_put(around, widget);
    return around;
}

/* The click comes once the page is on the screen. */
static void page_click(struct page *page)
{
    int before = page->clicks;
    LOOP_UNTIL(page->clicks > before || nva_test_perform(page->button, "click") == NVA_OK);
    LOOP_UNTIL(page->clicks > before);
}

static void page_is_over(struct page *page, int closed)
{
    CHECK(page->ended == 1);
    CHECK(page->closed == closed);
    CHECK_REFUSED(nva_app_quit_now(page->app), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_app_destroy(page->app), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_app_start(page->app), NVA_ERROR_ENDED);
    CHECK(widget_of(page->window) == NULL);
    CHECK(nva_last_error() == NVA_ERROR_ENDED);
}

/* The loop of the program runs the turns, and the end of its window is that of the
   page. */
static void the_window_around_ends_first(void)
{
    struct page page;
    AROUND around = page_shown(&page);
    page_click(&page);
    CHECK(nva_app_post(page.app, page_task, &page, NULL) == NVA_OK);
    LOOP_UNTIL(page.tasks == 1);
    CHECK(!page.closed && !page.ended);
    around_end(around);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
}

/* The widget may be in its place before the start, and is the same each time. */
static void the_widget_is_the_same_each_time(void)
{
    struct page page;
    page_new(&page);
    AROUND around = around_new();
    WIDGET widget = widget_of(page.window);
    CHECK(widget != NULL && widget_of(page.window) == widget);
    around_put(around, widget);
    CHECK(nva_app_start(page.app) == NVA_OK);
    CHECK(widget_of(page.window) == widget);
    page_click(&page);
    CHECK(widget_of(page.window) == widget);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    page_is_over(&page, 1);
    around_end(around);
}

/* One that nobody has put anywhere waits for that, and does not outlive the page. */
static void a_widget_may_go_nowhere(void)
{
    struct page page;
    page_new(&page);
    CHECK(widget_of(page.window) != NULL);
    CHECK(nva_app_start(page.app) == NVA_OK);
    CHECK(nva_app_post(page.app, page_task, &page, NULL) == NVA_OK);
    LOOP_UNTIL(page.tasks == 1);
    CHECK(!page.closed && widget_of(page.window) != NULL);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    page_is_over(&page, 1);
    pass();

    /* Without a start there is no handler for the end. */
    page_new(&page);
    CHECK(widget_of(page.window) != NULL);
    CHECK(nva_app_destroy(page.app) == NVA_OK);
    page_is_over(&page, 0);
    pass();
}

static void the_application_ends_first(void)
{
    struct page page;
    AROUND around = page_shown(&page);
    page_click(&page);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    page_is_over(&page, 1);
    pass();
    around_end(around);
    pass();
    CHECK(page.closed == 1 && page.ended == 1);

    /* From another thread or a callback the loop does it. */
    around = page_shown(&page);
    CHECK(nva_app_quit(page.app) == NVA_OK);
    CHECK(!page.ended);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
    around_end(around);

    /* No handler runs. */
    around = page_shown(&page);
    page_click(&page);
    CHECK(nva_app_destroy(page.app) == NVA_OK);
    page_is_over(&page, 0);
    pass();
    around_end(around);
    pass();
    CHECK(page.closed == 0 && page.ended == 1);
}

/* The window has gone, and no turn has come since. */
static void both_end_before_a_turn(void)
{
    struct page page;
    around_end(page_shown(&page));
    CHECK(widget_of(page.window) == NULL);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    page_is_over(&page, 1);

    around_end(page_shown(&page));
    CHECK(nva_app_destroy(page.app) == NVA_OK);
    page_is_over(&page, 0);
    pass();
    CHECK(page.closed == 0 && page.ended == 1);
}

static void quit_twice(struct page *page)
{
    CHECK_REFUSED(nva_app_destroy(page->app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_start(page->app), NVA_ERROR_STATE);
    CHECK(nva_app_quit_now(page->app) == NVA_OK);
    CHECK(nva_app_quit_now(page->app) == NVA_OK);
    /* Not while this runs. */
    CHECK(!page->closed && !page->ended);
    CHECK(nva_button_set_text(page->button, "Saved", NVA_STRLEN) == NVA_OK);
}

static void a_handler_quits(void)
{
    struct page page;
    AROUND around = page_shown(&page);
    page.act = quit_twice;
    page_click(&page);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
    around_end(around);
}

static void each_is_started_once_and_in_its_way(void)
{
    struct page page;
    AROUND around = page_shown(&page);
    CHECK_REFUSED(nva_app_start(page.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_run(page.app), NVA_ERROR_STATE);
    page_click(&page);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    around_end(around);

    page_new(&page);
    CHECK_REFUSED(nva_app_run(page.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_quit_now(page.app), NVA_ERROR_STATE);
    CHECK(!page.ended);
    CHECK(nva_app_destroy(page.app) == NVA_OK);
    page_is_over(&page, 0);

    nva_app app = nva_app_new(NVA_ABI_VERSION, "org.example.Page", NVA_STRLEN);
    CHECK(nva_window_new(app) != 0);
    CHECK_REFUSED(nva_app_start(app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_quit_now(app), NVA_ERROR_STATE);
    CHECK(nva_app_destroy(app) == NVA_OK);
}

static void an_interface_that_failed_is_not_started(void)
{
    struct page page;
    page_new(&page);
    AROUND around = around_new();
    around_put(around, widget_of(page.window));
    CHECK_REFUSED(nva_label_set_text(page.button, "", 0), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_app_start(page.app), NVA_ERROR_INTERFACE);
    page_is_over(&page, 0);
    pass();
    around_end(around);
    pass();
    CHECK(page.closed == 0);

    nva_app app = nva_app_new_within(NVA_ABI_VERSION, "org.example.Page", NVA_STRLEN);
    CHECK_REFUSED(nva_app_start(app), NVA_ERROR_INTERFACE);
    CHECK_REFUSED(nva_app_destroy(app), NVA_ERROR_ENDED);
    CHECK(nva_app_new_within(NVA_ABI_VERSION, "Page", NVA_STRLEN) == 0);
    CHECK(nva_last_error() == NVA_ERROR_VALUE);
    CHECK(nva_app_new_within(NVA_ABI_VERSION - 1, "org.example.Page", NVA_STRLEN) == 0);
    CHECK(nva_last_error() == NVA_ERROR_VERSION);
}

/* One that the library shows itself has no widget, nor has anything but a Window. */
static void a_widget_that_comes_too_late(void)
{
    struct page page;
    page_new(&page);
    CHECK(widget_of(page.button) == NULL);
    CHECK(nva_last_error() == NVA_ERROR_VALUE);
    CHECK(nva_app_destroy(page.app) == NVA_OK);

    page_new(&page);
    CHECK(nva_app_start(page.app) == NVA_OK);
    CHECK(widget_of(page.window) == NULL);
    CHECK(nva_last_error() == NVA_ERROR_VALUE);
    page_click(&page);
    nva_node later = nva_window_new(page.app);
    CHECK(nva_node_append(later, nva_button_new(page.app)) == NVA_OK);
    AROUND around = around_new();
    around_put(around, widget_of(later));
    /* The page goes on with the Window that is left. */
    CHECK(nva_node_close(page.window) == NVA_OK);
    LOOP_UNTIL(page.closed == 1);
    CHECK(widget_of(page.window) == NULL);
    CHECK(nva_last_error() == NVA_ERROR_HANDLE);
    CHECK(widget_of(later) != NULL && !page.ended);
    around_end(around);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
}

static void *from_another_thread(void *user_data)
{
    struct page *page = user_data;
    CHECK_REFUSED(nva_app_start(page->app), NVA_ERROR_THREAD);
    CHECK_REFUSED(nva_app_quit_now(page->app), NVA_ERROR_THREAD);
    CHECK_REFUSED(nva_app_destroy(page->app), NVA_ERROR_THREAD);
    CHECK(widget_of(page->window) == NULL);
    CHECK(nva_last_error() == NVA_ERROR_THREAD);
    CHECK(nva_app_post(page->app, page_task, page, NULL) == NVA_OK);
    return NULL;
}

static void *quit_from_another_thread(void *user_data)
{
    CHECK(nva_app_quit(((struct page *)user_data)->app) == NVA_OK);
    return NULL;
}

static void another_thread_calls(void)
{
    struct page page;
    pthread_t thread;
    AROUND around = page_shown(&page);
    CHECK(pthread_create(&thread, NULL, from_another_thread, &page) == 0);
    CHECK(pthread_join(thread, NULL) == 0);
    LOOP_UNTIL(page.tasks == 1);
    CHECK(pthread_create(&thread, NULL, quit_from_another_thread, &page) == 0);
    CHECK(pthread_join(thread, NULL) == 0);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
    around_end(around);
}

static struct page second;
static AROUND around_second;

static void open_the_second(struct page *page)
{
    (void)page;
    around_second = page_shown(&second);
}

static void quit_the_second(struct page *page)
{
    (void)page;
    CHECK(nva_app_quit_now(second.app) == NVA_OK);
    /* Only this one is in a turn. */
    CHECK(second.closed == 1 && second.ended == 1);
}

/* Each ends for itself, also one out of a handler of the other. */
static void two_applications(void)
{
    struct page page;
    AROUND around = page_shown(&page);
    page.act = open_the_second;
    page_click(&page);
    page_click(&second);
    page.act = quit_the_second;
    page_click(&page);
    page_is_over(&second, 1);
    around_end(around_second);

    page.act = open_the_second;
    page_click(&page);
    page_click(&second);
    around_end(around);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
    page_click(&second);
    around_end(around_second);
    LOOP_UNTIL(second.ended);
    page_is_over(&second, 1);
}

/* The loop of the program does not go on, and the process ends with the page. No
   handler runs, and nothing crashes. Call it last. */
static inline void nobody_quits(void)
{
    static struct page page;
    page_shown(&page);
    page_click(&page);
    page.is_left = 1;
}

static void quit_on_an_error(void *user_data, nva_status status, nva_bool is_returned)
{
    struct page *page = user_data;
    (void)status;
    (void)is_returned;
    CHECK(nva_app_quit_now(page->app) == NVA_OK);
    /* This function is one of the page: the end comes after it. */
    CHECK(!page->closed && !page->ended);
}

/* The handler for errors of a call that no turn and no other function is around. */
static void the_handler_for_errors_quits(void)
{
    struct page page;
    AROUND around = page_shown(&page);
    page_click(&page);
    CHECK(nva_app_on_error(page.app, quit_on_an_error, &page, page_ended) == NVA_OK);
    page.ended = 0; /* That of the handler before. */
    CHECK_REFUSED(nva_label_set_text(page.button, "", 0), NVA_ERROR_KIND);
    LOOP_UNTIL(page.ended);
    CHECK(page.closed == 1);
    around_end(around);
}

static int quits_in_parts;

static void parts_that_end(void *user_data, nva_value out)
{
    struct page *page = user_data;
    (void)out;
    CHECK_REFUSED(nva_app_destroy(page->app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_start(page->app), NVA_ERROR_STATE);
    page->clicks++;
    if (quits_in_parts) {
        CHECK(nva_app_quit_now(page->app) == NVA_OK);
        /* Not while this runs. */
        CHECK(!page->closed && !page->ended);
    }
}

static void *read_the_tree(void *user_data)
{
    static char answer[1 << 16];
    struct page *page = user_data;
    socket_type connection = connect_to_inspect();
    ask(connection, "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tree\"}\n", answer,
        sizeof answer);
    CHECK(strstr(answer, "\"kind\":\"NativeHost\"") != NULL);
    close_socket(connection);
    CHECK(nva_app_post(page->app, page_task, page, NULL) == NVA_OK);
    return NULL;
}

/* The application ends while this waits, so there may be no answer. */
static void *read_the_tree_of_one_that_ends(void *user_data)
{
    static const char request[] = "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tree\"}\n";
    char answer[512];
    socket_type connection = connect_to_inspect();
    (void)user_data;
    CHECK(send(connection, request, (send_size)strlen(request), 0) == (int)strlen(request));
    int count;
    do
        count = (int)recv(connection, answer, (send_size)sizeof answer, 0);
    while (count > 0 && memchr(answer, '\n', (size_t)count) == NULL);
    close_socket(connection);
    return NULL;
}

/* The inspection asks a function of the page after the turn, when nothing of the loop
   shows that the page is in use. It may not end it at once all the same. */
static void a_function_of_the_inspection_ends_nothing(void)
{
    struct page page;
    pthread_t thread;
    make_place(address.sun_path, sizeof address.sun_path);
    set_variable("NATIVANE_INSPECT", "1");
    page_new(&page);
    nva_node column = nva_column_new(page.app), host = nva_native_host_new(page.app);
    CHECK(nva_node_detach(page.button) == NVA_OK);
    CHECK(nva_native_host_set_parts(host, parts_that_end, &page, NULL) == NVA_OK);
    CHECK(nva_node_append(column, page.button) == NVA_OK);
    CHECK(nva_node_append(column, host) == NVA_OK);
    CHECK(nva_node_append(page.window, column) == NVA_OK);
    AROUND around = around_new();
    around_put(around, widget_of(page.window));
    CHECK(nva_app_start(page.app) == NVA_OK);
    CHECK(pthread_create(&thread, NULL, read_the_tree, &page) == 0);
    LOOP_UNTIL(page.tasks == 1);
    CHECK(pthread_join(thread, NULL) == 0);
    CHECK(page.clicks > 0 && !page.ended);
    quits_in_parts = 1;
    CHECK(pthread_create(&thread, NULL, read_the_tree_of_one_that_ends, &page) == 0);
    LOOP_UNTIL(page.ended);
    CHECK(pthread_join(thread, NULL) == 0);
    quits_in_parts = 0;
    page_is_over(&page, 1);
    around_end(around);
    set_variable("NATIVANE_INSPECT", "");
    remove_place();
}

static void test_embedded(void)
{
    the_window_around_ends_first();
    the_widget_is_the_same_each_time();
    a_widget_may_go_nowhere();
    the_application_ends_first();
    both_end_before_a_turn();
    a_handler_quits();
    each_is_started_once_and_in_its_way();
    an_interface_that_failed_is_not_started();
    a_widget_that_comes_too_late();
    another_thread_calls();
    two_applications();
    the_handler_for_errors_quits();
    a_function_of_the_inspection_ends_nothing();
}

#endif
