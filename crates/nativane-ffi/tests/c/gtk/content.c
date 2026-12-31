/* Widgets of the program in a NativeHost: who owns them when, what is refused,
   and what a signal of such a widget may call. */

#include "nativane_gtk.h"

#include "../every.h"
#include "../support.h"

static struct {
    nva_app app;
    nva_node window, column, host, other, label;
    nva_signal source, twice;
    int number, doubled, recomputes, refused, clicks;
    /* The widgets that are still there, one bit each. */
    unsigned alive;
    GtkWidget *kept;
} at;

static void is_gone(gpointer bit, GObject *where)
{
    (void)where;
    at.alive &= ~GPOINTER_TO_UINT(bit);
}

/* A new widget that nobody owns yet. */
static GtkWidget *widget_new(unsigned bit)
{
    GtkWidget *widget = gtk_button_new_with_label("Mine");
    CHECK(g_object_is_floating(widget));
    g_object_weak_ref(G_OBJECT(widget), is_gone, GUINT_TO_POINTER(bit));
    at.alive |= bit;
    return widget;
}

static guint references(gpointer object)
{
    return g_atomic_int_get(&G_OBJECT(object)->ref_count);
}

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

static nva_status put(nva_node host, GtkWidget *widget)
{
    return nva_gtk_native_host_set_content(host, widget);
}

/* ---- Ownership ---- */

/* Steps from the main loop, so that everything has settled before each. */
static gboolean (*const *next_check)(void);

static gboolean check(gpointer user_data)
{
    (void)user_data;
    /* FALSE if it has to wait for what the loop does later. */
    if (!(*next_check)())
        return G_SOURCE_CONTINUE;
    next_check++;
    return *next_check != NULL ? G_SOURCE_CONTINUE : G_SOURCE_REMOVE;
}

enum { REPLACED = 1, REMOVED = 2, DESTROYED = 4, KEPT = 8, LAST = 16, MOVED = 32 };

static gboolean they_are_in(void)
{
    if (at.kept == NULL || gtk_widget_get_parent(at.kept) == NULL)
        return FALSE;
    /* The host and the program. */
    CHECK(references(at.kept) == 2 && !g_object_is_floating(at.kept));
    CHECK(at.alive == (REPLACED | KEPT));
    /* The one that is there may be given again. */
    CHECK(put(at.other, at.kept) == NVA_OK && references(at.kept) == 2);
    CHECK(put(at.host, widget_new(REMOVED)) == NVA_OK);
    return TRUE;
}

static gboolean the_first_is_replaced(void)
{
    if (at.alive & REPLACED)
        return FALSE;
    CHECK(at.alive == (REMOVED | KEPT));
    CHECK(nva_gtk_native_host_remove_content(at.host) == NVA_OK);
    CHECK(nva_gtk_native_host_remove_content(at.host) == NVA_OK);
    CHECK(nva_gtk_native_host_remove_content(at.other) == NVA_OK);
    return TRUE;
}

static gboolean both_are_removed(void)
{
    if (at.alive & REMOVED || gtk_widget_get_parent(at.kept) != NULL)
        return FALSE;
    /* What the program owns is as it was before. */
    CHECK(at.alive == KEPT && references(at.kept) == 1);
    CHECK(put(at.host, widget_new(DESTROYED)) == NVA_OK);
    /* Given and taken before the loop has put it anywhere. */
    GtkWidget *moved = widget_new(MOVED);
    CHECK(put(at.other, moved) == NVA_OK && !g_object_is_floating(moved));
    CHECK(references(moved) == 1);
    CHECK(nva_gtk_native_host_remove_content(at.other) == NVA_OK);
    CHECK((at.alive & MOVED) == 0);
    return TRUE;
}

static gboolean one_goes_with_its_node(void)
{
    CHECK(nva_node_destroy(at.host) == NVA_OK);
    CHECK(put(at.other, at.kept) == NVA_OK);
    at.host = nva_native_host_new(at.app);
    CHECK(nva_node_append(at.column, at.host) == NVA_OK);
    CHECK(put(at.host, widget_new(LAST)) == NVA_OK);
    return TRUE;
}

