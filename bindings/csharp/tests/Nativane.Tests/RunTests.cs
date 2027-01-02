// How an application starts and ends.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;
using static Nativane.Tests.Surroundings;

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

    [Only(Platform.WithThreads)]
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

    // Not in a handler, but in a function that the loop calls. Not on macOS, by a fault of the
    // library: the end of the inner one also stops the loop of the outer one, as `NSApplication`
    // has only one state for both, and the outer one then sleeps until an event comes.
    [Only(Platform.Gtk | Platform.Win32)]
    public static void An_application_runs_in_the_loop_of_another()
    {
        var order = new List<string>();
        new App(Id).Run(outer =>
        {
            outer.Window().OnClosed(() => order.Add("outer"));
            Later(() =>
            {
                new App("dev.nativane.Inner").Run(inner =>
                {
                    inner.Window().OnClosed(() => order.Add("inner"));
                    inner.Post(inner.Quit);
                });
                outer.Quit();
            });
        });
        Check.Lines(["inner", "outer"], order);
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
        Check.Throws<ArgumentNullException>(
            () => new App(Id).OnError((Action<NativaneException>)null!));
    }

    public static void Nothing_of_an_application_that_has_ended_goes_into_another_one()
    {
        State<string>? name = null;
        Signal<string>? text = null;
        Label? label = null;
        Run(Ends);
        const string why = "this belongs to an application that has ended";
        var first = 0;
        var errors = Wrong(ui => Uses(ui));
        Check.Lines(Expected(), Places(errors, first));
        foreach (var error in errors)
        {
            Check.Equal(why, ((NativaneException)error).Reason);
        }
        var later = new List<Exception>();
        Run(Handler, later.Add);
        Check.Lines(Expected(), Places(later, first));

        IEnumerable Ends(Ui ui)
        {
            (name, label) = (ui.State("a"), ui.Label());
            text = name.Map(value => value);
            ui.Window();
            yield break;
        }

        void Uses(Ui ui)
        {
            var own = ui.State(1);
            first = Line(1);
            ui.Label().Text(name!);
            ui.Label().Text(text!);
            ui.Column().Child(label!);
            Check.Equal("1a", own.Combine(name!, (a, b) => $"{a}{b}").Value);
            Check.Equal("a1", name!.Combine(own, (a, b) => $"{a}{b}").Value);
            // That is a call of the one that has ended.
            name!.Map(value => value);
        }

        IEnumerable Handler(Ui ui)
        {
            ui.Window();
            yield return null;
            Uses(ui);
        }

        static string[] Expected() =>
        [
            "Label.Text 0", "Label.Text 1", "Column.Child 2", "Signal.Combine 3",
            "Signal.Combine 4",
        ];
    }
}
