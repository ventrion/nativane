// `App.Start`: a page of Nativane in a program with windows and a loop of its own.
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using static Nativane.Tests.Support;
using static Nativane.Tests.Surroundings;

namespace Nativane.Tests;

internal static class StartTests
{
    private static int Thread => Environment.CurrentManagedThreadId;

    // A page with a button, and what becomes of it.
    private sealed class Page
    {
        internal readonly List<NativaneException> Errors = [];
        private Button? button;

        internal App App { get; }

        internal Ui? Ui { get; private set; }

        internal Window? Window { get; private set; }

        // The context while the interface was built.
        internal SynchronizationContext? BuiltWith { get; private set; }

        internal int Clicks { get; private set; }

        internal int Closed { get; private set; }

        internal Action? Act { get; set; }

        internal Func<Task>? ActLater { get; set; }

        internal Page() => App = new App("org.example.Page").OnError(Errors.Add);

        internal Running Start(Around around)
        {
            Begin();
            return App.Start(ui =>
            {
                Ui = ui;
                BuiltWith = SynchronizationContext.Current;
                button = ui.Button().Text("Save").OnClick(() =>
                {
                    Clicks++;
                    Act?.Invoke();
                    return ActLater?.Invoke() ?? Task.CompletedTask;
                });
                Window = ui.Window().Child(button).OnClosed(() => Closed++);
                var widget = Window.Widget();
                Check.That(widget != 0);
                Check.Equal(widget, Window.Widget());
                around.Put(widget);
            });
        }

        // Once the page is on the screen.
        internal void Click([CallerLineNumber] int line = 0)
        {
            var before = Clicks;
            LoopUntil(() => Library.TryPerform(button!, "click"), line);
            LoopUntil(() => Clicks > before, line);
        }
    }

    // Goes on with the loop of the program.
    internal static void LoopUntil(Func<bool> isThere, [CallerLineNumber] int line = 0)
    {
        var watch = Stopwatch.StartNew();
        while (!isThere())
        {
            Check.That(watch.Elapsed.TotalSeconds < 10, "it does not come", line);
            Pass();
        }
    }

    [Only(Platform.Headless)]
    public static void Without_a_screen_it_does_not_start()
    {
        var error = Check.Throws<NativaneException>(() => new App(Id).Start(ui => ui.Window()));
        Check.Equal("App.Start", error.Method);
        Check.Contains("no program with windows to be a part of", error.Message);
        // Nothing is left of it.
        new App(Id).Run(ui =>
        {
            ui.Window();
            ui.Quit();
        });
    }

    [Only(Platform.WithScreen)]
    public static void It_ends_from_either_side()
    {
        Begin();
        using var around = new Around();
        var page = new Page();
        var running = page.Start(around);
        Check.That(running.IsRunning);
        page.Click();
        running.Quit();
        Check.Equal(1, page.Closed);
        Check.That(!running.IsRunning);
        running.Quit();
        Check.Equal(1, page.Closed);
        Check.That(!page.Ui!.Post(() => { }));
        // Nor do other calls do or say anything.
        page.Ui.Label().Text("late");
        Check.Equal(0, page.Window!.Widget());

        // The window around first, and nobody has the handle.
        var other = new Page();
        other.Start(around);
        Collect();
        other.Click();
        Check.Equal(0, other.Closed);
        around.Dispose();
        LoopUntil(() => other.Closed == 1);
        LoopUntil(() => !other.Ui!.Post(() => { }));
        Check.Equal(0, page.Errors.Count + other.Errors.Count);
    }

    [Only(Platform.WithScreen)]
    public static void It_ends_after_the_handler_that_quits_and_from_another_thread()
    {
        Begin();
        using var around = new Around();
        var page = new Page();
        var (running, isLater) = (page.Start(around), false);
        page.Act = () =>
        {
            running.Quit();
            isLater = running.IsRunning && page.Closed == 0;
        };
        page.Click();
        LoopUntil(() => !running.IsRunning);
        Check.That(isLater);
        Check.Equal(1, page.Closed);

        var other = new Page();
        running = other.Start(around);
        OnThread(() => Check.Equal(0, other.Window!.Widget()));
        LoopUntil(() => other.Errors.Count == 1);
        Check.Contains("Window.Widget: this is another thread", other.Errors[0].Message);
        OnThread(running.Quit);
        LoopUntil(() => !running.IsRunning);
        Check.Equal(1, other.Closed);
    }

