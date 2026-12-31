//go:build gtk && !windows && !darwin

// The program of GTK around the page.
package main

/*
#cgo pkg-config: gtk4
#include <gtk/gtk.h>
#include <stdlib.h>

static gboolean closed(GtkWindow *window, gpointer is_open)
{
    (void)window;
    *(gboolean *)is_open = FALSE;
    return FALSE;
}

static gboolean is_open = TRUE;
static GtkStack *pages;
static GtkWindow *window;

// The window with its sidebar and its own page.
static GtkStack *preferences(void)
{
    gtk_init();
    pages = GTK_STACK(gtk_stack_new());
    gtk_widget_set_hexpand(GTK_WIDGET(pages), TRUE);
    gtk_stack_add_titled(pages, gtk_label_new("A page of GTK"), "general", "General");
    GtkWidget *sidebar = gtk_stack_sidebar_new();
    gtk_stack_sidebar_set_stack(GTK_STACK_SIDEBAR(sidebar), pages);
    GtkWidget *row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
    gtk_box_append(GTK_BOX(row), sidebar);
    gtk_box_append(GTK_BOX(row), gtk_separator_new(GTK_ORIENTATION_VERTICAL));
    gtk_box_append(GTK_BOX(row), GTK_WIDGET(pages));
    window = GTK_WINDOW(gtk_window_new());
    gtk_window_set_title(window, "Preferences");
    gtk_window_set_default_size(window, 560, 320);
    gtk_window_set_child(window, row);
    gtk_window_set_titlebar(window, gtk_header_bar_new());
    g_signal_connect(window, "close-request", G_CALLBACK(closed), &is_open);
    return pages;
}

static void run_loop(void)
{
    gtk_stack_set_visible_child_name(pages, "appearance");
    gtk_window_present(window);
    while (is_open)
        g_main_context_iteration(NULL, TRUE);
}
*/
import "C"

import (
	"unsafe"

	nativane "github.com/ventrion/nativane/bindings/go"
	"github.com/ventrion/nativane/bindings/go/gtk"
)

// snippet: embedded

// addAppearance adds the page that Nativane shows.
func addAppearance(pages *C.GtkStack) (*nativane.Running, error) {
	return nativane.NewApp("dev.nativane.Embedded").Start(func(ui nativane.UI) error {
		name, title := C.CString("appearance"), C.CString("Appearance")
		defer C.free(unsafe.Pointer(name))
		defer C.free(unsafe.Pointer(title))
		widget := (*C.GtkWidget)(gtk.Widget(appearance(ui)))
		C.gtk_stack_add_titled(pages, widget, name, title)
		return nil
	})
}

// end: embedded

func run() error {
	page, err := addAppearance(C.preferences())
	if err != nil {
		return err
	}
	// The page has closed with the window, or does so now.
	defer page.Quit()
	C.run_loop()
	return nil
}
