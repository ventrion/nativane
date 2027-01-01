// Ctrl-C, in a program of its own each time: this one, with the name of the function that it is
// to run.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static partial class InterruptTests
{
    private const int Interrupt = 2;

    private static readonly Dictionary<string, Action> Programs = new()
    {
        ["ends"] = () => Application(Press),
        ["sets a code"] = () =>
        {
            Environment.ExitCode = 3;
            Application(Press);
        },
        ["listens before"] = ListenBefore,
        ["listens after"] = ListenAfter,
        // What an application before it has left would decide too early.
        ["listens before the next one"] = () =>
        {
            Application(ui => ui.Quit());
            ListenBefore();
        },
        ["listens after the start of the next one"] = () =>
        {
            Application(ui => ui.Quit());
            ListenAfter();
        },
        ["registers after"] = () => Application(ui =>
        {
            registration = PosixSignalRegistration.Create(PosixSignal.SIGINT, press =>
            {
                press.Cancel = true;
                GoOn(ui);
            });
            ui.Post(SendInterrupt);
        }),
        // It may look, and leaves the rest to us.
        ["looks"] = () =>
        {
            Console.CancelKeyPress += (_, _) => Console.WriteLine("seen");
            Application(Press);
        },
        ["twice"] = () => Application(ui => ui.Post(() =>
        {
            SendInterrupt();
            Check.That(SpinWait.SpinUntil(() => Environment.ExitCode == 130, 10_000));
            Console.WriteLine("busy");
            SendInterrupt();
            Thread.Sleep(Timeout.Infinite);
        })),
        ["while building"] = () => Application(_ =>
        {
            SendInterrupt();
            Thread.Sleep(Timeout.Infinite);
        }),
        ["after the end"] = () =>
        {
            Application(ui => ui.Post(ui.Quit));
            SendInterrupt();
            Thread.Sleep(Timeout.Infinite);
        },
        ["the next one"] = () =>
        {
            Application(Press);
            Application(Press);
        },
        ["on two threads"] = () =>
        {
            using var both = new Barrier(3);
            var threads = Enumerable.Range(0, 2).Select(_ => new Thread(
                () => Application(ui => ui.Post(() => both.SignalAndWait())))).ToArray();
            Array.ForEach(threads, thread => thread.Start());
            both.SignalAndWait();
            SendInterrupt();
            Array.ForEach(threads, thread => thread.Join());
        },
    };

    private static PosixSignalRegistration? registration;

    public static void It_ends_the_application_as_quit_does() =>
        Check.Equal("closed\nreturned\n130", Output("ends"));

    public static void A_code_that_the_program_has_set_stays() =>
        Check.Equal("closed\nreturned\n3", Output("sets a code"));

    public static void A_program_that_handles_it_decides_itself()
    {
        foreach (var name in new[] { "listens before", "listens after", "registers after" })
        {
            Check.Equal("goes on\nclosed\nreturned\n0", Output(name));
        }
        foreach (var name in new[]
            { "listens before the next one", "listens after the start of the next one" })
        {
            Check.Equal("closed\nreturned\ngoes on\nclosed\nreturned\n0", Output(name));
        }
        Check.Equal("seen\nclosed\nreturned\n130", Output("looks"));
    }

    public static void The_second_one_ends_the_process() =>
        Check.Equal("busy\n130", Output("twice"));

    public static void While_building_and_after_the_end_it_does_what_it_does_without_us()
    {
        Check.Equal("130", Output("while building"));
        Check.Equal("closed\nreturned\n130", Output("after the end"));
    }

    public static void It_works_for_each_application()
    {
        Check.Equal("closed\nreturned\nclosed\nreturned\n130", Output("the next one"));
        var lines = Output("on two threads").Split('\n');
        Check.Lines(["130", "closed", "closed", "returned", "returned"], lines.Order());
    }

    private static void ListenBefore()
    {
        Console.CancelKeyPress += (_, press) => press.Cancel = true;
        Application(PressAndGoOn);
    }

    private static void ListenAfter() => Application(ui =>
    {
        Console.CancelKeyPress += (_, press) => press.Cancel = true;
        PressAndGoOn(ui);
    });

    // Runs a program of those above, if there is such a name.
    internal static bool Runs(string name)
    {
        if (!Programs.TryGetValue(name, out var program))
        {
            return false;
        }
        // A shell starts what runs beside it without the signal, and that is inherited.
        Signal(Interrupt, 0);
        program();
        return true;
    }

    private static void Application(Action<Ui> build)
    {
        new App(Id).Run(ui =>
        {
            ui.Window().OnClosed(() => Console.WriteLine("closed"));
            build(ui);
        });
        Console.WriteLine("returned");
    }

    private static void Press(Ui ui) => ui.Post(SendInterrupt);

    // The application is still there when the signal has been handled.
    private static void PressAndGoOn(Ui ui)
    {
        Console.CancelKeyPress += (_, _) => GoOn(ui);
        ui.Post(SendInterrupt);
    }

    // `Quit` would overtake it.
    private static void GoOn(Ui ui) => ui.Post(() => ui.Post(() =>
    {
        Console.WriteLine("goes on");
        ui.Quit();
    }));

    // What it prints, and its exit code. That of a process that a signal has ended is 128 more
    // than the number of this.
    private static string Output(string name)
    {
        var start = new ProcessStartInfo(Environment.ProcessPath!)
        {
            RedirectStandardOutput = true,
        };
        // `dotnet` runs the file of the program.
        if (!Environment.ProcessPath!.Contains("Nativane.Tests"))
        {
            start.ArgumentList.Add(Environment.GetCommandLineArgs()[0]);
        }
        start.ArgumentList.Add(name);
        using var process = Process.Start(start)!;
        using var limit = new Timer(_ => process.Kill(), null, 20_000, Timeout.Infinite);
        var text = process.StandardOutput.ReadToEnd().ReplaceLineEndings("\n");
        process.WaitForExit();
        return $"{text}{process.ExitCode}";
    }

    private static void SendInterrupt() => Check.That(Kill(Environment.ProcessId, Interrupt) == 0);

    [LibraryImport("libc", EntryPoint = "signal")]
    private static partial nint Signal(int signal, nint handler);

    [LibraryImport("libc", EntryPoint = "kill")]
    private static partial int Kill(int process, int signal);
}
