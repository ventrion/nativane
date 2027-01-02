// The program of GTK around the page. It calls GTK directly, and a binding of GTK4 for .NET
// has the addresses of its widgets, too.
using System.Runtime.InteropServices;
using Nativane;
using Nativane.Gtk;

internal static unsafe partial class GtkProgram
{
    private const string Gtk = "libgtk-4.so.1";
    private const string GObject = "libgobject-2.0.so.0";
    private const string GLib = "libglib-2.0.so.0";
    private const int Horizontal = 0;
    private const int Vertical = 1;

    private static bool isOpen = true;

    internal static void Run()
    {
        gtk_init();
        var pages = gtk_stack_new();
        var window = Preferences(pages);
        var page = AddAppearance(pages);
        gtk_stack_set_visible_child_name(pages, "appearance");
        gtk_window_present(window);
        while (isOpen)
        {
            _ = g_main_context_iteration(0, 1);
        }
        // The page has closed with the window, or does so now.
        page.Quit();
    }

    // snippet: embedded
    // Adds the page that Nativane shows.
    private static Running AddAppearance(nint pages) =>
        new App("dev.nativane.Embedded").Start(ui =>
        {
            var widget = Page.Appearance(ui).Widget();
            _ = gtk_stack_add_titled(pages, widget, "appearance", "Appearance");
        });
    // end: embedded

    // The window with its sidebar and its own page.
    private static nint Preferences(nint pages)
    {
        gtk_widget_set_hexpand(pages, 1);
        _ = gtk_stack_add_titled(pages, gtk_label_new("A page of GTK"), "general", "General");
        var sidebar = gtk_stack_sidebar_new();
        gtk_stack_sidebar_set_stack(sidebar, pages);
        var row = gtk_box_new(Horizontal, 0);
        gtk_box_append(row, sidebar);
        gtk_box_append(row, gtk_separator_new(Vertical));
        gtk_box_append(row, pages);
        var window = gtk_window_new();
        gtk_window_set_title(window, "Preferences");
        gtk_window_set_default_size(window, 560, 320);
        gtk_window_set_child(window, row);
        gtk_window_set_titlebar(window, gtk_header_bar_new());
        _ = g_signal_connect_data(window, "close-request", &Closed, 0, 0, 0);
        return window;
    }

    [UnmanagedCallersOnly]
    private static int Closed(nint window, nint data)
    {
        isOpen = false;
        return 0;
    }

    [LibraryImport(Gtk)]
    private static partial void gtk_init();

    [LibraryImport(Gtk)]
    private static partial nint gtk_stack_new();

    [LibraryImport(Gtk, StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint gtk_stack_add_titled(
        nint stack, nint child, string name, string title);

    [LibraryImport(Gtk, StringMarshalling = StringMarshalling.Utf8)]
    private static partial void gtk_stack_set_visible_child_name(nint stack, string name);

    [LibraryImport(Gtk)]
    private static partial nint gtk_stack_sidebar_new();

    [LibraryImport(Gtk)]
    private static partial void gtk_stack_sidebar_set_stack(nint sidebar, nint stack);

    [LibraryImport(Gtk, StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint gtk_label_new(string text);

    [LibraryImport(Gtk)]
    private static partial nint gtk_separator_new(int orientation);

    [LibraryImport(Gtk)]
    private static partial nint gtk_box_new(int orientation, int spacing);

    [LibraryImport(Gtk)]
    private static partial void gtk_box_append(nint box, nint child);

    [LibraryImport(Gtk)]
    private static partial void gtk_widget_set_hexpand(nint widget, int expands);

    [LibraryImport(Gtk)]
    private static partial nint gtk_header_bar_new();

    [LibraryImport(Gtk)]
    private static partial nint gtk_window_new();

    [LibraryImport(Gtk, StringMarshalling = StringMarshalling.Utf8)]
    private static partial void gtk_window_set_title(nint window, string title);

    [LibraryImport(Gtk)]
    private static partial void gtk_window_set_default_size(nint window, int width, int height);

    [LibraryImport(Gtk)]
    private static partial void gtk_window_set_child(nint window, nint child);

    [LibraryImport(Gtk)]
    private static partial void gtk_window_set_titlebar(nint window, nint bar);

    [LibraryImport(Gtk)]
    private static partial void gtk_window_present(nint window);

    [LibraryImport(GObject, StringMarshalling = StringMarshalling.Utf8)]
    private static partial ulong g_signal_connect_data(
        nint instance, string signal, delegate* unmanaged<nint, nint, int> handler, nint data,
        nint destroy, int flags);

    [LibraryImport(GLib)]
    private static partial int g_main_context_iteration(nint context, int mayBlock);
}
