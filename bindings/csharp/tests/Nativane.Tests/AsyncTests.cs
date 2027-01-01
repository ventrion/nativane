// Who is on which thread after an `await`, and what comes of it at the end.
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class AsyncTests
{
    private static int Thread => Environment.CurrentManagedThreadId;

    public static void An_await_goes_on_with_the_thread_of_the_application()
    {
        var threads = new List<int>();
        Run(Waits);
        Check.Lines(Enumerable.Repeat($"{Thread}", 4), threads.Select(one => $"{one}"));

        IEnumerable Waits(Ui ui)
        {
            var text = ui.State("");
            var label = ui.Label().Text(text);
            var button = ui.Button().OnClick(async () =>
            {
                threads.Add(Thread);
                await Task.Delay(1);
                threads.Add(Thread);
                await Task.Run(() => Check.That(SynchronizationContext.Current is null));
                threads.Add(Thread);
                // What a library does inside is its own affair.
                text.Value = await Load();
                threads.Add(Thread);
            });
            ui.Window().Child(ui.Column().Children(label, button));
            yield return null;
            Perform(button, "click");
            foreach (var wait in Until(() => threads.Count == 4))
            {
                yield return wait;
            }
            yield return null;
            Check.Equal("String(\"loaded\")", Property(label, "text"));
        }

        static async Task<string> Load()
        {
            await Task.Delay(1).ConfigureAwait(false);
            return "loaded";
        }
    }

    public static void After_configure_await_it_is_another_thread_where_calls_are_errors()
    {
        var errors = new List<Exception>();
        var (own, first) = (Thread, 0);
        Run(Waits, error =>
        {
            Check.Equal(own, Thread);
            errors.Add(error);
        });
        Check.Lines(["State.Set 0"], Places(errors, first));
        Check.Contains("use Ui.Post", errors[0].Message);

        IEnumerable Waits(Ui ui)
        {
            var (count, posted) = (ui.State(0), false);
            var button = ui.Button().OnClick(async () =>
            {
                await Task.Delay(1).ConfigureAwait(false);
                Check.That(Thread != own);
                first = Line(1);
                count.Set(1);
                ui.Post(() => posted = true);
            });
            ui.Window().Child(button);
            yield return null;
            Perform(button, "click");
            foreach (var wait in Until(() => posted && errors.Count > 0))
            {
                yield return wait;
            }
            Check.Equal(0, count.Value);
        }
    }

    public static void Exceptions_and_cancellations_have_the_line_of_the_handler()
    {
        var errors = new List<Exception>();
        var (own, first) = (Thread, 0);
        Run(Fails, error =>
        {
            Check.Equal(own, Thread);
            errors.Add(error);
        });
        Check.Lines(
            ["Button.OnClick 0", "Checkbox.OnChange 1", "Slider.OnChange 2", "TextInput.OnChange 3",
                "Ui.Post 4", "Ui.PasteText 5"],
            Places(errors, first).OrderBy(place => place.Split(' ')[1]));
        foreach (var error in errors)
        {
            Check.That(error.InnerException is TimeoutException or TaskCanceledException);
        }
        Check.Equal(2, errors.Count(error => error.InnerException is TaskCanceledException));

        IEnumerable Fails(Ui ui)
        {
            first = Line(1);
            var button = ui.Button().OnClick(async () => await Fail());
            var checkbox = ui.Checkbox().OnChange(async _ => await Cancel());
            var slider = ui.Slider().OnChange(_ => Fail());
            var input = ui.TextInput().OnChange(async _ => await Fail());
            ui.Post(async () => await Cancel());
            ui.PasteText(async _ => await Fail());
            ui.Window().Child(ui.Column().Children(button, checkbox, slider, input));
            yield return null;
            Perform(button, "click");
            Perform(checkbox, "toggle");
            Perform(slider, "number 40");
            Perform(input, "type a");
            foreach (var wait in Until(() => errors.Count == 6))
            {
                yield return wait;
            }
        }

        static async Task Fail()
        {
            await Task.Yield();
            throw new TimeoutException();
        }

        // As HttpClient does when its time is over.
        static async Task Cancel()
        {
            using var source = new CancellationTokenSource(1);
            await Task.Delay(Timeout.Infinite, source.Token);
        }
    }

    public static void That_of_an_async_void_method_has_no_line()
    {
        var errors = new List<Exception>();
        Run(Fails, errors.Add);
        Check.Lines(
            ["App.Run: TimeoutException: at once", "App.Run: TimeoutException: later"],
            errors.Select(error => error.Message));

        IEnumerable Fails(Ui ui)
        {
            var button = ui.Button().OnClick(AtOnce).Text("");
            ui.Window().Child(button);
            yield return null;
            Perform(button, "click");
            foreach (var wait in Until(() => errors.Count == 1))
            {
                yield return wait;
            }
            button.OnClick(Later);
            Perform(button, "click");
            foreach (var wait in Until(() => errors.Count == 2))
            {
                yield return wait;
            }
        }

#pragma warning disable CS1998 // It has no `await`.
        static async void AtOnce() => throw new TimeoutException("at once");
#pragma warning restore CS1998

        static async void Later()
        {
            await Task.Yield();
            throw new TimeoutException("later");
        }
    }

    // So `Wait()` without a limit would wait for ever.
    public static void A_task_does_not_go_on_while_its_thread_waits_for_it()
    {
        var order = new List<string>();
        Run(Waits);
        Check.Lines(["before", "handler", "after"], order);

        IEnumerable Waits(Ui ui)
        {
            ui.Window();
            yield return null;
            var task = Yields();
            Check.That(!task.Wait(0));
            order.Add("handler");
            foreach (var wait in Until(() => task.IsCompleted))
            {
                yield return wait;
            }
        }

        async Task Yields()
        {
            order.Add("before");
            await Task.Yield();
            order.Add("after");
        }
    }

    public static void After_the_end_the_rest_runs_on_the_pool_one_after_the_other()
    {
        const int all = 20;
        var (own, running, posted) = (Thread, 0, 0);
        var order = new ConcurrentQueue<string>();
        var gate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var tasks = new List<Task>();
        var errors = new List<Exception>();
        var text = Printed(() =>
        {
            Run(Starts, errors.Add);
            gate.SetResult();
            Check.That(Task.WhenAll(tasks).Wait(10_000));
        });
        Check.Equal("", text);
        Check.Equal(0, errors.Count + posted);
        Check.Equal(2 * all, order.Count);

        IEnumerable Starts(Ui ui)
        {
            var count = ui.State(0);
            ui.Window();
            for (var i = 0; i < all; i++)
            {
                tasks.Add(Rest(ui, count));
            }
            yield break;
        }

        async Task Rest(Ui ui, State<int> count)
        {
            try
            {
                await gate.Task;
                Alone("first");
                // Also what it awaits then.
                await Task.Yield();
                Alone("second");
                count.Value++;
                Check.Equal(0, count.Value);
                ui.Label().Text((string)null!);
                Check.That(!ui.Post(() => posted++));
            }
            finally
            {
                order.Enqueue("finally");
            }
        }

        void Alone(string step)
        {
            Check.Equal(1, Interlocked.Increment(ref running));
            Check.That(System.Threading.Thread.CurrentThread.IsThreadPoolThread && Thread != own);
            System.Threading.Thread.Yield();
            Interlocked.Decrement(ref running);
            if (step == "first")
            {
                order.Enqueue(step);
            }
        }
    }

    public static void What_waits_at_the_end_is_dropped_if_posted_and_runs_if_awaited()
    {
        var order = new ConcurrentQueue<string>();
        Task? rest = null;
        new App(Id).Run(ui => ui.Window().OnClosed(() =>
        {
            ui.Post(() => order.Enqueue("posted"));
            ui.Post(async () => await Task.Run(() => order.Enqueue("posted")));
            rest = Rest();
        }).Close());
        // It has to run, though the library has already taken it.
        Check.That(rest!.Wait(10_000));
        // By a fault of the library, macOS may have one more turn after the last Window has
        // closed, and that runs what was posted.
        var isLate = OnlyAttribute.Here == Platform.AppKit;
        Check.Lines(["closed", "rest"], order.Where(one => !isLate || one != "posted"));

        async Task Rest()
        {
            order.Enqueue("closed");
            await Task.Yield();
            order.Enqueue("rest");
        }
    }

    public static void It_waits_until_the_application_is_done()
    {
        var (hasRun, isEarly) = (false, false);
        Task? rest = null;
        var before = Console.Error;
        // The errors that are left are printed at the end, when the library has given the rest up.
        Console.SetError(new Writer(() =>
        {
            for (var i = 0; i < 100; i++)
            {
                // The pool takes what is waiting in its order.
                Task.Run(() => { }).Wait();
            }
            isEarly = Volatile.Read(ref hasRun);
        }));
        try
        {
            new App(Id).OnError(_ => { }).Run(ui =>
            {
                var count = ui.State(1);
                ui.Window().OnClosed(() =>
                {
                    rest = Rest();
                    count.Map(n => ui.Row().Gap(-n));
                });
                ui.Quit();
            });
        }
        finally
        {
            Console.SetError(before);
        }
        Check.That(!isEarly);
        Check.That(rest!.Wait(10_000));

        async Task Rest()
        {
            await Task.Yield();
            Volatile.Write(ref hasRun, true);
        }
    }

    private sealed class Writer(Action write) : StringWriter
    {
        public override void WriteLine(string? value) => write();
    }

    public static void The_pool_keeps_nothing_of_the_context()
    {
        var gate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var tasks = new List<Task>();
        Run(Starts);
        gate.SetResult();
        Check.That(Task.WhenAll(tasks).Wait(10_000));
        var left = Enumerable.Range(0, 200)
            .Select(_ => Task.Run(() => SynchronizationContext.Current)).ToArray();
        Check.That(Task.WhenAll(left).Result.All(context => context is null));

        IEnumerable Starts(Ui ui)
        {
            ui.Window();
            for (var i = 0; i < 50; i++)
            {
                tasks.Add(Rest());
            }
            yield break;
        }

        async Task Rest()
        {
            await gate.Task;
            Check.That(SynchronizationContext.Current is not null);
        }
    }

    public static void After_the_end_send_waits_for_its_turn()
    {
        SynchronizationContext? context = null;
        new App(Id).Run(ui =>
        {
            context = SynchronizationContext.Current;
            ui.Window();
            ui.Quit();
        });
        using var begun = new ManualResetEventSlim();
        using var goOn = new ManualResetEventSlim();
        var order = new ConcurrentQueue<string>();
        context!.Post(
            _ =>
            {
                begun.Set();
                Check.That(goOn.Wait(10_000));
                // Within the pool it would wait for itself.
                context.Send(_ => order.Enqueue("within"), null);
                order.Enqueue("posted");
            },
            null);
        Check.That(begun.Wait(10_000));
        // Were it to run at once, it would do so before the other goes on.
        var sender = new System.Threading.Thread(() =>
        {
            context.Send(_ => order.Enqueue("sent"), null);
        });
        sender.Start();
        Check.That(SpinWait.SpinUntil(
            () => (sender.ThreadState & ThreadState.WaitSleepJoin) != 0 || !order.IsEmpty, 10_000));
        goOn.Set();
        sender.Join();
        Check.Lines(["within", "posted", "sent"], order);
    }

    public static void An_exception_after_the_end_is_printed()
    {
        var gate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var (told, first) = (0, 0);
        var text = Printed(
            () =>
            {
                Run(Starts, _ => told++);
                gate.SetResult();
            },
            "one", "two");
        Check.Equal(0, told);
        Check.Contains($"Ui.Post: TimeoutException: one (AsyncTests.cs:{first})\n", text);
        Check.Contains("App.Run: TimeoutException: two\n", text);

        IEnumerable Starts(Ui ui)
        {
            var begun = 0;
            ui.Window();
            first = Line(1);
            ui.Post(async () =>
            {
                begun++;
                await gate.Task;
                throw new TimeoutException("one");
            });
            ui.Post(() => Void());
            return Until(() => begun == 2);

            async void Void()
            {
                begun++;
                await gate.Task;
                throw new TimeoutException("two");
            }
        }
    }

    public static void The_context_posts_and_sends()
    {
        var order = new List<string>();
        var own = Thread;
        SynchronizationContext? context = null;
        Run(Uses);
        Check.Lines(["sent within", "handler", "posted", "sent", "scheduled"], order);
        // After the end there is no thread to wait for.
        context!.Send(_ => order.Add("late"), null);
        Check.Equal("late", order[^1]);

        IEnumerable Uses(Ui ui)
        {
            ui.Window();
            context = SynchronizationContext.Current!;
            Check.That(ReferenceEquals(context, context.CreateCopy()));
            yield return null;
            Check.That(ReferenceEquals(context, SynchronizationContext.Current));
            void Add(object? what)
            {
                Check.Equal(own, Thread);
                order.Add($"{what}");
            }
            context.Post(Add, "posted");
            context.Send(Add, "sent within");
            order.Add("handler");
            var task = Task.Run(() =>
            {
                context.Send(Add, "sent");
                Check.Equal("sent", order[^1]);
                Check.Throws<TimeoutException>(
                    () => context.Send(_ => throw new TimeoutException(), null));
            });
            foreach (var wait in Until(() => task.IsCompleted))
            {
                yield return wait;
            }
            task.GetAwaiter().GetResult();
            var scheduled = Task.Factory.StartNew(
                () => Add("scheduled"), CancellationToken.None, TaskCreationOptions.None,
                TaskScheduler.FromCurrentSynchronizationContext());
            foreach (var wait in Until(() => scheduled.IsCompleted))
            {
                yield return wait;
            }
        }
    }

    public static void Run_puts_back_the_context_from_before()
    {
        var mine = new SynchronizationContext();
        SynchronizationContext.SetSynchronizationContext(mine);
        try
        {
            new App(Id).Run(ui =>
            {
                Check.That(!ReferenceEquals(mine, SynchronizationContext.Current));
                ui.Window();
                ui.Quit();
            });
            Check.That(ReferenceEquals(mine, SynchronizationContext.Current));
            Check.Throws<InterfaceException>(() => new App(Id).Run(ui => ui.Row().Gap(-1)));
            Check.Throws<TimeoutException>(
                () => new App(Id).Run((Action<Ui>)(_ => throw new TimeoutException())));
            Check.That(ReferenceEquals(mine, SynchronizationContext.Current));
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(null);
        }
    }

    // As in a program whose `Main` awaits before it.
    [Only(Platform.WithThreads)]
    public static void It_runs_on_a_thread_of_the_pool()
    {
        var task = Start();
        Check.That(task.Wait(10_000));
        Check.That(task.Result);

        static async Task<bool> Start()
        {
            await Task.Delay(1).ConfigureAwait(false);
            var (own, isBack) = (Thread, false);
            new App(Id).Run(ui =>
            {
                ui.Window();
                ui.Post(async () =>
                {
                    await Task.Delay(1);
                    isBack = own == Thread;
                    ui.Quit();
                });
            });
            return isBack;
        }
    }

    [Only(Platform.WithThreads)]
    public static void Each_application_has_a_context_of_its_own()
    {
        using var both = new Barrier(2);
        var tasks = Enumerable.Range(0, 2).Select(at => Task.Factory.StartNew(
            () =>
            {
                var (own, steps) = (Thread, 0);
                new App($"{Id}{at}").Run(ui =>
                {
                    ui.Window();
                    ui.Post(async () =>
                    {
                        Check.That(both.SignalAndWait(10_000));
                        for (; steps < 50; steps++)
                        {
                            await Task.Yield();
                            await Task.Run(() => { });
                            Check.Equal(own, Thread);
                        }
                        ui.Quit();
                    });
                });
                return steps;
            },
            TaskCreationOptions.LongRunning)).ToArray();
        Check.That(Task.WaitAll(tasks, 20_000));
        Check.Equal(100, tasks.Sum(task => task.Result));
    }

    public static void What_it_calls_after_an_await_has_its_own_line()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Waits, errors.Add);
        Check.Lines(["Column.Gap 0", "Button.OnClick -4"], Places(errors, first));

        IEnumerable Waits(Ui ui)
        {
            var column = ui.Column();
            var button = ui.Button().OnClick(async () =>
            {
                await Task.Yield();
                first = Line(1);
                column.Gap(-1);
                // No application can run within another one there either.
                new App(Id).Run(_ => { });
            });
            ui.Window().Child(column.Child(button));
            yield return null;
            Perform(button, "click");
            foreach (var wait in Until(() => errors.Count == 2))
            {
                yield return wait;
            }
            Check.Contains("cannot run inside a handler", errors[1].Message);
        }
    }
}
