/* A program that uses GTK itself: it has initialized it and shows a window of its
   own before it makes an application, as one in Python with PyGObject does. */

#include <gtk/gtk.h>

#include "../support.h"

static struct {
    GtkWidget *window, *button;
    int own_clicks, own_drawings, clicks, runs;
    nva_app app;
    nva_node nva_window, nva_button;
} at;

static void own_click(GtkButton *button, gpointer user_data)
{
    (void)button;
    (void)user_data;
    at.own_clicks++;
}

static gboolean own_drawing(GtkWidget *widget, GdkFrameClock *clock, gpointer user_data)
{
    (void)widget;
    (void)clock;
    (void)user_data;
    at.own_drawings++;
    return G_SOURCE_CONTINUE;
}

static void click(void *user_data, nva_node button)
{
    (void)user_data;
    CHECK(button == at.nva_button);
    at.clicks++;
    /* Each side reaches the other in the same loop. */
    g_signal_emit_by_name(at.button, "clicked");
    CHECK(nva_node_close(at.nva_window) == NVA_OK);
}

static void press(void *user_data)
{
    (void)user_data;
    CHECK(nva_test_perform(at.nva_button, "click") == NVA_OK);
}

static void wait_for_the_own_window(void *user_data)
{
    /* The loop of the application serves the other window too. */
    int before = GPOINTER_TO_INT(user_data);
    void (*next)(void *) = at.own_drawings > before + 2 ? press : wait_for_the_own_window;
    CHECK(nva_app_post(at.app, next, user_data, NULL) == NVA_OK);
}

static void run_an_application(void)
{
    int clicks = at.clicks;
    at.app = test_app();
    at.nva_window = nva_window_new(at.app);
    at.nva_button = nva_button_new(at.app);
    CHECK(nva_button_set_text(at.nva_button, "Close", NVA_STRLEN) == NVA_OK);
    CHECK(nva_button_on_click(at.nva_button, click, NULL, NULL) == NVA_OK);
    CHECK(nva_node_append(at.nva_window, at.nva_button) == NVA_OK);
    CHECK(nva_app_post(at.app, wait_for_the_own_window, GINT_TO_POINTER(at.own_drawings), NULL) ==
          NVA_OK);
    CHECK(nva_app_run(at.app) == NVA_OK);
    CHECK(at.clicks == clicks + 1 && at.own_clicks == at.clicks);
}

static gboolean run_in_the_own_loop(gpointer user_data)
{
    run_an_application();
    g_main_loop_quit(user_data);
    return G_SOURCE_REMOVE;
}

static guint toplevels(void)
{
    return g_list_model_get_n_items(gtk_window_get_toplevels());
}

/* ---- What the program's own functions do while an application runs ---- */

static nva_app app_with(const char *id, nva_node *window)
{
    nva_app app = nva_app_new(NVA_ABI_VERSION, id, NVA_STRLEN);
    CHECK(app != 0);
    *window = nva_window_new(app);
    CHECK(nva_node_append(*window, nva_label_new(app)) == NVA_OK);
    return app;
}

static struct {
    nva_app outer, inner, idle;
    nva_node outer_window, inner_window, idle_window;
    int told, asked, outer_calls, inner_calls, items_changed;
} nested;

static void count_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    CHECK(status == NVA_ERROR_STATE && is_returned);
    nested.told++;
}

static void keep_open(void *user_data, nva_node window)
{
    (void)user_data;
    (void)window;
    nested.asked++;
}

