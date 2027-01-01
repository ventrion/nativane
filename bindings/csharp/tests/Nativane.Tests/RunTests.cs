// How an application starts and ends.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class RunTests
{
    public static void It_returns_when_the_last_window_has_closed()
    {
        var order = new List<string>();
        new App(Id).Run(ui =>
        {
            var window = ui.Window().OnClosed(() => order.Add("closed"));
            ui.Post(() => ui.Post(() => window.Close()));
        });
        order.Add("after");
        Check.Lines(["closed", "after"], order);
    }

    public static void Quit_overtakes_what_was_posted()
    {
        var order = new List<string>();
        new App(Id).Run(ui =>
        {
            ui.Window().OnClosed(() => order.Add("closed"));
            ui.Post(() =>
            {
                ui.Quit();
                order.Add("handler");
            });
            ui.Post(() => order.Add("posted"));
        });
        Check.Lines(["handler", "closed"], order);
    }

    public static void An_app_runs_again()
    {
        var app = new App(Id);
        var runs = 0;
        for (var i = 0; i < 2; i++)
        {
            app.Run(ui =>
            {
                ui.Window();
                ui.Post(() => runs++);
                ui.Post(ui.Quit);
            });
        }
        Check.Equal(2, runs);
        // Also after one that was refused.
        Check.Throws<InterfaceException>(() => app.Run(ui => ui.Row().Gap(-1)));
        app.Run(ui =>
        {
            ui.Window();
            ui.Quit();
        });
    }

    public static void It_does_not_run_within_another_one()
    {
        var errors = new List<Exception>();
        var built = 0;
        Run(Outer, errors.Add);
        Check.Equal(0, built);
        Check.Lines(
            ["Button.OnClick", "Signal.Map"],
            errors.Select(error => ((NativaneException)error).Method));
        foreach (var error in errors)
        {
            Check.Contains("an application cannot run inside a handler", error.Message);
        }

        IEnumerable Outer(Ui ui)
        {
            void Inner() => new App(Id).Run(_ => built++);
            var button = ui.Button().OnClick(Inner);
            var count = ui.State(0);
            var text = count.Map(n =>
            {
                if (n > 0)
                {
                    Inner();
                }
                return $"{n}";
            });
            ui.Window().Child(ui.Column().Children(button, ui.Label().Text(text)));
            yield return null;
            Perform(button, "click");
            yield return null;
            count.Value++;
            foreach (var wait in Until(() => errors.Count == 2))
            {
                yield return wait;
            }
        }
    }

    public static void Each_thread_may_have_one()
    {
        var all = Enumerable.Range(0, 3).ToArray();
        var found = new int[all.Length];
        void Count(int at) => new App($"{Id}{at}").Run(ui =>
        {
            var count = ui.State(at);
            ui.Window().Child(ui.Label().Text(count.Map(n => $"{n}")));
            ui.Post(() => count.Value++);
            ui.Post(() =>
            {
                found[at] = count.Value;
                ui.Quit();
            });
        });
        var threads = all.Select(at => new Thread(() => Count(at))).ToArray();
        Array.ForEach(threads, thread => thread.Start());
        Array.ForEach(threads, thread => thread.Join());
        Check.Equal("1 2 3", string.Join(" ", found));
    }

    public static void Reasons_not_to_start_are_thrown()
    {
        static string Reason(string id, Action<Ui> build) =>
            Check.Throws<NativaneException>(() => new App(id).Run(build)).Message;
        Check.Contains("Ui.Window", Reason(Id, _ => { }));
        Check.Contains("org.example.Notes", Reason("notes", ui => ui.Window()));
        Check.Equal(
            "App.Run: the id takes a text, not null", Reason(null!, ui => ui.Window()));
        Check.Throws<ArgumentNullException>(() => new App(Id).Run((Action<Ui>)null!));
        Check.Throws<ArgumentNullException>(() => new App(Id).OnError(null!));
    }

    public static void The_platform_says_what_it_has()
    {
        Run(Asks);

        static IEnumerable Asks(Ui ui)
        {
            ui.Window();
            foreach (var capability in Enum.GetValues<Capability>())
            {
                Check.Equal(Capabilities(ui).Contains($"{capability}"), ui.Has(capability));
            }
            yield break;
        }
    }
}
