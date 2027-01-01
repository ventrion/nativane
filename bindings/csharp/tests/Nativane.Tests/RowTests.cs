// The rows of a List, which a function of the application builds, and when the handler for
// errors runs.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.CompilerServices;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class RowTests
{
    public static void Rows_follow_their_records()
    {
        InList(3, Follows);

        static IEnumerable Follows(Scene scene)
        {
            var tasks = scene.Tasks;
            Signal<Task>? first = null;
            scene.List.Records(tasks, task =>
            {
                if (task.Value.Key == "0")
                {
                    first = task;
                }
                return scene.Title(task);
            });
            yield return scene.Expect("t0 t1 t2");
            scene.Built = "";
            tasks.Update("1", task => task with { Title = "one" });
            yield return scene.Expect("t0 one t2");
            tasks.Put(new("2", "two"));
            yield return scene.Expect("t0 one two");
            Check.Equal("", scene.Built);
            tasks.Insert(0, new("n", "new"));
            yield return scene.Expect("new t0 one two");
            tasks.SortBy(task => task.Title);
            yield return scene.Expect("new one t0 two");
            // A row stays with its record.
            Check.Equal("new ", scene.Built);
            Check.That(tasks.Remove("0"));
            yield return scene.Expect("new one two");
            // What has held on to the signal of a row keeps its last value.
            Check.Equal(new("0", "t0"), first!.Value);
            tasks.Set([new("x", "ex"), new("n", "old")]);
            yield return scene.Expect("ex old");
        }
    }

    public static void An_object_that_was_changed_in_place_counts_as_changed()
    {
        InList(0, Changes);

        static IEnumerable Changes(Scene scene)
        {
            string[] item = ["before"];
            var items = scene.Ui.Records([item], _ => "a");
            scene.List.Records(items, one => scene.Ui.Label().Text(one.Map(texts => texts[0])));
            yield return scene.Expect("before");
            item[0] = "after";
            items.Put(item);
            yield return scene.Expect("after");
        }
    }

    public static void A_row_may_be_any_node_and_reads_its_record()
    {
        InList(2, Reads);

        static IEnumerable Reads(Scene scene)
        {
            var (list, tasks, ui) = (scene.List, scene.Tasks, scene.Ui);
            var toggled = "";
            list.Records(tasks, task =>
            {
                var title = task.Map(one => one.Title);
                if (task.Value.Key == "1")
                {
                    return ui.Label().Text(title);
                }
                return ui.Checkbox().Text(title).OnChange(_ =>
                {
                    toggled += task.Value.Title;
                    tasks.Put(task.Value with { Title = task.Value.Title + "!" });
                });
            });
            yield return scene.Expect("t0 t1");
            Perform(ChildOf(list, 0), "toggle");
            yield return scene.Expect("t0! t1");
            Check.Equal("t0", toggled);
            // Other rows in the place of these, which scroll to a record.
            list.Records(tasks, scene.Title).ScrollTo("1");
            yield return scene.Expect("t0! t1");
        }
    }

    public static void A_row_that_changes_something_is_refused()
    {
        var errors = new List<Exception>();
        InList(1, Changes, errors);

        IEnumerable Changes(Scene scene)
        {
            var (tasks, ui) = (scene.Tasks, scene.Ui);
            var count = ui.State(0);
            var first = Line(3);
            scene.List.Records(tasks, task =>
            {
                var own = ui.State(1);
                own.Set(2);
                // It could not be made, and keeps its value.
                Check.Equal(1, own.Value);
                count.Set(2);
                tasks.Remove("0");
                return scene.Title(task);
            });
            yield return scene.Expect("t0");
            yield return Until(() => errors.Count == 3);
            Check.Lines(
                ["Ui.State 0", "State.Set 4", "Records.Remove 5"], Places(errors, first));
            Check.Equal(0, count.Value);
            Check.Equal(1, tasks.Count);
            errors.Clear();
        }
    }

    public static void A_row_that_is_of_no_use_stays_empty()
    {
        IChild? foreign = null;
        Check.Throws<TimeoutException>(() => new App(Id).Run((Action<Ui>)(ui =>
        {
            foreign = ui.Label();
            throw new TimeoutException();
        })));
        var errors = new List<Exception>();
        InList(3, Fails, errors);

        IEnumerable Fails(Scene scene)
        {
            var (list, tasks, ui) = (scene.List, scene.Tasks, scene.Ui);
            var label = ui.Label();
            label.Destroy();
            (Func<IChild> Row, string Reason)[] all =
            [
                (() => throw new TimeoutException("no row"), "TimeoutException: no row"),
                (() => null!, "the function has to return a node, not null"),
                (() => foreign!, "the signals or nodes belong to different applications"),
                (() => label, "the node was destroyed"),
            ];
            foreach (var (row, reason) in all)
            {
                var line = Line(1);
                list.Records(tasks, task =>
                {
                    // What is made for it goes.
                    ui.Button().OnClick(() => { });
                    return task.Value.Key == "1" ? row() : scene.Title(task);
                });
                yield return scene.Expect("t0 ? t2");
                yield return Until(() => errors.Count > 0);
                Check.Lines([$"List.Records: {reason}"], errors.Select(Without));
                Check.Equal(line, ((NativaneException)errors[0]).Line);
                errors.Clear();
            }
            // The List lives on.
            tasks.Put(new("3", "t3"));
            yield return scene.Expect("t0 ? t2 t3");
        }
    }

    public static void A_row_whose_node_could_not_be_made_is_told_of_once()
    {
        var errors = new List<Exception>();
        InList(2, Fails, errors);

        IEnumerable Fails(Scene scene)
        {
            scene.List.Records(scene.Tasks, task =>
            {
                var row = scene.Title(task);
                if (task.Value.Key == "0")
                {
                    OnThread(() => row = scene.Ui.Label());
                }
                return row;
            });
            yield return scene.Expect("? t1");
            yield return null;
            yield return null;
            Check.Lines(
                ["Ui.Label: this is another thread than that of the application: use Ui.Post"],
                errors.Select(Without));
            errors.Clear();
        }
    }

    public static void A_row_function_may_destroy_its_list()
    {
        var errors = new List<Exception>();
        InList(3, Destroys, errors);

        IEnumerable Destroys(Scene scene)
        {
            scene.List.Records(scene.Tasks, task =>
            {
                var label = scene.Title(task);
                scene.List.Destroy();
                return label;
            });
            yield return Until(() => errors.Count > 0);
            yield return null;
            Check.Equal("t0 ", scene.Built);
            Check.Lines(["List.Records: the node was destroyed"], errors.Select(Without));
            errors.Clear();
        }
    }

    public static void Records_are_not_given_from_a_row_of_the_list()
    {
        var errors = new List<Exception>();
        InList(1, Gives, errors);

        IEnumerable Gives(Scene scene)
        {
            scene.List.Records(scene.Tasks, task =>
            {
                scene.List.Records(scene.Tasks, _ => scene.Ui.Label().Text("other"));
                return scene.Title(task);
            });
            yield return scene.Expect("t0");
            yield return Until(() => errors.Count > 0);
            Check.Equal("List.Records", ((NativaneException)errors.Single()).Method);
            errors.Clear();
            // What was refused is not told of changes.
            scene.Tasks.Put(new("0", "new"));
            yield return scene.Expect("new");
        }
    }

    public static void What_a_row_makes_goes_with_it()
    {
        InList(20_000, Goes);

        static IEnumerable Goes(Scene scene)
        {
            var things = new List<WeakReference>();
            int Living() => things.Count(thing => thing.IsAlive);
            scene.List.RowHeight(2).Height(400);
            Show(scene, things);
            for (var next = 0; things.Count < 2_000;)
            {
                next = (next + 997) % 20_000;
                scene.List.ScrollTo($"{next}");
                yield return null;
            }
            // About 200 rows in view and as many on each side.
            yield return UntilCollected(() => Living() <= 1_001);
            // Those of the place that it was scrolled to last are built a turn later.
            yield return null;
            Collect();
            Check.That(Living() > 100);
            scene.List.Records(scene.Tasks, scene.Title);
            yield return UntilCollected(() => Living() == 0);
            things.Clear();
            Show(scene, things);
            yield return Until(() => things.Count > 1);
            scene.List.Destroy();
            yield return UntilCollected(() => Living() == 0);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Show(Scene scene, List<WeakReference> things)
        {
            var mine = new Thing();
            things.Add(new(mine));
            scene.List.Records(scene.Tasks, task =>
            {
                mine.Touch();
                var own = new Thing();
                things.Add(new(own));
                // The handler uses the signal, so the function of that holds it, through the
                // variables that both share.
                Signal<string>? title = null;
                title = task.Map(one =>
                {
                    own.Touch();
                    return one.Title;
                });
                return scene.Ui.Button().Text(title).OnClick(() => own.Touch(title.Value));
            });
        }
    }

    public static void Rows_follow_their_records_while_the_collector_runs()
    {
        InList(5, Follows);

        static IEnumerable Follows(Scene scene)
        {
            // Nothing but the property needs the signals of a row.
            scene.List.Records(scene.Tasks, scene.Title);
            yield return scene.Expect("t0 t1 t2 t3 t4");
            for (var i = 0; i < 20; i++)
            {
                Collect();
                yield return null;
                scene.Tasks.Put(new("3", $"n{i}"));
                yield return scene.Expect($"t0 t1 t2 n{i} t4");
            }
        }
    }

    public static void The_handler_for_errors_may_do_anything_whatever_the_error_is()
    {
        // A row function that throws.
        Handled(["List.Records"], scene => scene.List.Records(scene.Tasks, Fail));
        // Wrong calls and an exception in a row, in their order.
        Handled(["State.Set", "Row.Gap", "List.Records"], scene =>
        {
            var count = scene.Ui.State(0);
            scene.List.Records(scene.Tasks, task =>
            {
                count.Set(1);
                scene.Ui.Row().Gap(-1);
                return Fail(task);
            });
        });
        // The texts of a Table.
        Handled(["Table.Records"], scene => scene.Column.Child(
            scene.Ui.Table().Height(100).Child(scene.Ui.TableColumn())
                .Records(scene.Tasks, IEnumerable<string> (_) => throw new TimeoutException())));
        // One in a function that gives an order, and then one outside of it.
        Handled(["Row.Gap", "Label.Id", "Row.Gap"], scene =>
        {
            scene.Tasks.SortBy(_ =>
            {
                scene.Ui.Row().Gap(-1);
                return 0;
            });
            scene.Ui.Label().Id((string)null!);
            scene.Ui.Row().Gap(-1);
        });
        // Too many rows for their height.
        Handled(["List.Records"], scene =>
        {
            scene.Tasks.Set(TasksUpTo(100_000));
            scene.List.Records(scene.Tasks, scene.Title);
            scene.Ui.Post(() => scene.List.RowHeight(1000));
        });

        static IChild Fail(Signal<Task> task) => throw new TimeoutException();
    }

    // Runs `fail` in an application whose handler sets a state and opens a Message, which is
    // then answered.
    private static void Handled(string[] expected, Action<Scene> fail)
    {
        var told = new List<string>();
        var answered = 0;
        Scene? scene = null;
        State<string>? log = null;
        Message? asked = null;
        var text = Printed(() => Run(Steps, error =>
        {
            told.Add(error.Method);
            log!.Value += error.Method;
            asked ??= scene!.Ui.Message().Title(error.Message).Confirm("OK")
                .OnConfirm(() => answered++).Open(scene.Window);
        }));
        Check.Equal("", text);
        Check.Lines(expected, told);

        IEnumerable Steps(Ui ui)
        {
            scene = new Scene(ui, 1);
            log = ui.State("");
            scene.Column.Child(ui.Label().Text(log));
            yield return null;
            fail(scene);
            yield return Until(() => told.Count == expected.Length);
            yield return null;
            yield return null;
            Check.Equal(string.Concat(told), log.Value);
            Perform(asked!, "answer confirm");
            yield return Until(() => answered == 1);
        }
    }

    public static void What_the_handler_computes_itself_is_printed()
    {
        var told = new List<string>();
        Scene? scene = null;
        var text = Printed(() => Run(Steps, error =>
        {
            told.Add(error.Method);
            scene!.Tasks.SortBy(_ =>
            {
                scene.Ui.Row().Gap(-1);
                return 0;
            });
        }));
        Check.Lines(["Row.Gap"], told);
        Check.Contains("nativane: Row.Gap: property \"gap\" takes numbers >= 0, not -1", text);

        IEnumerable Steps(Ui ui)
        {
            scene = new Scene(ui, 2);
            yield return null;
            ui.Row().Gap(-2);
            yield return null;
            yield return null;
        }
    }

    public static void An_error_of_the_last_turn_is_printed()
    {
        var told = 0;
        var text = Printed(() => new App(Id).OnError(_ => told++).Run(ui =>
        {
            var scene = new Scene(ui, 1);
            scene.List.Records(scene.Tasks, IChild (_) =>
            {
                ui.Quit();
                throw new TimeoutException("too late");
            });
        }));
        Check.Equal(0, told);
        Check.Contains("nativane: List.Records: TimeoutException: too late", text);
    }

    private static IEnumerable<Task> TasksUpTo(int count) =>
        Enumerable.Range(0, count).Select(n => new Task($"{n}", $"t{n}"));

    private static void InList(
        int count, Func<Scene, IEnumerable> steps, List<Exception>? errors = null)
    {
        Run(Begin, errors is null ? null : errors.Add);
        Check.Equal(0, errors?.Count ?? 0);

        IEnumerable Begin(Ui ui)
        {
            var scene = new Scene(ui, count);
            yield return null;
            yield return steps(scene);
            yield return null;
            yield return null;
        }
    }

    private sealed record Task(string Key, string Title);

    private sealed class Thing
    {
        internal void Touch(string text = "")
        {
        }
    }

    private sealed class Scene
    {
        internal Scene(Ui ui, int count)
        {
            Ui = ui;
            Tasks = ui.Records(TasksUpTo(count), task => task.Key);
            List = ui.List().RowHeight(20).Height(100);
            Column = ui.Column().Child(List);
            Window = ui.Window().Child(Column);
        }

        internal Ui Ui { get; }

        internal Records<Task> Tasks { get; }

        internal List List { get; }

        internal Column Column { get; }

        internal Window Window { get; }

        // The titles for which rows were built since the last look.
        internal string Built { get; set; } = "";

        internal IChild Title(Signal<Task> task)
        {
            Built += task.Value.Title + " ";
            return Ui.Label().Text(task.Map(one => one.Title));
        }

        // The texts of the rows in view, with `?` for an empty one.
        internal IEnumerable Expect(string expected, [CallerLineNumber] int line = 0)
        {
            string Shown() => string.Join(
                " ", RowsInView(List).Select(row => row.Text == "" ? "?" : row.Text));
            yield return null;
            // With a screen that takes a frame, and many turns may come before.
            for (var watch = Stopwatch.StartNew();
                Shown() != expected && watch.Elapsed.TotalSeconds < 10;)
            {
                yield return null;
            }
            Check.Equal(expected, Shown(), line);
        }
    }
}
