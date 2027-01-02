// A program without a console, as one with windows is.
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;

namespace Nativane.Tests;

internal static partial class ConsoleTests
{
    public static void An_application_runs_and_ends()
    {
        Check.Equal(0, GetConsoleWindow());
        Support.OnThread(() => Check.Equal(0, Alone()));
        Check.Equal(0, Environment.ExitCode);
    }

    // As the user starts it, so that nobody reads what it prints.
    public static void Nor_does_it_need_an_output()
    {
        using var process = Process.Start(new ProcessStartInfo(Environment.ProcessPath!, "alone")
        {
            UseShellExecute = true,
        })!;
        var hasEnded = process.WaitForExit(20_000);
        if (!hasEnded)
        {
            process.Kill();
        }
        Check.That(hasEnded);
        Check.Equal(0, process.ExitCode);
    }

    // Returns what the process does.
    internal static int Alone()
    {
        var closed = 0;
        new App(Support.Id).Run(ui =>
        {
            ui.Window().OnClosed(() => closed++);
            // It is printed.
            ui.Post(() => throw new TimeoutException("expected"));
            ui.Post(ui.Quit);
        });
        return closed == 1 ? 0 : 4;
    }

    [LibraryImport("kernel32")]
    private static partial nint GetConsoleWindow();
}
