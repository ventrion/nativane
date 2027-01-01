/* A program with windows and a loop of its own that shows Windows of the library in
   them. */

#include "nativane_gtk.h"

#include "../support.h"

#define WIDGET GtkWidget *
#define AROUND GtkWidget *

static WIDGET widget_of(nva_node window)
{
    return nva_gtk_window_widget(window);
}

static AROUND around_new(void)
{
    GtkWidget *window = gtk_window_new();
    gtk_window_set_child(GTK_WINDOW(window), gtk_box_new(GTK_ORIENTATION_VERTICAL, 0));
    gtk_window_present(GTK_WINDOW(window));
    return window;
}

static GtkBox *box_of(AROUND around)
{
    return GTK_BOX(gtk_window_get_child(GTK_WINDOW(around)));
}

static void around_put(AROUND around, WIDGET widget)
{
    gtk_box_append(box_of(around), widget);
}

static void around_end(AROUND around)
{
    gtk_window_destroy(GTK_WINDOW(around));
}

static gboolean tick(gpointer user_data)
{
    (void)user_data;
    return G_SOURCE_CONTINUE;
}

static void pass(void)
{
    g_main_context_iteration(NULL, TRUE);
}

#include "../embedded.h"

static void has_gone(gpointer user_data, GObject *object)
{
    (void)object;
    ++*(int *)user_data;
}

/* The caller owns no reference, and nobody has to give one back. */
static void the_widget_is_held_as_any_other(void)
{
    struct page page;
    int gone = 0;
    AROUND around = page_shown(&page);
    WIDGET widget = widget_of(page.window);
    g_object_weak_ref(G_OBJECT(widget), has_gone, &gone);
    CHECK(!g_object_is_floating(widget));
    /* With a reference of the program it moves, also outside of any window. */
    g_object_ref(widget);
    gtk_box_remove(box_of(around), widget);
    CHECK(widget_of(page.window) == widget);
    CHECK(nva_app_post(page.app, page_task, &page, NULL) == NVA_OK);
    LOOP_UNTIL(page.tasks == 1);
    CHECK(!page.closed && !gone);
    gtk_box_append(box_of(around), widget);
    g_object_unref(widget);
    page_click(&page);
    /* The last one is that of the box. */
    gtk_box_remove(box_of(around), widget);
    CHECK(gone == 1);
    LOOP_UNTIL(page.ended);
    page_is_over(&page, 1);
    around_end(around);

    /* Nobody has put it anywhere. */
    page_new(&page);
    widget = widget_of(page.window);
    gone = 0;
    g_object_weak_ref(G_OBJECT(widget), has_gone, &gone);
    CHECK(nva_app_start(page.app) == NVA_OK);
    CHECK(!gone);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    LOOP_UNTIL(gone == 1);

    /* It stays where it is when the application goes, and asks for no room. */
    around = page_shown(&page);
    widget = widget_of(page.window);
    page_click(&page);
    CHECK(nva_app_quit_now(page.app) == NVA_OK);
    LOOP_UNTIL(gtk_widget_get_first_child(widget) == NULL);
    int width = -1;
    gtk_widget_measure(widget, GTK_ORIENTATION_HORIZONTAL, -1, NULL, &width, NULL, NULL);
    CHECK(width == 0 && gtk_widget_get_parent(widget) == GTK_WIDGET(box_of(around)));
    around_end(around);
}

/* The library makes no GApplication for a program that has one, or none. */
static void the_program_keeps_its_application(void)
{
    struct page page;
    CHECK(g_application_get_default() == NULL);
    AROUND around = page_shown(&page);
    CHECK(g_application_get_default() == NULL);
    around_end(around);
    LOOP_UNTIL(page.ended);
}

int main(void)
{
    gtk_init();
    g_timeout_add(10, tick, NULL);
    the_program_keeps_its_application();
    test_embedded();
    the_widget_is_held_as_any_other();
    nobody_quits();
    return 0;
}
