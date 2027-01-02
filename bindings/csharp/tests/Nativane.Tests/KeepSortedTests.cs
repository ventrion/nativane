// Records that a click on a header sorts, and that stay sorted.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.CompilerServices;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class KeepSortedTests
{
    public static void The_first_column_sorts_and_a_click_changes_it()
    {
        InScene(Clicks);

        static IEnumerable Clicks(Scene scene)
        {
            scene.Keep();
            yield return scene.Expect("a1 b2 c2 d1");
            var seen = new List<string> { scene.Arrows() };
            foreach (var column in new[] { 0, 0, 1, 1, 0 })
            {
                scene.Click(column);
                yield return null;
                seen.Add($"{scene.Arrows()} {scene.Shown()}");
            }
            Check.Lines(
                [
                    "^-",
                    "v- d1 c2 b2 a1",
                    "^- a1 b2 c2 d1",
                    // Those of one size keep their order, also when reversed.
                    "-^ a1 d1 b2 c2",
                    "-v b2 c2 a1 d1",
                    "^- a1 b2 c2 d1",
                ],
                seen);
        }
    }

    public static void The_click_of_the_application_runs_after_the_records_are_sorted()
    {
        foreach (var isSetBefore in new[] { true, false })
        {
            var seen = new List<string>();
            InScene(Clicks);
            // It sees the new order.
            Check.Lines(["adbc", "bcad"], seen);

            IEnumerable Clicks(Scene scene)
            {
                void Hear() => seen.Add(string.Concat(scene.Files.Select(file => file.Name)));
                if (isSetBefore)
                {
                    scene.Size.OnClick(Hear);
                }
                scene.Keep();
                if (!isSetBefore)
                {
                    scene.Size.OnClick(() => seen.Add("never")).OnClick(Hear);
                }
                yield return null;
                scene.Click(1);
                yield return null;
                scene.Click(1);
                yield return null;
            }
        }
    }

    public static void A_column_without_records_only_hears_the_application()
    {
        var errors = new List<Exception>();
        var clicks = 0;
        InScene(Clicks, errors);
        Check.Equal(2, clicks);

        IEnumerable Clicks(Scene scene)
        {
            scene.Name.OnClick(async () =>
            {
                await System.Threading.Tasks.Task.Yield();
                clicks++;
            });
            yield return null;
            scene.Click(0);
            yield return Until(() => clicks == 1);
            var line = Line(1);
            scene.Name.OnClick(() => throw new TimeoutException($"{++clicks}"));
            scene.Name.OnClick((Action)null!);
            scene.Click(0);
            yield return Until(() => errors.Count == 2);
            Check.Lines(
                ["TableColumn.OnClick 1", "TableColumn.OnClick 0"], Places(errors, line));
            errors.Clear();
        }
    }

    public static void A_new_or_changed_record_goes_to_its_place()
    {
        var errors = new List<Exception>();
        InScene(Changes, errors);

        IEnumerable Changes(Scene scene)
        {
            var files = scene.Files;
            scene.Keep();
            yield return null;
            scene.Click(1);
            scene.Table.Selection("a");
            yield return scene.Expect("*a1 d1 b2 c2");
            // After those that are equal to it.
            files.Put(new("e", 1));
            yield return scene.Expect("*a1 d1 e1 b2 c2");
            // Before those equal to it, when it moves down.
            files.Update("a", file => file with { Size = 2 });
            yield return scene.Expect("d1 e1 *a2 b2 c2");
            // And after them, when it moves up.
            files.Put(new("c", 1));
            yield return scene.Expect("d1 e1 c1 *a2 b2");
            // One that may stay does.
            files.Put(new("e", 2));
            files.Update("e", file => file with { Size = 1 });
            yield return scene.Expect("d1 c1 e1 *a2 b2");
            files.Remove("d");
            yield return scene.Expect("c1 e1 *a2 b2");
            files.Set([new("y", 3), new("x", 1), new("z", 1)]);
            yield return scene.Expect("x1 z1 y3");
            Check.Equal(3, files.Get("y")!.Size);
            // The order is theirs: nothing else gives them another.
            files.SortBy(file => file.Name);
            files.Insert(0, new("w", 9));
            yield return null;
            Check.Equal("x1 z1 y3", scene.Shown());
            const string why = "these records are kept sorted: Put gives a record its place, and "
                + "a click on a column sorts them";
            Check.Lines(
                [$"Records.SortBy: {why}", $"Records.Insert: {why}"], errors.Select(Without));
            errors.Clear();
        }
    }

    public static void Other_tables_and_columns()
    {
        var errors = new List<Exception>();
        InScene(Others, errors);

        IEnumerable Others(Scene scene)
        {
            var (files, ui) = (scene.Files, scene.Ui);
            var other = ui.TableColumn().Text("Name");
            var second = scene.Shows(other);
            scene.Keep();
            files.KeepSorted(other, file => file.Name);
            // A window that is made now has its controls a turn later.
            yield return null;
            yield return null;
            scene.Click(0, second);
            scene.Click(0, second);
            yield return scene.Expect("d1 c2 b2 a1");
            yield return scene.Expect("d c b a", second);
            Check.Equal("--", scene.Arrows());
            // Named again, a column has the new order, and keeps its direction.
            files.KeepSorted(other, (a, b) => a.Size.CompareTo(b.Size));
            yield return scene.Expect("c2 b2 d1 a1");
            // A column sorts the records that named it last.
            var others = ui.Records([new("y", 1), new File("x", 2)], file => file.Name);
            others.KeepSorted(scene.Name, file => file.Name);
            yield return null;
            Check.Equal("^-", scene.Arrows());
            scene.Click(0);
            yield return null;
            Check.Equal("yx", string.Concat(others.Select(file => file.Name)));
            yield return scene.Expect("c2 b2 d1 a1");
            // Without its column the order stays.
            second.Destroy();
            files.Put(new("aa", 7));
            yield return scene.Expect("aa7 c2 b2 d1 a1");
            files.KeepSorted(other, file => file.Name);
            yield return scene.Expect("aa7 c2 b2 d1 a1");
            Check.Lines(
                ["Records.KeepSorted: the node was destroyed"], errors.Select(Without));
            errors.Clear();
        }
    }

    public static void A_column_has_the_arrow_of_the_records_that_it_sorts()
    {
        InScene(Arrows);

        static IEnumerable Arrows(Scene scene)
        {
            var (files, ui) = (scene.Files, scene.Ui);
            // Its arrow is from other records, and does not hold for these.
            ui.Records([1], n => $"{n}").KeepSorted(scene.Size, n => n);
            Check.Equal("-^", scene.Arrows());
            scene.Keep();
            Check.Equal("^-", scene.Arrows());
            // Now this one sorts others, which these do not take its arrow from.
            ui.Records([1], n => $"{n}").KeepSorted(scene.Name, n => n);
            yield return null;
            scene.Click(1);
            yield return scene.Expect("a1 d1 b2 c2");
            Check.Equal("^^", scene.Arrows());
        }
    }

    public static void Any_comparer_gives_an_order()
    {
        InScene(Orders);

        static IEnumerable Orders(Scene scene)
        {
            var files = scene.Files;
            files.Put(new("B", 3));
            files.KeepSorted(scene.Name, file => file.Name, StringComparer.Ordinal);
            yield return scene.Expect("B3 a1 b2 c2 d1");
            files.KeepSorted(
                scene.Name, file => file.Name, StringComparer.OrdinalIgnoreCase);
            yield return scene.Expect("a1 B3 b2 c2 d1");
            files.KeepSorted(
                scene.Name, Comparer<File>.Create((a, b) => b.Size.CompareTo(a.Size)));
            yield return scene.Expect("B3 b2 c2 a1 d1");
        }
    }

    public static void An_order_that_contradicts_itself_loses_no_record()
    {
        InScene(Contradicts);

        static IEnumerable Contradicts(Scene scene)
        {
            var files = scene.Files;
            files.Set(Enumerable.Range(0, 100).Select(n => new File($"{n}", n)));
            var random = new Random(3);
            files.Sort((_, _) => random.Next(-1, 2));
            files.Sort((_, _) => -1);
            files.KeepSorted(scene.Name, (_, _) => 1);
            files.KeepSorted(scene.Size, (_, _) => random.Next(-1, 2));
            yield return null;
            scene.Click(1);
            for (var n = 50; n < 150; n++)
            {
                files.Put(new($"{n}", 0));
            }
            yield return null;
            scene.Click(1);
            yield return null;
            Check.Equal(150, files.Count);
            Check.That(Enumerable.Range(0, 150).All(n => files.Get($"{n}")?.Name == $"{n}"));
        }
    }

    public static void A_click_whose_order_fails_changes_nothing()
    {
        var errors = new List<Exception>();
        InScene(Fails, errors);

        IEnumerable Fails(Scene scene)
        {
            var (fails, heard) = (false, 0);
            scene.Files.KeepSorted(scene.Name, file => file.Name);
            var line = Line(1);
            scene.Files.KeepSorted(
                scene.Size, file => fails ? throw new TimeoutException("no size") : file.Size);
            scene.Size.OnClick(() => heard++);
            yield return scene.Expect("a1 b2 c2 d1");
            fails = true;
            scene.Click(1);
            yield return Until(() => heard == 1);
            Check.Equal("a1 b2 c2 d1", scene.Shown());
            Check.Equal("^-", scene.Arrows());
            Check.Lines(["Records.KeepSorted 0"], Places(errors, line));
            Check.That(errors[0].InnerException is TimeoutException);
            errors.Clear();
        }
    }

    public static void Wrong_calls_are_errors()
    {
        TableColumn? foreign = null;
        new App(Id).Run(ui =>
        {
            foreign = ui.TableColumn();
            ui.Window();
            ui.Quit();
        });
        var errors = new List<Exception>();
        InScene(Calls, errors);

        IEnumerable Calls(Scene scene)
        {
            var files = scene.Files;
            files.KeepSorted(null!, file => file.Name);
            files.KeepSorted(scene.Name, (Func<File, int>)null!);
            files.KeepSorted(foreign!, file => file.Name);
            files.KeepSorted(scene.Name, file =>
            {
                files.KeepSorted(scene.Size, other => other.Size);
                return file.Name;
            });
            yield return null;
            yield return null;
            Check.Lines(
                [
                    "takes a TableColumn, not null",
                    "takes a function, not null",
                    "the signals or nodes belong to different applications",
                    .. Enumerable.Repeat(
                        "nothing can be changed while a signal, a text of a row or an order is "
                        + "computed", 4),
                ],
                errors.Select(error => ((NativaneException)error).Reason));
            errors.Clear();
        }
    }

    public static void Records_go_with_the_columns_that_sort_them()
    {
        InScene(Goes);

        static IEnumerable Goes(Scene scene)
        {
            // The handle of the column may stay.
            var column = scene.Ui.TableColumn();
            var thing = Keep(scene.Ui, column);
            Collect();
            Check.That(thing.IsAlive);
            column.Destroy();
            yield return UntilCollected(() => !thing.IsAlive);
            GC.KeepAlive(column);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Keep(Ui ui, TableColumn column)
        {
            var thing = new object();
            var records = ui.Records([1], _ => "a");
            records.KeepSorted(column, _ => thing.GetHashCode());
            column.OnClick(() => GC.KeepAlive((thing, records, column)));
            return new WeakReference(thing);
        }
    }

    private static void InScene(Func<Scene, IEnumerable> steps, List<Exception>? errors = null)
    {
        Run(Begin, errors is null ? null : errors.Add);
        Check.Equal(0, errors?.Count ?? 0);

        IEnumerable Begin(Ui ui)
        {
            var scene = new Scene(ui);
            yield return null;
            yield return steps(scene);
        }
    }

    private sealed record File(string Name, int Size);

    // A Table with a column for the name and one for the size, of `c2 a1 d1 b2`.
    private sealed class Scene
    {
        internal Scene(Ui ui)
        {
            Ui = ui;
            Files = ui.Records(
                [new("c", 2), new("a", 1), new("d", 1), new File("b", 2)], file => file.Name);
            Name = ui.TableColumn().Text("Name");
            Size = ui.TableColumn().Text("Size");
            Table = Shows(Name, Size);
        }

        internal Ui Ui { get; }

        internal Records<File> Files { get; }

        internal TableColumn Name { get; }

        internal TableColumn Size { get; }

        internal Table Table { get; }

        internal Table Shows(params TableColumn[] columns)
        {
            // As high as all rows: what a Table shows is what is in view.
            var table = Ui.Table().Multiple(true).Height(400)
                .Records(Files, file => new[] { file.Name, $"{file.Size}" }.Take(columns.Length))
                .Children(columns);
            Ui.Window().Child(table);
            return table;
        }

        internal void Keep()
        {
            Files.KeepSorted(Name, file => file.Name);
            Files.KeepSorted(Size, file => file.Size);
        }

        // What a Table shows, such as `a1 b2`, with a `*` for what is selected.
        internal string Shown(Table? table = null) =>
            string.Join(" ", RowsInView(table ?? Table).Select(row =>
                (row.Key.StartsWith('*') ? "*" : "") + row.Text.Replace("|", "")));

        internal IEnumerable Expect(
            string expected, Table? table = null, [CallerLineNumber] int line = 0)
        {
            yield return null;
            // With a screen that takes a frame, and many turns may come before.
            for (var watch = Stopwatch.StartNew();
                Shown(table) != expected && watch.Elapsed.TotalSeconds < 10;)
            {
                yield return null;
            }
            Check.Equal(expected, Shown(table), line);
        }

        // A click on the header of a column, by its place.
        internal void Click(int column, Table? table = null) =>
            Perform(ChildOf(table ?? Table, column), "click");

        // Those of the two columns, `^` for ascending, `v` for descending.
        internal string Arrows() =>
            string.Concat(new[] { Name, Size }.Select(column =>
                Property(column, "sort") switch
                {
                    "Enum(SortOrder(Ascending))" => "^",
                    "Enum(SortOrder(Descending))" => "v",
                    var other => other.Contains("None") ? "-" : other,
                }));
    }
}
