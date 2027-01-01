using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;

namespace Nativane;

// Ctrl-C while applications run. .NET would end the process at once, and no handler of
// `OnClosed` could save anything. A program that handles it itself, and so sets `Cancel`, decides
// itself.
//
// .NET calls the last one that has asked for the signal first, but those of
// `Console.CancelKeyPress` all at the place of the first of them, and in their order. So this asks
// in both ways, and the later one of its two calls decides: it has seen what the program has
// set, whether that has asked before `Run` or after it. Only a `PosixSignalRegistration` from
// before is not seen: it is called too, but the applications end all the same.
internal static class Interrupts
{
    private static readonly List<Ui> Running = [];
    private static PosixSignalRegistration? registration;
    private static bool isCalledOnce;
    private static bool isInterrupted;

    internal static void Begin(Ui ui)
    {
        lock (Running)
        {
            Running.Add(ui);
            if (Running.Count == 1)
            {
                isCalledOnce = isInterrupted = false;
                registration = PosixSignalRegistration.Create(
                    PosixSignal.SIGINT, context => context.Cancel |= IsTaken(context.Cancel));
                Console.CancelKeyPress += Pressed;
            }
        }
    }

    internal static void End(Ui ui)
    {
        lock (Running)
        {
            Running.Remove(ui);
            if (Running.Count == 0)
            {
                Console.CancelKeyPress -= Pressed;
                registration?.Dispose();
            }
        }
    }

    private static void Pressed(object? sender, ConsoleCancelEventArgs press)
    {
        if (press.SpecialKey == ConsoleSpecialKey.ControlC)
        {
            press.Cancel |= IsTaken(press.Cancel);
        }
    }

    // Whether the applications end, and not the process.
    private static bool IsTaken(bool isCancelled)
    {
        lock (Running)
        {
            isCalledOnce = !isCalledOnce;
            // The second Ctrl-C ends the process, if something keeps an application from ending,
            // and so does one while the interface is still being built.
            if (isCalledOnce || isCancelled || isInterrupted || !Running.Any(ui => ui.IsBuilt))
            {
                return false;
            }
            isInterrupted = true;
            if (Environment.ExitCode == 0)
            {
                // What a shell expects of a program that was interrupted.
                Environment.ExitCode = 130;
            }
            Running.ForEach(ui => ui.Quit());
            return true;
        }
    }
}
