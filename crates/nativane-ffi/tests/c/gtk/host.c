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