    [Only(Platform.WithScreen)]
    public static void What_cannot_start_is_thrown()
    {
        Begin();
        var first = 0;
        var wrong = Check.Throws<InterfaceException>(() => new App(Id).Start(ui =>
        {
            first = Line(1);
            var window = ui.Window().Child(ui.Label());
            window.Child(ui.Label());
        }));
        Check.Lines(["Window.Child 1"], Places(wrong.InnerExceptions, first));
        static NativaneException Reason(string id, Action<Ui> build) =>
            Check.Throws<NativaneException>(() => new App(id).Start(build));
        Check.Contains("App.Start: ", Reason(Id, _ => { }).Message);
        Check.Contains("Ui.Window", Reason(Id, _ => { }).Message);
        Check.Contains("org.example.Notes", Reason("notes", ui => ui.Window()).Message);
        Check.Equal(
            "App.Start: the id takes a text, not null", Reason(null!, ui => ui.Window()).Message);
        Check.Throws<ArgumentNullException>(() => new App(Id).Start((Action<Ui>)null!));

        // What it has made goes with it.
        Ui? made = null;
        Check.Throws<TimeoutException>(() => new App(Id).Start((Action<Ui>)(ui =>
        {
            made = ui;
            ui.Window().Widget();
            throw new TimeoutException();
        })));
        Check.That(!made!.Post(() => { }));
        Check.That(SynchronizationContext.Current is null);
    }

    [Only(Platform.WithScreen)]
    public static void An_exception_of_a_handler_goes_to_the_handler_for_errors()
    {
        Begin();
        using var around = new Around();
        var page = new Page();
        var running = page.Start(around);
        page.Act = () => throw new TimeoutException();
        page.Click();
        Check.That(page.Errors is [{ Method: "Button.OnClick", InnerException: TimeoutException }]);
        // That of an `async void` method is the fault of no call.
        page.Act = Fails;
        page.Click();
        LoopUntil(() => page.Errors.Count == 2);
        Check.Equal("App.Start: TimeoutException: later", page.Errors[1].Message);
        // The page goes on.
        page.Act = null;
        page.Click();
        Check.That(running.IsRunning);
        running.Quit();

        static async void Fails()
        {
            await Task.Yield();
            throw new TimeoutException("later");
        }
    }

    [Only(Platform.WithScreen)]
    public static void A_widget_is_there_only_before_its_first_turn()
    {
        Begin();
        using var around = new Around();
        using var second = new Around();
        var page = new Page();
        var running = page.Start(around);
        Window? window = null;
        var hasClosed = false;
        page.Act = () =>
        {
            Check.That(page.Window!.Widget() != 0);
            window = page.Ui!.Window().Child(page.Ui.Label()).OnClosed(() => hasClosed = true);
            second.Put(window.Widget());
            window.Close();
        };
        page.Click();
        LoopUntil(() => hasClosed);
        Check.Equal(0, page.Errors.Count);
        page.Act = null;
        var first = Line(1);
        Check.Equal(0, window!.Widget());
        Check.Lines(["Window.Widget 0"], Places(page.Errors, first));
        running.Quit();

        // One that was not asked for is shown by the library itself.
        var errors = new List<Exception>();
        Window? shown = null;
        running = new App(Id).OnError(errors.Add)
            .Start(ui => shown = ui.Window().Child(ui.Label()));
        first = Line(1);
        Check.Equal(0, shown!.Widget());
        Check.Lines(["Window.Widget 0"], Places(errors, first));
        running.Quit();
    }

