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
//
// With `Console.CancelKeyPress` .NET writes `ESC[?1h ESC=` to a terminal. That is the price of seeing
// what the program has set.
internal static class Interrupts
{
    private static readonly List<Ui> Running = [];

    // Those that have been told to end, and are still at it.
    private static readonly HashSet<Ui> Interrupted = [];
    private static PosixSignalRegistration? registration;

    // In how many ways this has asked, and how many times it has begun to.
    private static int ways;
    private static int round;

    // How many calls have come for the present signal, in this round. All for one come on one
    // thread, and the next signal may come on another one meanwhile.
    [ThreadStatic]
    private static (int Round, int Count) calls;

    internal static void Begin(Ui ui)
    {
        lock (Running)
        {
            Running.Add(ui);
            if (Running.Count == 1)
            {
                round++;
                ways = Try(() => registration = PosixSignalRegistration.Create(
                    PosixSignal.SIGINT, context => context.Cancel |= IsTaken(context.Cancel)));
                ways += Try(() => Console.CancelKeyPress += Pressed);
            }
        }
    }

    internal static void End(Ui ui)
    {
        lock (Running)
        {
            Running.Remove(ui);
            Interrupted.Remove(ui);
            if (Running.Count == 0)
            {
                Try(() => Console.CancelKeyPress -= Pressed);
                Try(() => registration?.Dispose());
                registration = null;
            }
        }
    }

    // There may be no console. An application does not need Ctrl-C to run, nor to end.
    // Returns 1 if it has worked.
    private static int Try(Action ask)
    {
        try
        {
            ask();
            return 1;
        }
        catch (Exception)
        {
            return 0;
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
            calls = (round, calls.Round == round ? calls.Count + 1 : 1);
            if (calls.Count < ways)
            {
                return false;
            }
            calls.Count = 0;
            // The second Ctrl-C ends the process, if something keeps an application from ending,
            // and so does one while the interface is still being built.
            var all = Running.Where(ui => ui.IsBuilt && !Interrupted.Contains(ui)).ToList();
            if (isCancelled || all.Count == 0)
            {
                return false;
            }
            if (Environment.ExitCode == 0)
            {
                // What a shell expects of a program that was interrupted.
                Environment.ExitCode = 130;
            }
            foreach (var ui in all)
            {
                Interrupted.Add(ui);
                ui.Quit();
            }
            return true;
        }
    }
}
