// The crystal for C#: the file in C or Objective-C, as a library beside the program.
//
// On Linux:
//
//     cc -shared -fPIC -O2 solid_gtk.c -o libsolid.so $(pkg-config --cflags --libs gtk4 epoxy) -lm
//
// For Windows and macOS the commands are in solid_library.py.
using System;
using System.Runtime.InteropServices;
using Nativane;
using Nativane.AppKit;
using Nativane.Gtk;
using Nativane.Win32;

// snippet: library
internal sealed unsafe partial class Solid
{
    // A GtkWidget, an HWND or an NSView.
    private readonly nint widget;

    // `onTurn` is called when it has been turned, by the user or by itself, and lives as long as
    // that. C cannot hold a function of .NET, so it gets a handle for it.
    internal Solid(string name, Action<double> onTurn) =>
        widget = solid_new(name, &Turned, GCHandle.ToIntPtr(GCHandle.Alloc(onTurn)), &Freed);

    internal NativeHost PutInto(NativeHost host) =>
        OperatingSystem.IsWindows() ? Win32Extensions.Content(host, widget)
        : OperatingSystem.IsMacOS() ? AppKitExtensions.Content(host, widget)
        : GtkExtensions.Content(host, widget);

    // Shows an angle in degrees, without a call of `onTurn`.
    internal void Show(double angle) => solid_show(widget, angle);

    // Each part of the color is between 0 and 1.
    internal void Paint((float Red, float Green, float Blue) color) =>
        solid_paint(widget, color.Red, color.Green, color.Blue);

    // Says whether it turns by itself.
    internal void Turn(bool isOn) => solid_turn(widget, isOn ? 1 : 0);

    [UnmanagedCallersOnly]
    private static void Turned(nint data, double angle) =>
        ((Action<double>)GCHandle.FromIntPtr(data).Target!)(angle);

    [UnmanagedCallersOnly]
    private static void Freed(nint data) => GCHandle.FromIntPtr(data).Free();

    [LibraryImport("solid", StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint solid_new(
        string name, delegate* unmanaged<nint, double, void> onTurn, nint data,
        delegate* unmanaged<nint, void> freeData);

    [LibraryImport("solid")]
    private static partial void solid_show(nint solid, double angle);

    [LibraryImport("solid")]
    private static partial void solid_paint(nint solid, float red, float green, float blue);

    [LibraryImport("solid")]
    private static partial void solid_turn(nint solid, int isOn);
}
// end: library
