// What goes, and when: with the node, when nothing refers to it any more, or at the end.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

// What an application makes here is made in functions that are not inlined, as a variable keeps
// its object until its function returns.
internal static class LifetimeTests
{
    public static void Signals_that_nobody_uses_any_more_are_released()
    {
        Run(Signals);

        static IEnumerable Signals(Ui ui)
        {
            ui.Window();
            yield return null;
            var handles = new List<ulong>();
            for (var i = 0; i < 1000; i++)
            {
                Make(ui, handles);
            }
            foreach (var wait in UntilCollected(() => handles.All(IsGone)))
            {
                yield return wait;
            }
            // And those after that.
            handles.Clear();
            Make(ui, handles);
            foreach (var wait in UntilCollected(() => handles.All(IsGone)))
            {
                yield return wait;
            }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Make(Ui ui, List<ulong> handles)
        {
            var count = ui.State(0);
            // Its function holds itself, through the variables that both share.
            Signal<int>? derived = null;
            derived = count.Map(n => n < 0 ? derived!.Value : n);
            var both = derived.Combine(count, (a, b) => a + b);
            handles.AddRange([count.Handle, derived.Handle, both.Handle]);
        }
    }

    public static void Those_that_could_not_be_computed_are_released_at_once()
    {
        Run(Signals);

        static IEnumerable Signals(Ui ui)
        {
            ui.Window();
            var count = ui.State(0);
            for (var i = 0; i < 100; i++)
            {
                Check.Throws<TimeoutException>(
                    () => count.Map(int (_) => throw new TimeoutException()));
            }
            // The library gives the lowest place that is free: the last 22 bits.
            Check.Equal(1ul, (count.Map(n => n).Handle - count.Handle) & 0x3fffff);
            yield break;
        }
    }

    public static void The_handler_for_errors_goes_with_the_application()
    {
        Ui? kept = null;
        var handler = Make(ui => kept = ui);
        Collect();
        Check.That(!handler.IsAlive);
        GC.KeepAlive(kept);

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Make(Action<Ui> keep)
        {
            var thing = new Thing();
            new App(Id).OnError(_ => thing.Touch()).Run(ui =>
            {
                keep(ui);
                ui.Window();
                ui.Quit();
            });
            return new WeakReference(thing);
        }
    }

    public static void A_signal_stays_for_as_long_as_something_needs_it()
    {
        Run(Needs);

        static IEnumerable Needs(Ui ui)
        {
            var count = ui.State(1);
            var label = ui.Label();
            ui.Window().Child(label);
            yield return null;
            var unused = new List<ulong>();
            var kept = Make(count, label, unused);
            foreach (var wait in UntilCollected(() => unused.All(IsGone)))
            {
                yield return wait;
            }
            // The application has nothing of what computes either.
            count.Value = 5;
            Check.Equal(12, kept.Value);
            yield return null;
            Check.Equal("String(\"12 6\")", Property(label, "text"));
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static Signal<int> Make(State<int> count, Label label, List<ulong> unused)
        {
            unused.Add(count.Map(n => n).Handle);
            var first = count.Map(n => n + 1);
            var second = first.Map(n => n * 2);
            label.Text(second.Combine(first, (a, b) => $"{a} {b}"));
            return second;
        }
    }

    public static void What_is_replaced_destroyed_or_refused_is_released()
    {
        Run(Replaces, _ => { });

        static IEnumerable Replaces(Ui ui)
        {
            var (button, label) = (ui.Button(), ui.Label());
            ui.Window().Child(ui.Column().Children(button, label));
            yield return null;
            Func<Action>[] steps =
            [
                // Another handler.
                () => () => button.OnClick(() => { }),
                // The node goes.
                () => () => button.Destroy(),
                // The call is refused, as there is no node any more.
                () => () => { },
            ];
            foreach (var step in steps)
            {
                var gone = Listen(button);
                step()();
                foreach (var wait in UntilCollected(() => !gone.IsAlive))
                {
                    yield return wait;
                }
            }
            // A property that was bound.
            var bound = Bind(ui, label);
            Collect();
            Check.That(bound.IsAlive);
            label.Text("a value");
            foreach (var wait in UntilCollected(() => !bound.IsAlive))
            {
                yield return wait;
            }
            // A function that was posted.
            var posted = Post(ui);
            foreach (var wait in UntilCollected(() => !posted.IsAlive))
            {
                yield return wait;
            }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Listen(Button button)
        {
            var thing = new Thing();
            button.OnClick(thing.Touch);
            return new WeakReference(thing);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Bind(Ui ui, Label label)
        {
            var thing = new Thing();
            label.Text(ui.State(0).Map(_ => $"{thing}"));
            return new WeakReference(thing);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Post(Ui ui)
        {
            var thing = new Thing();
            ui.Post(thing.Touch);
            return new WeakReference(thing);
        }
    }

    public static void Nothing_keeps_an_application_that_has_ended()
    {
        var things = new List<WeakReference>();
        var signals = new List<object>();
        Make(things, signals);
        Gone(things);
        // Signals of it may stay, and go later without a word.
        signals.Clear();
        Collect();

        things.Clear();
        Fail(things);
        Gone(things);

        static void Gone(List<WeakReference> things)
        {
            for (var tries = 0; things.Any(thing => thing.IsAlive); tries++)
            {
                Check.That(tries < 100);
                Collect();
            }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Make(List<WeakReference> things, List<object> signals)
        {
            new App(Id).OnError(_ => things.Clear()).Run(ui =>
            {
                var thing = new Thing();
                var count = ui.State(0);
                var text = count.Map(n => $"{n} {thing}");
                var window = ui.Window();
                // Each holds the interface, and so itself.
                window.OnClosed(() => GC.KeepAlive((ui, window, text)));
                window.Child(ui.Button().Text(text).OnClick(thing.Touch));
                // Never put into anything, and never run.
                ui.Button().OnClick(() => window.Close());
                ui.Post(() => ui.Post(() =>
                {
                    ui.Quit();
                    ui.Post(thing.Touch);
                }));
                things.AddRange([new(thing), new(window)]);
                signals.Add(count);
            });
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Fail(List<WeakReference> things) =>
            Check.Throws<TimeoutException>(() => new App(Id).Run((Action<Ui>)(ui =>
            {
                var thing = new Thing();
                things.AddRange([new(thing), new(ui)]);
                ui.Window().Child(ui.Button().OnClick(() => GC.KeepAlive((ui, thing))));
                throw new TimeoutException();
            })));
    }

    // The collector moves what lives, and its finalizers run on a thread of their own.
    public static void Nothing_is_lost_while_the_collector_runs()
    {
        using var isOver = new ManualResetEventSlim();
        var collector = new Thread(() =>
        {
            while (!isOver.Wait(1))
            {
                GC.Collect();
            }
        });
        collector.Start();
        try
        {
            Run(Clicks);
        }
        finally
        {
            isOver.Set();
            collector.Join();
        }

        static IEnumerable Clicks(Ui ui)
        {
            const int clicks = 300;
            var count = ui.State(0);
            var label = ui.Label().Text(count.Map(n => $"{n}"));
            var button = ui.Button().OnClick(() => count.Value++);
            ui.Window().Child(ui.Column().Children(label, button));
            yield return null;
            for (var i = 0; i < clicks; i++)
            {
                count.Map(n => n).Map(n => n);
                Perform(button, "click");
                yield return null;
            }
            Check.Equal($"String(\"{clicks}\")", Property(label, "text"));
        }
    }

    private sealed class Thing
    {
        internal void Touch()
        {
        }
    }
}