    [Only(Platform.WithScreen)]
    public static void There_may_be_several()
    {
        Begin();
        using var around = new Around();
        using var beside = new Around();
        var (first, second) = (new Page(), new Page());
        Running? other = null;
        // In a handler of another one.
        first.Act = () => other = second.Start(beside);
        var one = first.Start(around);
        first.Click();
        first.Act = null;
        second.Click();
        NativaneException? refused = null;
        second.Act = () => refused = Check.Throws<NativaneException>(
            () => new App(Id).Run(ui => ui.Window()));
        second.Click();
        Check.Contains("cannot run inside a handler", refused!.Message);
        second.Act = one.Quit;
        second.Click();
        LoopUntil(() => !one.IsRunning);
        Check.Equal(1, first.Closed);
        Check.Equal(0, second.Closed);
        Check.That(other!.IsRunning);
        other.Quit();
        Check.Equal(1, second.Closed);
    }

    [Only(Platform.WithScreen)]
    public static void An_await_goes_on_with_the_thread_of_the_application()
    {
        Begin();
        using var around = new Around();
        using var beside = new Around();
        var (page, other) = (new Page(), new Page());
        var running = page.Start(around);
        Check.That(SynchronizationContext.Current is null);
        var (own, threads) = (Thread, new List<int>());
        var contexts = new List<SynchronizationContext?>();
        page.ActLater = async () =>
        {
            contexts.Add(SynchronizationContext.Current);
            await Task.Delay(1);
            threads.Add(Thread);
            contexts.Add(SynchronizationContext.Current);
            await Task.Run(() => { });
            threads.Add(Thread);
        };
        page.Click();
        // For what the program itself awaits there is none, as before.
        Check.That(SynchronizationContext.Current is null);
        LoopUntil(() =>
        {
            Check.That(SynchronizationContext.Current is null);
            return threads.Count == 2;
        });
        Check.Lines([$"{own}", $"{own}"], threads.Select(one => $"{one}"));
        Check.That(contexts[0] is not null && ReferenceEquals(contexts[0], contexts[1]));

        // One that is started in a handler of the other has its own, and leaves that.
        Running? second = null;
        page.ActLater = null;
        page.Act = () =>
        {
            second = other.Start(beside);
            contexts.Add(SynchronizationContext.Current);
            Check.That(other.BuiltWith is not null);
            Check.That(!ReferenceEquals(contexts[0], other.BuiltWith));
        };
        page.Click();
        Check.That(ReferenceEquals(contexts[0], contexts[2]));
        other.Act = () => contexts.Add(SynchronizationContext.Current);
        other.Click();
        Check.That(ReferenceEquals(other.BuiltWith, contexts[3]));
        Check.Equal(0, page.Errors.Count);
        running.Quit();
        second!.Quit();
    }

    [Only(Platform.WithScreen)]
    public static void The_handler_for_errors_and_what_computes_have_the_context_too()
    {
        Begin();
        var contexts = new List<SynchronizationContext?>();
        void Look() => contexts.Add(SynchronizationContext.Current);
        State<int>? count = null;
        Label? label = null;
        var running = new App(Id).OnError(_ => Look()).Start(ui =>
        {
            Look();
            count = ui.State(0);
            label = ui.Label().Text(count.Map(n =>
            {
                Look();
                return $"{n}";
            }));
            ui.Window().Child(label);
        });
        // The program itself calls these, and no handler.
        count!.Value = 1;
        LoopUntil(() => contexts.Count == 3);
        label!.Width(-1);
        Check.Equal(4, contexts.Count);
        Check.That(contexts[0] is not null);
        Check.That(contexts.All(context => ReferenceEquals(context, contexts[0])));
        Check.That(SynchronizationContext.Current is null);
        running.Quit();
    }

    // As Windows Forms and WPF have one.
    private sealed class OfTheProgram : SynchronizationContext
    {
        internal readonly ConcurrentQueue<Action> Waiting = new();

        public override void Post(SendOrPostCallback run, object? state) =>
            Waiting.Enqueue(() => run(state));
    }

