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
    // Ctrl-Break on Windows.
    private const int Quit = 3;

    // The exit code of a process that Ctrl-C has ended.
    private static readonly string Killed = OperatingSystem.IsWindows()
        ? $"{unchecked((int)0xC000013A)}"
        : "130";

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
        // Nothing is left of the first one that would count with those of the second.
        ["handles two"] = () =>
        {
            Application(ui => ui.Quit());
            Handle(Interrupt, Interrupt);
        },
        ["handles another key"] = () => Handle(Quit, Interrupt),
        ["another one still closes"] = () =>
        {
            using var closing = new ManualResetEventSlim();
            using var goOn = new ManualResetEventSlim();
            var first = new Thread(() => new App(Id).Run(ui =>
            {
                ui.Window().OnClosed(() =>
                {
                    closing.Set();
                    goOn.Wait();
                });
                Press(ui);
            }));
            first.Start();
            closing.Wait();
            Application(Press);
            goOn.Set();
            first.Join();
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
        ["started"] = () =>
        {
            Surroundings.Begin();
            new App(Id).Start(ui =>
            {
                ui.Window().OnClosed(() => Console.WriteLine("closed"));
                Press(ui);
            });
            while (true)
            {
                Surroundings.Pass();
            }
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
        Check.Equal("closed\nreturned\ngoes on\nclosed\nreturned\n0", Output("handles two"));
        Check.Equal("goes on\nclosed\nreturned\n0", Output("handles another key"));
        Check.Equal("seen\nclosed\nreturned\n130", Output("looks"));
    }

    public static void The_second_one_ends_the_process() =>
        Check.Equal($"busy\n{Killed}", Output("twice"));

    public static void While_building_and_after_the_end_it_does_what_it_does_without_us()
    {
        Check.Equal(Killed, Output("while building"));
        Check.Equal($"closed\nreturned\n{Killed}", Output("after the end"));
    }

    public static void It_works_for_the_next_application() =>
        Check.Equal("closed\nreturned\nclosed\nreturned\n130", Output("the next one"));

    // The loop is that of the program, and so is the end.
    [Only(Platform.WithScreen)]
    public static void Beside_the_loop_of_a_program_it_does_what_it_does_without_us() =>
        Check.Equal(Killed, Output("started"));

    [Only(Platform.WithThreads)]
    public static void It_works_for_those_of_several_threads()
    {
        Check.Equal("closed\nreturned\n130", Output("another one still closes"));
        var lines = Output("on two threads").Split('\n');
        Check.Lines(["130", "closed", "closed", "returned", "returned"], lines.Order());
    }

    private static void ListenBefore()
    {
        Console.CancelKeyPress += (_, press) => press.Cancel = true;
        Application(PressAndGoOn);
    }

    // Sends each signal when the program has handled the one before.
    private static void Handle(params int[] signals)
    {
        var handled = 0;
        Ui? running = null;
        Console.CancelKeyPress += (_, press) =>
        {
            press.Cancel = true;
            if (++handled == signals.Length)
            {
                GoOn(running!);
            }
            else
            {
                // Not before this one is done with.
                running!.Post(() => Send(signals[handled]));
            }
        };
        Application(ui =>
        {
            running = ui;
            ui.Post(() => Send(signals[0]));
        });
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
        if (OperatingSystem.IsWindows())
        {
            Check.That(SetConsoleCtrlHandler(0, 0) != 0);
        }
        else
        {
            Signal(Interrupt, 0);
        }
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
    // than the number of this, but on Windows.
    private static string Output(string name)
    {
        var start = new ProcessStartInfo(Environment.ProcessPath!)
        {
            RedirectStandardOutput = true,
            // On Windows, a console of its own, as the keys go to all programs of one.
            CreateNoWindow = true,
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

    private static void SendInterrupt() => Send(Interrupt);

    private static void Send(int signal)
    {
        if (OperatingSystem.IsWindows())
        {
            // CTRL_C_EVENT and CTRL_BREAK_EVENT, to all that have the console.
            Check.That(GenerateConsoleCtrlEvent(signal == Interrupt ? 0u : 1u, 0) != 0);
        }
        else
        {
            Check.That(Kill(Environment.ProcessId, signal) == 0);
        }
    }

    [LibraryImport("kernel32")]
    private static partial int SetConsoleCtrlHandler(nint handler, int isAdded);

    [LibraryImport("kernel32")]
    private static partial int GenerateConsoleCtrlEvent(uint key, uint group);

    [LibraryImport("libc", EntryPoint = "signal")]
    private static partial nint Signal(int signal, nint handler);

    [LibraryImport("libc", EntryPoint = "kill")]
    private static partial int Kill(int process, int signal);
}
