// A page of an application that exists already: the window, its header bar and the list
// are GTK's own, and the page "Appearance" comes from Nativane.
#include <nativane/gtk.hpp>

#include "page.hpp"

namespace {

nativane::running page;

// snippet: embedded
/// Adds the page that Nativane shows.
nativane::running add_appearance(GtkStack* pages)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        auto window = appearance(ui);
        gtk_stack_add_titled(pages, window.widget(), "appearance", "Appearance");
    });
}
// end: embedded

void activate(GtkApplication* program)
{
    GtkWidget* const pages = gtk_stack_new();
    gtk_widget_set_hexpand(pages, true);
    gtk_stack_add_titled(GTK_STACK(pages), gtk_label_new("A page of GTK"), "general", "General");
    GtkWidget* const sidebar = gtk_stack_sidebar_new();
    gtk_stack_sidebar_set_stack(GTK_STACK_SIDEBAR(sidebar), GTK_STACK(pages));

    GtkWidget* const row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
    gtk_box_append(GTK_BOX(row), sidebar);
    gtk_box_append(GTK_BOX(row), gtk_separator_new(GTK_ORIENTATION_VERTICAL));
    gtk_box_append(GTK_BOX(row), pages);
    GtkWidget* const window = gtk_application_window_new(program);
    gtk_window_set_title(GTK_WINDOW(window), "Preferences");
    gtk_window_set_default_size(GTK_WINDOW(window), 560, 320);
    gtk_window_set_child(GTK_WINDOW(window), row);
    gtk_window_set_titlebar(GTK_WINDOW(window), gtk_header_bar_new());

    page = add_appearance(GTK_STACK(pages));
    if (page)
        gtk_stack_set_visible_child_name(GTK_STACK(pages), "appearance");
    gtk_window_present(GTK_WINDOW(window));
}

} // namespace

int main(int argc, char** argv)
{
    GtkApplication* const program =
        gtk_application_new("dev.nativane.Embedded", G_APPLICATION_NON_UNIQUE);
    g_signal_connect(program, "activate", G_CALLBACK(activate), nullptr);
    const int status = g_application_run(G_APPLICATION(program), argc, argv);
    // The page has closed with the window, or does so now.
    page.quit();
    g_object_unref(program);
    return status;
}
