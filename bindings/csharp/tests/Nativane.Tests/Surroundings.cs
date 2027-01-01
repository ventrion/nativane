// The program around a page in the tests, with windows and a loop of its own: that of the platform
// whose widgets the library has.
using System;
using System.Runtime.CompilerServices;
using Nativane.AppKit;
using Nativane.Gtk;
using Nativane.Win32;

namespace Nativane.Tests;

internal static class Surroundings
{
    private static bool hasBegun;

    // Comes before the first window of the program.
    internal static void Begin()
    {
        if (!hasBegun)
        {
            hasBegun = true;
            Of(GtkProgram.Begin, Win32Program.Begin, AppKitProgram.Begin)();
        }
    }

    // One round of the loop of the program, which does not wait for long.
    internal static void Pass() =>
        Of(GtkProgram.Pass, Win32Program.Pass, AppKitProgram.Pass)();

    // Runs something in the next round, outside of every function that Nativane calls.
    internal static void Later(Action run) =>
        Of<Action<Action>>(GtkProgram.Later, Win32Program.Later, AppKitProgram.Later)(run);

    internal static nint Widget(
        this Window window, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Of<Func<Window, string, int, nint>>(
            GtkExtensions.Widget, Win32Extensions.Widget, AppKitExtensions.Widget)(
            window, file, line);

    internal static T Of<T>(T gtk, T win32, T appKit) => OnlyAttribute.Here switch
    {
        Platform.Gtk => gtk,
        Platform.Win32 => win32,
        Platform.AppKit => appKit,
        _ => throw new InvalidOperationException("there is no screen"),
    };

    private static Action Of(Action gtk, Action win32, Action appKit) =>
        Of<Action>(gtk, win32, appKit);
}

// A window of the program.
internal sealed class Around : IDisposable
{
    private nint window = Surroundings.Of<Func<nint>>(
        GtkProgram.Open, Win32Program.Open, AppKitProgram.Open)();

    internal void Put(nint widget) => Surroundings.Of<Action<nint, nint>>(
        GtkProgram.Put, Win32Program.Put, AppKitProgram.Put)(window, widget);

    public void Dispose()
    {
        if (window != 0)
        {
            Surroundings.Of<Action<nint>>(
                GtkProgram.Close, Win32Program.Close, AppKitProgram.Close)(window);
        }
        window = 0;
    }
}