static gboolean the_rest_goes_with_the_application(void)
{
    if (at.alive & DESTROYED || gtk_widget_get_parent(at.kept) == NULL)
        return FALSE;
    CHECK(at.alive == (KEPT | LAST));
    CHECK(nva_app_quit(at.app) == NVA_OK);
    return TRUE;
}

static void a_host_owns_its_widget_and_no_longer(void)
{
    static gboolean (*const checks[])(void) = {
        they_are_in,           the_first_is_replaced, both_are_removed, one_goes_with_its_node,
        the_rest_goes_with_the_application, NULL,
    };
    start();
    /* Nobody but the host owns this one, before and after GTK has it. */
    GtkWidget *first = widget_new(REPLACED);
    CHECK(put(at.host, first) == NVA_OK);
    CHECK(references(first) == 1 && !g_object_is_floating(first));
    at.kept = g_object_ref_sink(widget_new(KEPT));
    CHECK(put(at.other, at.kept) == NVA_OK);
    next_check = checks;
    g_timeout_add(1, check, NULL);
    CHECK(nva_app_run(at.app) == NVA_OK);
    CHECK(*next_check == NULL);
    CHECK(at.alive == KEPT && references(at.kept) == 1);
    CHECK(gtk_widget_get_parent(at.kept) == NULL);
    g_object_unref(at.kept);
    CHECK(at.alive == 0);

    /* An application that never ran. */
    start();
    CHECK(put(at.host, widget_new(LAST)) == NVA_OK);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
    CHECK(at.alive == 0);
}

/* ---- What is refused ---- */

static void count_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    CHECK(status != NVA_OK && is_returned);
    at.refused++;
}

#define CHECK_KEPT(call, status)                                             \
    do {                                                                     \
        int refused_ = at.refused;                                           \
        CHECK_REFUSED(call, status);                                         \
        CHECK(at.refused == refused_ + 1);                                   \
        /* As it was, for another try. */                                    \
        CHECK(g_object_is_floating(widget) && references(widget) == 1);      \
    } while (0)

static void a_refused_widget_stays_as_it_is(void)
{
    start();
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    GtkWidget *widget = widget_new(1);
    nva_node stale = nva_native_host_new(at.app);
    CHECK(nva_node_destroy(stale) == NVA_OK);
    CHECK_KEPT(put(at.label, widget), NVA_ERROR_KIND);
    CHECK_KEPT(put(stale, widget), NVA_ERROR_HANDLE);
    CHECK_KEPT(put(at.app, widget), NVA_ERROR_HANDLE);
    CHECK_KEPT(put(at.host, NULL), NVA_ERROR_VALUE);
    CHECK_KEPT(nva_gtk_native_host_remove_content(at.label), NVA_ERROR_KIND);
    CHECK_KEPT(nva_gtk_native_host_remove_content(stale), NVA_ERROR_HANDLE);
    CHECK(put(1, widget) == NVA_ERROR_HANDLE && put(0, widget) == NVA_ERROR_HANDLE);

    /* It has a parent, or is a window. */
    GtkWidget *box = g_object_ref_sink(gtk_box_new(GTK_ORIENTATION_VERTICAL, 0));
    gtk_box_append(GTK_BOX(box), widget);
    CHECK_REFUSED(put(at.host, widget), NVA_ERROR_VALUE);
    CHECK(references(widget) == 1 && gtk_widget_get_parent(widget) == box);
    GtkWidget *window = gtk_window_new();
    guint before = references(window);
    CHECK_REFUSED(put(at.host, window), NVA_ERROR_VALUE);
    CHECK(references(window) == before);
    gtk_window_destroy(GTK_WINDOW(window));
    g_object_unref(box);
    CHECK(at.alive == 0);

    /* Not even a widget, though an object that can float too. */
    GtkAdjustment *object = gtk_adjustment_new(0, 0, 1, 1, 1, 1);
    CHECK_REFUSED(put(at.host, (GtkWidget *)object), NVA_ERROR_VALUE);
    CHECK_TEXT(nva_last_error_message(), "the object is not a GtkWidget");
    CHECK(g_object_is_floating(object));
    g_object_unref(g_object_ref_sink(object));

    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERFACE);
    widget = widget_new(1);
    CHECK(put(at.host, widget) == NVA_ERROR_ENDED && g_object_is_floating(widget));
    g_object_unref(g_object_ref_sink(widget));
}

