/* What an application in steps has of GTK: a GtkApplication that begins and ends as with
   nva_app_run, and a main context that the program shares. */

#include <gtk/gtk.h>

#include "../support.h"

static int warnings, shutdowns, own_calls;

/* GLib tells of what was not ended properly with a warning. */
static GLogWriterOutput note_warnings(GLogLevelFlags level, const GLogField *fields, gsize count,
                                      gpointer user_data)
{
    if (level & (G_LOG_LEVEL_WARNING | G_LOG_LEVEL_CRITICAL | G_LOG_LEVEL_ERROR))
        warnings++;
    return g_log_writer_default(level, fields, count, user_data);
}

static void note_shutdown(GApplication *application, gpointer user_data)
{
    (void)application, (void)user_data;
    shutdowns++;
}

static gboolean own_call(gpointer user_data)
{
    (void)user_data;
    own_calls++;
    return G_SOURCE_CONTINUE;
}

static void step_until_the_end(nva_app app)
{
    int32_t answer;
    while ((answer = nva_app_step(app, -1)) == 1)
        continue;
    CHECK(answer == NVA_OK);
}

static nva_app application(const char *id, nva_node *window)
{
    nva_app app = nva_app_new(NVA_ABI_VERSION, id, NVA_STRLEN);
    CHECK(app != 0);
    *window = nva_window_new(app);
    CHECK(nva_node_append(*window, nva_label_new(app)) == NVA_OK);
    return app;
}

static void has_a_gtk_application_from_its_start_to_its_end(void)
{
    nva_node window;
    nva_app app = application("org.example.Steps", &window);
    CHECK(nva_app_step(app, 0) == 1);
    GApplication *own = g_application_get_default();
    CHECK(own != NULL && g_application_get_is_registered(own));
    CHECK_TEXT(g_application_get_application_id(own), "org.example.Steps");
    g_signal_connect(own, "shutdown", G_CALLBACK(note_shutdown), NULL);

    /* A source of the program is called in the steps. */
    guint source = g_timeout_add(1, own_call, NULL);
    while (own_calls < 3)
        CHECK(nva_app_step(app, -1) == 1);
    g_source_remove(source);
    CHECK(shutdowns == 0);

    CHECK(nva_node_close(window) == NVA_OK);
    step_until_the_end(app);
    CHECK(shutdowns == 1);
}

static void is_destroyed_between_two_steps(void)
{
    nva_node window;
    nva_app app = application("org.example.Steps", &window);
    CHECK(nva_app_step(app, 0) == 1);
    g_signal_connect(g_application_get_default(), "shutdown", G_CALLBACK(note_shutdown), NULL);
    CHECK(nva_app_destroy(app) == NVA_OK);
    CHECK(shutdowns == 2);
}

/* One begins and ends while the other goes on. */
static void two_at_once_end_alone(void)
{
    nva_node windows[2];
    nva_app first = application("org.example.First", &windows[0]);
    nva_app second = application("org.example.Second", &windows[1]);
    CHECK(nva_app_step(first, 0) == 1 && nva_app_step(second, 0) == 1);
    CHECK(nva_node_close(windows[0]) == NVA_OK);
    step_until_the_end(first);
    for (int i = 0; i < 20; i++)
        CHECK(nva_app_step(second, 1) == 1);
    CHECK(nva_node_close(windows[1]) == NVA_OK);
    step_until_the_end(second);
}

int main(void)
{
    g_log_set_writer_func(note_warnings, NULL, NULL);
    has_a_gtk_application_from_its_start_to_its_end();
    is_destroyed_between_two_steps();
    two_at_once_end_alone();
    /* As it is: with nva_app_run. */
    nva_node window;
    nva_app app = application("org.example.Run", &window);
    CHECK(nva_app_quit(app) == NVA_OK);
    CHECK(nva_app_run(app) == NVA_OK);
    CHECK(warnings == 0);
    return 0;
}
