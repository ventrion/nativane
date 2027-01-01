// What is posted, and what another thread may do.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class ThreadTests
{
    public static void Posted_functions_run_in_their_order()
    {
        var order = new List<string>();
        Run(Posts);
        Check.Lines(["built", "a", "b", "c", "within"], order);

        IEnumerable Posts(Ui ui)
        {
            ui.Window();
            Check.That(ui.Post(() => order.Add("a")));
            ui.Post(() =>
            {
                ui.Post(() => order.Add("within"));
                order.Add("b");
            });
            ui.Post(() => order.Add("c"));
            order.Add("built");
            return Until(() => order.Count == 5);
        }
    }

    public static void All_that_several_threads_post_arrives_in_the_order_of_each()
    {
        const int each = 500;
        var arrived = new List<int>[4];
        var threads = new List<Thread>();
        Run(Posts);

        IEnumerable Posts(Ui ui)
        {
            ui.Window();
            var own = Environment.CurrentManagedThreadId;
            for (var at = 0; at < arrived.Length; at++)
            {
                var mine = arrived[at] = [];
                threads.Add(new Thread(() =>
                {
                    for (var i = 0; i < each; i++)
                    {
                        var number = i;
                        ui.Post(() =>
                        {
                            Check.Equal(own, Environment.CurrentManagedThreadId);
                            mine.Add(number);
                        });
                    }
                }));
            }
            threads.ForEach(thread => thread.Start());
            foreach (var wait in Until(() => arrived.All(mine => mine.Count == each)))
            {
                yield return wait;
            }
            foreach (var mine in arrived)
            {
                Check.That(mine.SequenceEqual(Enumerable.Range(0, each)));
            }
        }
    }

    public static void A_thread_learns_of_the_end()
    {
        var posts = 0;
        Thread? thread = null;
        Run(Posts);
        Check.That(thread!.Join(10_000));
        Check.That(posts > 0);

        IEnumerable Posts(Ui ui)
        {
            ui.Window();
            thread = new Thread(() =>
            {
                while (ui.Post(() => posts++))
                {
                    Thread.Yield();
                }
            });
            thread.Start();
            return Until(() => posts > 0);
        }
    }

    public static void Another_thread_may_quit()
    {
        new App(Id).Run(ui =>
        {
            ui.Window();
            ui.Post(() => new Thread(ui.Quit).Start());
        });
    }

    public static void Calls_on_another_thread_are_errors_that_name_the_way()
    {
        var errors = new List<Exception>();
        var (first, own) = (0, Environment.CurrentManagedThreadId);
        Run(Calls, error =>
        {
            Check.Equal(own, Environment.CurrentManagedThreadId);
            errors.Add(error);
        });
        Check.Lines(
            [
                "State.Set 0", .. OfStack("State.Value 1", "State.Value 2"), "Signal.Map 3",
                "Ui.State 4", "Ui.Label 5", "Button.Text 6", "Button.Text 7", "Button.OnClick 8",
                .. OfStack("Column.Children 9"), "Ui.CopyText 10", "Ui.PasteText 11",
                "State.Set 0",
            ],
            Places(errors, first));
        foreach (var error in errors)
        {
            Check.Contains(
                ": this is another thread than that of the application: use Ui.Post",
                error.Message);
        }

        IEnumerable Calls(Ui ui)
        {
            var (count, text) = (ui.State(1), ui.State("a"));
            var button = ui.Button();
            var column = ui.Column().Child(button);
            ui.Window().Child(column);
            yield return null;
            first = Line(4);
            OnThread(() =>
            {
                // What the application gives it is not run there.
                count.Set(2);
                count.Value = 2;
                Check.Equal(1, count.Value);
                count.Map(int (_) => throw new InvalidOperationException());
                ui.State(3);
                ui.Label().Text("no further error");
                button.Text("b");
                button.Text(text);
                button.OnClick(() => { });
                column.Children(button);
                ui.CopyText("x");
                ui.PasteText(_ => { });
            });
            foreach (var wait in Until(() => errors.Count == 12))
            {
                yield return wait;
            }
            // Nothing has changed.
            Check.Equal(1, count.Value);
            Check.Contains("text=String(\"\")", $"text={Library.Property(button, "text")}");
            // And it is still an error if the same value is set.
            OnThread(() => count.Set(1, "ThreadTests.cs", first));
            foreach (var wait in Until(() => errors.Count == 13))
            {
                yield return wait;
            }
        }
    }

    public static void Those_while_the_interface_is_built_belong_to_it() =>
        Check.Lines(
            [
                "Ui.Label: this is another thread than that of the application: use Ui.Post",
                // What is made of a state that could not be made is no error of its own.
                "Ui.State: this is another thread than that of the application: use Ui.Post",
            ],
            Refusal(ui => OnThread(() =>
            {
                ui.Label();
                ui.State(1).Map(n => n);
            })));

    public static void Without_a_handler_they_are_printed()
    {
        var text = Printed(() => new App(Id).Run(ui =>
        {
            ui.Window();
            ui.Post(() => OnThread(() => ui.Label()));
            ui.Post(ui.Quit);
        }));
        Check.Contains("nativane: Ui.Label: this is another thread", text);
    }
}