/* ---- What a signal of a widget may call ---- */

static nva_bool compute_twice(void *user_data)
{
    (void)user_data;
    at.recomputes++;
    at.doubled = 2 * at.number;
    /* The program came in without a callback, but this is one. */
    CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_STATE);
    return 1;
}

static void pass_twice(void *user_data, nva_value out)
{
    char text[16];
    (void)user_data;
    snprintf(text, sizeof text, "%d", at.doubled);
    CHECK(nva_value_set_string(out, text, NVA_STRLEN) == NVA_OK);
}

static void click(GtkButton *button, gpointer user_data)
{
    (void)user_data;
    at.clicks++;
    CHECK(nva_source_changed(at.source) == NVA_OK);
    at.number++;
    CHECK(nva_signal_refresh(at.twice) == NVA_OK && at.doubled == 2 * at.number);
    CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_STATE);
    /* There is no callback that this could be about. */
    CHECK_REFUSED(nva_callback_fail("", 0), NVA_ERROR_STATE);
    /* The widget is in its own signal. */
    CHECK(nva_gtk_native_host_remove_content(at.host) == NVA_OK);
    CHECK(put(at.other, GTK_WIDGET(button)) == NVA_OK);
}

static gboolean click_once_it_is_in(void)
{
    if (gtk_widget_get_parent(at.kept) == NULL)
        return FALSE;
    g_signal_emit_by_name(at.kept, "clicked");
    return TRUE;
}

static gboolean the_label_follows(void)
{
    if (strcmp(nva_test_property(at.label, "text"), "String(\"2\")") != 0)
        return FALSE;
    CHECK(at.recomputes == 2);
    CHECK(gtk_widget_get_parent(at.kept) != NULL);
    CHECK(nva_app_quit(at.app) == NVA_OK);
    return TRUE;
}

static void bind_the_label(void *user_data)
{
    (void)user_data;
    at.twice = nva_derived_new(at.app, &at.source, 1, compute_twice, NULL, NULL);
    CHECK(nva_label_bind_text(at.label, &at.twice, 1, pass_twice, NULL, NULL) == NVA_OK);
    g_timeout_add(1, check, NULL);
}

static void a_signal_of_a_widget_changes_the_interface(void)
{
    static gboolean (*const checks[])(void) = {click_once_it_is_in, the_label_follows, NULL};
    start();
    at.source = nva_source_new(at.app);
    /* For what compute_twice tries. */
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    at.kept = widget_new(1);
    g_signal_connect(at.kept, "clicked", G_CALLBACK(click), NULL);
    CHECK(put(at.host, at.kept) == NVA_OK);
    /* Made in the first turn, as the refused call would prevent the start. */
    next_check = checks;
    CHECK(nva_app_post(at.app, bind_the_label, NULL, NULL) == NVA_OK);
    CHECK(nva_app_run(at.app) == NVA_OK);
    CHECK(at.clicks == 1 && at.alive == 0);
}

static void no_function_is_left_out(void)
{
    static const char *const tested[] = {
        "nva_gtk_native_host_set_content",
        "nva_gtk_native_host_remove_content",
        /* In embedded.c. */
        "nva_gtk_window_widget",
    };
#define GTK_FUNCTION(name)                                             \
    do {                                                               \
        int found = 0;                                                 \
        for (size_t i = 0; i < sizeof tested / sizeof *tested; i++)    \
            found |= strcmp(tested[i], #name) == 0;                    \
        CHECK(found && "a test for " #name);                           \
    } while (0);
    EVERY_GTK_FUNCTION(GTK_FUNCTION)
#undef GTK_FUNCTION
}

int main(void)
{
    no_function_is_left_out();
    a_host_owns_its_widget_and_no_longer();
    a_refused_widget_stays_as_it_is();
    a_signal_of_a_widget_changes_the_interface();
    return 0;
}
