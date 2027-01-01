// What the tests need of GTK4, called directly: a program with a loop of its own, and widgets.
using System;
using System.Runtime.InteropServices;

namespace Nativane.Tests;

internal static unsafe partial class GtkProgram
{
    private const string Gtk = "libgtk-4.so.1";
    private const string GObject = "libgobject-2.0.so.0";
    private const string GLib = "libglib-2.0.so.0";

    private static bool hasBegun;

    // Comes before the first window of the program.
    internal static void Begin()
    {
        if (!hasBegun)
        {
            hasBegun = true;
            gtk_init();
            // So that no round waits for long.
            _ = g_timeout_add(10, &Tick, null);
        }
    }

    // One round of the loop of the program.
    internal static void Pass() => _ = g_main_context_iteration(0, 1);

    // Runs something in the next round, outside of every function that Nativane calls.
    internal static void Later(Action run) =>
        _ = g_timeout_add(0, &Once, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(run)));

    // Calls it for the signal `value-changed` of a scale.
    internal static void OnValueChanged(nint scale, Action run) => _ = g_signal_connect_data(
        scale, "value-changed", (nint)(delegate* unmanaged<nint, void*, void>)&Changed,
        (void*)GCHandle.ToIntPtr(GCHandle.Alloc(run)), 0, 0);

    internal static nint NewScale() => gtk_scale_new_with_range(0, 0, 10, 1);

    internal static void SetValue(nint scale, double value) => gtk_range_set_value(scale, value);

    internal static double ValueOf(nint scale) => gtk_range_get_value(scale);

    internal static bool HasParent(nint widget) => gtk_widget_get_parent(widget) != 0;

    internal static nint NewBuilder() => gtk_builder_new();

    internal static nint NewWindow() => gtk_window_new();

    // A window of the program, with a box in it.
    internal sealed class Around : IDisposable
    {
        private readonly nint box = gtk_box_new(1, 0);
        private nint window = gtk_window_new();

        internal Around()
        {
            gtk_window_set_child(window, box);
            gtk_window_present(window);
        }

        internal void Put(nint widget) => gtk_box_append(box, widget);

        public void Dispose()
        {
            if (window != 0)
            {
                gtk_window_destroy(window);
            }
            window = 0;
        }
    }

    // A new widget, and whether it is still there.
    internal sealed class DrawingArea
    {
        // GObject writes 0 there when the widget is finalized, which may be at any time.
        private readonly nint* location = (nint*)NativeMemory.Alloc((nuint)sizeof(nint));

        internal DrawingArea()
        {
            Address = *location = gtk_drawing_area_new();
            g_object_add_weak_pointer(Address, location);
        }

        internal nint Address { get; }

        internal bool IsAlive => *location != 0;

        internal bool IsFloating => g_object_is_floating(Address) != 0;

        internal void Own() => _ = g_object_ref_sink(Address);

        internal void Disown() => g_object_unref(Address);
    }

    [UnmanagedCallersOnly]
    private static int Tick(void* data) => 1;

    [UnmanagedCallersOnly]
    private static int Once(void* data)
    {
        var handle = GCHandle.FromIntPtr((nint)data);
        ((Action)handle.Target!)();
        handle.Free();
        return 0;
    }

    [UnmanagedCallersOnly]
    private static void Changed(nint scale, void* data) =>
        ((Action)GCHandle.FromIntPtr((nint)data).Target!)();

    [LibraryImport(Gtk)]
    private static partial void gtk_init();

    [LibraryImport(Gtk)]
    private static partial nint gtk_window_new();

    [LibraryImport(Gtk)]
    private static partial void gtk_window_set_child(nint window, nint child);

    [LibraryImport(Gtk)]
    private static partial void gtk_window_present(nint window);

    [LibraryImport(Gtk)]
    private static partial void gtk_window_destroy(nint window);

    [LibraryImport(Gtk)]
    private static partial nint gtk_box_new(int orientation, int spacing);

    [LibraryImport(Gtk)]
    private static partial void gtk_box_append(nint box, nint child);

    [LibraryImport(Gtk)]
    private static partial nint gtk_drawing_area_new();

    [LibraryImport(Gtk)]
    private static partial nint gtk_builder_new();

    [LibraryImport(Gtk)]
    private static partial nint gtk_widget_get_parent(nint widget);

    [LibraryImport(Gtk)]
    private static partial nint gtk_scale_new_with_range(
        int orientation, double least, double most, double step);

    [LibraryImport(Gtk)]
    private static partial void gtk_range_set_value(nint range, double value);

    [LibraryImport(Gtk)]
    private static partial double gtk_range_get_value(nint range);

    [LibraryImport(GObject)]
    private static partial void g_object_add_weak_pointer(nint instance, nint* location);

    [LibraryImport(GObject)]
    private static partial int g_object_is_floating(nint instance);

    [LibraryImport(GObject)]
    private static partial nint g_object_ref_sink(nint instance);

    [LibraryImport(GObject)]
    private static partial void g_object_unref(nint instance);

    [LibraryImport(GObject, StringMarshalling = StringMarshalling.Utf8)]
    private static partial ulong g_signal_connect_data(
        nint instance, string signal, nint handler, void* data, nint destroy, int flags);

    [LibraryImport(GLib)]
    private static partial int g_main_context_iteration(nint context, int mayBlock);

    [LibraryImport(GLib)]
    private static partial uint g_timeout_add(
        uint milliseconds, delegate* unmanaged<void*, int> function, void* data);
}
