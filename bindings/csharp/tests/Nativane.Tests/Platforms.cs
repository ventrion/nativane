// The platform whose controls the library shows, and the tests that are not for all.
using System;
using System.Reflection;
using System.Runtime.InteropServices;

namespace Nativane.Tests;

[Flags]
internal enum Platform
{
    // Without a screen.
    Headless = 1,
    Gtk = 2,
    Win32 = 4,
    AppKit = 8,

    // Those on which several threads may each have an application.
    WithThreads = Headless | Win32,
    WithScreen = Gtk | Win32 | AppKit,
}

// Leaves a test out on all other platforms.
[AttributeUsage(AttributeTargets.Method)]
internal sealed class OnlyAttribute(Platform on) : Attribute
{
    internal static readonly Platform Here =
        Has("nva_gtk_window_widget") ? Platform.Gtk
        : Has("nva_win32_window_widget") ? Platform.Win32
        : Has("nva_appkit_window_widget") ? Platform.AppKit
        : Platform.Headless;

    internal static bool Allows(MethodInfo test) =>
        test.GetCustomAttribute<OnlyAttribute>() is not { } only || (only.On & Here) != 0;

    private Platform On => on;

    // Only the library of its own platform has a function.
    private static bool Has(string function) => NativeLibrary.TryGetExport(
        NativeLibrary.Load("nativane_ffi", typeof(OnlyAttribute).Assembly, null), function, out _);
}
