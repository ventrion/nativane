// The rating for C#: the file in C or Objective-C, as a library beside the program.
//
// On Linux:
//
//     cc -shared -fPIC -O2 stars_gtk.c -o libstars.so $(pkg-config --cflags --libs gtk4) -lm
//
// On Windows, from a command prompt for developers, and on macOS:
//
//     cl /LD /O2 stars_win32.c /link /EXPORT:stars_new /EXPORT:stars_show
//     clang -dynamiclib -fobjc-arc -O2 stars_appkit.m -o libstars.dylib -framework AppKit
using System;
using System.Runtime.InteropServices;
using Nativane;
using Nativane.AppKit;
using Nativane.Gtk;
using Nativane.Win32;

// snippet: wrapper
internal sealed unsafe partial class Stars
{
    // A GtkWidget, an HWND or an NSView.
    private readonly nint widget;

    // `onChange` is called when the user has changed the value, and lives as long as the
    // control. C cannot hold a function of .NET, so it gets a handle for it.
    internal Stars(string name, Action<int> onChange) =>
        widget = stars_new(name, &Changed, GCHandle.ToIntPtr(GCHandle.Alloc(onChange)), &Freed);

    internal NativeHost PutInto(NativeHost host) =>
        OperatingSystem.IsWindows() ? Win32Extensions.Content(host, widget)
        : OperatingSystem.IsMacOS() ? AppKitExtensions.Content(host, widget)
        : GtkExtensions.Content(host, widget);

    // Shows a value, without a call of `onChange`.
    internal void Show(int value) => stars_show(widget, value);

    // Says whether the user can change it.
    internal void Enable(bool isEnabled) => stars_enable(widget, isEnabled ? 1 : 0);

    [UnmanagedCallersOnly]
    private static void Changed(nint data, int value) =>
        ((Action<int>)GCHandle.FromIntPtr(data).Target!)(value);

    [UnmanagedCallersOnly]
    private static void Freed(nint data) => GCHandle.FromIntPtr(data).Free();

    [LibraryImport("stars", StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint stars_new(
        string name, delegate* unmanaged<nint, int, void> onChange, nint data,
        delegate* unmanaged<nint, void> freeData);

    [LibraryImport("stars")]
    private static partial void stars_show(nint stars, int value);

    [LibraryImport("stars")]
    private static partial void stars_enable(nint stars, int isEnabled);
}
// end: wrapper