    [Only(Platform.WithScreen)]
    public static void The_context_of_the_program_stays()
    {
        Begin();
        using var around = new Around();
        var page = new Page();
        var mine = new OfTheProgram();
        var (own, seen) = (Thread, new List<string>());
        void Look(string when)
        {
            Check.Equal(own, Thread);
            Check.That(ReferenceEquals(mine, SynchronizationContext.Current), when);
            seen.Add(when);
        }
        SynchronizationContext.SetSynchronizationContext(mine);
        try
        {
            var running = page.Start(around);
            Look("started");
            page.ActLater = async () =>
            {
                Look("handler");
                await Task.Delay(1);
                Look("after");
            };
            page.Click();
            Look("loop");
            LoopUntil(() => !mine.Waiting.IsEmpty);
            Check.Lines(["started", "handler", "loop"], seen);
            Check.That(mine.Waiting.TryDequeue(out var run));
            run!();
            Check.Equal("after", seen[^1]);

            // Also after the end.
            var gate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            page.ActLater = async () =>
            {
                await gate.Task;
                Look("rest");
            };
            page.Click();
            running.Quit();
            Look("ended");
            gate.SetResult();
            LoopUntil(() => !mine.Waiting.IsEmpty);
            Check.That(mine.Waiting.TryDequeue(out run));
            run!();
            Check.Equal("rest", seen[^1]);
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(null);
        }
    }

    // An `await` takes one of the base class for none.
    [Only(Platform.WithScreen)]
    public static void One_of_the_base_class_is_none()
    {
        Begin();
        using var around = new Around();
        var page = new Page();
        var (own, after) = (Thread, 0);
        var mine = new SynchronizationContext();
        SynchronizationContext.SetSynchronizationContext(mine);
        try
        {
            var running = page.Start(around);
            page.ActLater = async () =>
            {
                await Task.Delay(1);
                after = Thread;
            };
            page.Click();
            LoopUntil(() => after != 0);
            Check.Equal(own, after);
            Check.That(ReferenceEquals(mine, SynchronizationContext.Current));
            running.Quit();
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(null);
        }
    }

    // As Windows Forms does with its first control, which a handler may make.
    [Only(Platform.WithScreen)]
    public static void One_that_a_handler_sets_stays()
    {
        Begin();
        using var around = new Around();
        var page = new Page();
        var mine = new OfTheProgram();
        var running = page.Start(around);
        page.Act = () => SynchronizationContext.SetSynchronizationContext(mine);
        try
        {
            page.Click();
            Check.That(ReferenceEquals(mine, SynchronizationContext.Current));
            running.Quit();
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(null);
        }
    }

    // On the pool, as the loop need not go on.
    [Only(Platform.WithScreen)]
    public static void What_follows_an_await_runs_after_the_end_on_the_pool()
    {
        Begin();
        using var around = new Around();
        var page = new Page();
        var gate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        Task? rest = null;
        page.ActLater = () => rest = Waits();
        var running = page.Start(around);
        page.Click();
        running.Quit();
        gate.SetResult();
        Check.That(rest!.Wait(10_000));

        async Task Waits()
        {
            await gate.Task;
            Check.That(System.Threading.Thread.CurrentThread.IsThreadPoolThread);
        }
    }

    [Only(Platform.WithScreen)]
    public static void Nothing_is_left_of_it_after_the_end()
    {
        Begin();
        using var around = new Around();
        var left = Runs(around);
        LoopUntil(() =>
        {
            Collect();
            return !left.Any(one => one.IsAlive);
        });

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference[] Runs(Around around)
        {
            var page = new Page();
            var running = page.Start(around);
            page.Click();
            running.Quit();
            return [new(page), new(page.Ui)];
        }
    }

    [Only(Platform.WithScreen)]
    public static void Nothing_is_left_of_one_that_does_not_start()
    {
        Begin();
        var left = Fails();
        LoopUntil(() =>
        {
            Collect();
            return !left.Any(one => one.IsAlive);
        });

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference[] Fails()
        {
            var (thing, made) = (new object(), (Ui?)null);
            Check.Throws<InterfaceException>(() => new App(Id).Start(ui =>
            {
                made = ui;
                ui.Window().OnClosed(() => GC.KeepAlive(thing)).Width(-1);
            }));
            return [new(thing), new(made)];
        }
    }
}