static void refuse_to_end(nva_app app)
{
    CHECK_REFUSED(nva_app_destroy(app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_run(app), NVA_ERROR_STATE);
}

static gboolean in_the_inner_loop(gpointer user_data)
{
    (void)user_data;
    nested.inner_calls++;
    /* Neither the application of this loop nor that of the one around it. */
    refuse_to_end(nested.inner);
    refuse_to_end(nested.outer);
    /* This one runs in no loop. */
    CHECK(nva_app_destroy(nested.idle) == NVA_OK);
    CHECK(nva_node_close(nested.inner_window) == NVA_OK);
    return G_SOURCE_REMOVE;
}

static gboolean in_the_outer_loop(gpointer user_data)
{
    (void)user_data;
    nested.outer_calls++;
    refuse_to_end(nested.outer);
    nested.inner = app_with("org.example.Inner", &nested.inner_window);
    CHECK(nva_app_on_error(nested.inner, count_error, NULL, NULL) == NVA_OK);
    g_idle_add(in_the_inner_loop, NULL);
    CHECK(nva_app_run(nested.inner) == NVA_OK);
    CHECK_REFUSED(nva_app_destroy(nested.inner), NVA_ERROR_ENDED);
    /* One with the same id cannot be shown, which must not look like a success. */
    nva_node window;
    nva_app same = app_with("org.example.Outer", &window);
    CHECK_REFUSED(nva_app_run(same), NVA_ERROR_PLATFORM);
    CHECK(strstr(nva_last_error_message(), "/org/example/Outer") != NULL);
    CHECK(nva_node_close(nested.outer_window) == NVA_OK);
    return G_SOURCE_REMOVE;
}

static void nothing_ends_an_application_that_runs(void)
{
    nested.outer = app_with("org.example.Outer", &nested.outer_window);
    nested.idle = app_with("org.example.Idle", &nested.idle_window);
    CHECK(nva_app_on_error(nested.outer, count_error, NULL, NULL) == NVA_OK);
    CHECK(nva_window_on_close_requested(nested.outer_window, keep_open, NULL, NULL) == NVA_OK);
    g_idle_add(in_the_outer_loop, NULL);
    CHECK(nva_app_run(nested.outer) == NVA_OK);
    CHECK(nested.outer_calls == 1 && nested.inner_calls == 1 && nested.asked == 0);
    /* nva_app_destroy, but not nva_app_run, whose errors are for the caller. */
    CHECK(nested.told == 3);
    CHECK(toplevels() == 1);
}

static void end_the_idle_one(GListModel *model, guint position, guint removed, guint added,
                             gpointer user_data)
{
    (void)model;
    (void)position;
    (void)removed;
    (void)user_data;
    /* The windows of both appear in the same loop. */
    if (added != 0 && nested.items_changed++ < 2 &&
        nva_app_destroy(nested.idle) != NVA_OK)
        CHECK(nva_last_error() == NVA_ERROR_STATE);
}

static void close_both(void *user_data)
{
    int *turns = user_data;
    if (nested.items_changed < 2 && --*turns > 0) {
        CHECK(nva_app_post(nested.outer, close_both, turns, NULL) == NVA_OK);
        return;
    }
    CHECK(nested.items_changed == 2);
    CHECK(nva_node_close(nested.outer_window) == NVA_OK);
}

/* A signal of GTK in the turn of an application that the loop of another runs. */
static void nothing_ends_an_application_in_its_turn(void)
{
    int turns = 100000;
    struct counts counts = {0, 0};
    memset(&nested, 0, sizeof nested);
    nested.idle = app_with("org.example.Idle", &nested.idle_window);
    /* First, so that its window comes first. */
    CHECK(nva_app_post(nested.idle, data_release, data_new(&counts), NULL) == NVA_OK);
    nested.outer = app_with("org.example.Outer", &nested.outer_window);
    CHECK(nva_app_post(nested.outer, close_both, &turns, NULL) == NVA_OK);
    GListModel *windows = gtk_window_get_toplevels();
    gulong handler = g_signal_connect(windows, "items-changed", G_CALLBACK(end_the_idle_one), NULL);
    CHECK(nva_app_run(nested.outer) == NVA_OK);
    g_signal_handler_disconnect(windows, handler);
    /* It was refused in its own turn, and worked in that of the other. */
    CHECK_REFUSED(nva_app_destroy(nested.idle), NVA_ERROR_ENDED);
    CHECK(toplevels() == 1);
}

/* The turns of one application run in the loop of another too, which shows its
   window. No loop is left then to take it away. */
static void nothing_is_left_of_an_application_after_the_loop_of_another(void)
{
    for (int fails = 0; fails < 2; fails++) {
        nva_node window;
        nva_app app = app_with("org.example.Other", &window);
        run_an_application();
        CHECK(toplevels() == 2);
        if (fails) {
            CHECK(nva_node_detach(window) != NVA_OK);
            CHECK(nva_app_run(app) == NVA_ERROR_INTERFACE);
        } else {
            CHECK(nva_app_destroy(app) == NVA_OK);
        }
        CHECK(toplevels() == 1);
    }
}

static void end_with_the_other(GListModel *model, guint position, guint removed, guint added,
                               gpointer user_data)
{
    (void)model;
    (void)position;
    (void)added;
    (void)user_data;
    if (removed != 0 && nested.items_changed++ == 0)
        CHECK(nva_app_destroy(nested.idle) == NVA_OK);
}

static void close_the_outer(void *user_data)
{
    if (toplevels() < 3) {
        CHECK(nva_app_post(nested.outer, close_the_outer, user_data, NULL) == NVA_OK);
        return;
    }
    CHECK(nva_node_close(nested.outer_window) == NVA_OK);
}

/* In the last turn of the loop, whose next iteration never comes. */
static void nothing_is_left_of_an_application_that_ends_with_another(void)
{
    memset(&nested, 0, sizeof nested);
    nested.idle = app_with("org.example.Idle", &nested.idle_window);
    nested.outer = app_with("org.example.Outer", &nested.outer_window);
    CHECK(nva_app_post(nested.outer, close_the_outer, NULL, NULL) == NVA_OK);
    GListModel *windows = gtk_window_get_toplevels();
    gulong handler =
        g_signal_connect(windows, "items-changed", G_CALLBACK(end_with_the_other), NULL);
    CHECK(nva_app_run(nested.outer) == NVA_OK);
    g_signal_handler_disconnect(windows, handler);
    CHECK_REFUSED(nva_app_destroy(nested.idle), NVA_ERROR_ENDED);
    CHECK(toplevels() == 1);
}

static void the_default_application(void)
{
    /* It is there while the interface is built, also for a second one. */
    CHECK(g_application_get_default() == NULL);
    for (int i = 0; i < 2; i++) {
        nva_node window, other_window;
        nva_app app = app_with("org.example.First", &window);
        CHECK_TEXT(g_application_get_application_id(g_application_get_default()),
                   "org.example.First");
        nva_app other = app_with("org.example.Second", &other_window);
        CHECK(nva_node_close(window) == NVA_OK && nva_app_run(app) == NVA_OK);
        CHECK(nva_node_close(other_window) == NVA_OK && nva_app_run(other) == NVA_OK);
        CHECK(g_application_get_default() == NULL);
    }
}

static void *on_another_thread(void *user_data)
{
    CHECK(nva_app_new(NVA_ABI_VERSION, "org.example.Test", NVA_STRLEN) == 0);
    CHECK(nva_last_error() == NVA_ERROR_PLATFORM);
    return user_data;
}

int main(void)
{
    gtk_init();
    at.window = gtk_window_new();
    at.button = gtk_button_new_with_label("Own");
    g_signal_connect(at.button, "clicked", G_CALLBACK(own_click), NULL);
    gtk_window_set_child(GTK_WINDOW(at.window), at.button);
    gtk_widget_add_tick_callback(at.window, own_drawing, NULL, NULL);
    gtk_window_present(GTK_WINDOW(at.window));
    CHECK(toplevels() == 1);

    /* One after the other, and only their own windows go with them. */
    for (int i = 0; i < 3; i++) {
        run_an_application();
        CHECK(toplevels() == 1);
        CHECK(gtk_widget_get_visible(at.window) && gtk_widget_get_mapped(at.window));
    }

    /* In a loop that the program runs. */
    GMainLoop *loop = g_main_loop_new(NULL, FALSE);
    g_idle_add(run_in_the_own_loop, loop);
    g_main_loop_run(loop);
    g_main_loop_unref(loop);
    CHECK(at.clicks == 4 && toplevels() == 1);

    /* An application that does not run leaves nothing behind either. */
    nva_app app = test_app();
    CHECK(nva_window_new(app) != 0);
    CHECK(nva_app_destroy(app) == NVA_OK);
    CHECK(toplevels() == 1);

    the_default_application();
    nothing_ends_an_application_that_runs();
    nothing_ends_an_application_in_its_turn();
    nothing_is_left_of_an_application_after_the_loop_of_another();
    nothing_is_left_of_an_application_that_ends_with_another();

    GThread *thread = g_thread_new(NULL, on_another_thread, NULL);
    g_thread_join(thread);

    /* The program goes on with GTK. */
    int before = at.own_drawings;
    while (at.own_drawings == before)
        g_main_context_iteration(NULL, TRUE);
    gtk_window_destroy(GTK_WINDOW(at.window));
    CHECK(toplevels() == 0);
    return 0;
}
