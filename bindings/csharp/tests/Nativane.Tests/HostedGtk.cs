// What the reference shows of GTK4, for HostedTests.cs.
using System;
using System.Runtime.InteropServices;
using Nativane.Gtk;

namespace Nativane.Tests;

// snippet: gtk
internal static unsafe partial class HostedGtk
{
    internal static NativeHost Volume(Ui ui, State<double> volume)
    {
        // Horizontal, from 0 to 100.
        var scale = gtk_scale_new_with_range(0, 0, 100, 1);
        // What happens in the widget comes into the interface through a state.
        Action changed = () => volume.Value = gtk_range_get_value(scale);
        g_signal_connect_data(
            scale, "value-changed", &Changed, GCHandle.ToIntPtr(GCHandle.Alloc(changed)), &Gone, 0);
        return ui.NativeHost().Id("volume").AccessibleLabel("Volume").Width(200)
            .Content(scale)
            // And the state into the widget.
            .Follow(volume, value => gtk_range_set_value(scale, value));
    }

    [UnmanagedCallersOnly]
    private static void Changed(nint scale, nint data) =>
        ((Action)GCHandle.FromIntPtr(data).Target!)();

    // GTK calls it when the widget is gone.
    [UnmanagedCallersOnly]
    private static void Gone(nint data, nint closure) => GCHandle.FromIntPtr(data).Free();

    [LibraryImport("libgtk-4.so.1")]
    private static partial nint gtk_scale_new_with_range(
        int orientation, double least, double most, double step);

    [LibraryImport("libgtk-4.so.1")]
    private static partial double gtk_range_get_value(nint range);

    [LibraryImport("libgtk-4.so.1")]
    private static partial void gtk_range_set_value(nint range, double value);

    [LibraryImport("libgobject-2.0.so.0", StringMarshalling = StringMarshalling.Utf8)]
    private static partial ulong g_signal_connect_data(
        nint instance, string signal, delegate* unmanaged<nint, nint, void> handler, nint data,
        delegate* unmanaged<nint, nint, void> gone, int flags);
}
// end: gtk
