// Records, and the Table that shows them.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class RecordTests
{
    private const string Computes =
        "nothing can be changed while a signal, a text of a row or an order is computed";

    public static void Every_change_reaches_the_table()
    {
        InScene(Changes);

        static IEnumerable Changes(Scene scene)
        {
            var files = scene.Files;
            files.Put(new("e", 9));
            yield return scene.Expect("a4 b3 c2 d1 e9");
            files.Put(new("b", 7));
            yield return scene.Expect("a4 b7 c2 d1 e9");
            files.Insert(0, new("z", 5));
            files.Insert(6, new("y", 5));
            yield return scene.Expect("z5 a4 b7 c2 d1 e9 y5");
            Check.That(files.Remove("b"));
            yield return scene.Expect("z5 a4 c2 d1 e9 y5");
            files.SortBy(file => file.Size);
            yield return scene.Expect("d1 c2 a4 z5 y5 e9");
            // Equal ones keep their order.
            files.SortByDescending(file => file.Size);
            yield return scene.Expect("e9 z5 y5 a4 c2 d1");
            files.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));
            yield return scene.Expect("a4 c2 d1 e9 y5 z5");
            files.Sort(Comparer<File>.Create((a, b) => b.Size - a.Size));
            yield return scene.Expect("e9 y5 z5 a4 c2 d1");
            // Each is still found by its key.
            foreach (var name in new[] { "d", "c", "a", "z", "y", "e" })
            {
                Check.That(files.Update(name, file => file with { Size = file.Size + 10 }));
                Check.Equal(name, files.Get(name)!.Name);
            }
            yield return scene.Expect("e19 y15 z15 a14 c12 d11");
            files.Set(files.Where(file => file.Size > 14).Append(new("a", 2)));
            yield return scene.Expect("e19 y15 z15 a2");
        }
    }

    public static void They_read_like_a_list()
    {
        InScene(Reads);

        static IEnumerable Reads(Scene scene)
        {
            var files = scene.Files;
            Check.Equal(4, files.Count);
            Check.Equal(new File("b", 3), files[1]);
            Check.Throws<ArgumentOutOfRangeException>(() => _ = files[4]);
            Check.Equal("abcd", string.Concat(files.Select(file => file.Name)));
            Check.That(files.TryGet("c", out var found) && found.Size == 2);
            Check.That(!files.TryGet("x", out found) && found is null);
            Check.That(files.Get("x") is null);
            Check.Equal("<Records 4>", $"{files}");
            // A loop may change them.
            foreach (var file in files)
            {
                if (file.Size > 2)
                {
                    files.Remove(file.Name);
                }
            }
            Check.Equal(2, files.Count);
            yield return scene.Expect("c2 d1");
            // And each sees what there is when it begins.
            files.Update("d", file => file with { Size = 7 });
            Check.Equal("27", string.Concat(files.Select(file => file.Size)));
            files.SortByDescending(file => file.Size);
            Check.Equal("72", string.Concat(files.Select(file => file.Size)));
            Action<File> put = files.Put;
            put(new("e", 5));
            Check.Equal("725", string.Concat(files.Select(file => file.Size)));
            files.Remove("d");
            files.Insert(0, new("f", 1));
            Check.Equal("125", string.Concat(files.Select(file => file.Size)));
        }
    }

    public static void What_they_are_in_cannot_be_changed_from_outside()
    {
        InScene(Changes);

        static IEnumerable Changes(Scene scene)
        {
            var files = scene.Files;
            var all = files.Map(all => all).Value;
            Check.That(all is not (IList or ICollection<File>));
            // A loop over what the function gets may change the records too.
            foreach (var file in all)
            {
                files.Update(file.Name, file => file with { Size = file.Size + 1 });
                files.Remove("d");
            }
            Check.Equal(3, all.Count);
            Check.Equal(new File("b", 4), all[1]);
            yield return scene.Expect("a5 b4 c3");
        }
    }

    public static void Reading_all_copies_them_once_for_a_change()
    {
        InScene(Reads);

        static IEnumerable Reads(Scene scene)
        {
            var files = scene.Files;
            files.Set(Enumerable.Range(0, 100_000).Select(n => new File($"{n}", n)));
            var all = files.Map(all => all).Value;
            Check.Equal(0, files.First().Size);
            var before = GC.GetAllocatedBytesForCurrentThread();
            for (var i = 0; i < 100; i++)
            {
                Check.That(files.Any() && files.First().Size == 0 && all.First().Size == 0);
            }
            // One copy has 800 kB.
            Check.That(GC.GetAllocatedBytesForCurrentThread() - before < 400_000);
            yield break;
        }
    }

    public static void One_change_asks_for_one_row_and_none_for_nothing()
    {
        InScene(Changes);

        static IEnumerable Changes(Scene scene)
        {
            var files = scene.Files;
            files.Update("c", file => file with { Size = 5 });
            files.Put(new("d", 5));
            yield return scene.Expect("a4 b3 c5 d5");
            Check.Equal("cd", scene.Asked);
            scene.Asked = "";
            Check.That(!files.Update("missing", File (_) => throw new TimeoutException()));
            Check.That(!files.Remove("missing"));
            // They are in this order.
            files.SortBy(file => file.Name);
            yield return null;
            Check.Equal("", scene.Asked);
        }
    }

    public static void A_signal_follows_the_records()
    {
        InScene(Follows);

        static IEnumerable Follows(Scene scene)
        {
            var files = scene.Files;
            var runs = 0;
            var sizes = files.Map(all =>
            {
                runs++;
                return string.Join(" ", all.Select(file => file.Size));
            });
            Check.Equal("4 3 2 1", sizes.Value);
            files.SortBy(file => file.Size);
            files.Update("a", file => file with { Size = 0 });
            Check.Equal("1 2 3 0", sizes.Value);
            Check.Equal(2, runs);
            // Also if the function gives the list itself, which is the same one.
            var count = files.Map(all => all).Map(all => all.Count);
            files.Put(new("e", 1));
            Check.Equal(5, count.Value);
            files.Set([]);
            Check.Equal(0, count.Value);
            yield break;
        }
    }

    public static void The_selected_records_are_a_signal_that_follows_both()
    {
        Run(Follows);

        static IEnumerable Follows(Ui ui)
        {
            ui.Window();
            Item[] all = [new("a", 4), new("b", 3), new("c", 2), new("d", 1)];
            var items = ui.Records(all, item => item.Key);
            var chosen = ui.State<IReadOnlyList<string>>(["c", "a", "x", "c"]);
            var runs = 0;
            var shown = items.Selected(chosen).Map(found =>
            {
                runs++;
                return string.Join(" ", found.Select(item => $"{item.Key}{item.Size}"));
            });
            // In the order of the records, each once, and none for a key that there is not.
            Check.Equal("a4 c2", shown.Value);
            items.Put(new("c", 9));
            Check.Equal("a4 c9", shown.Value);
            // The same object, changed in place.
            all[0].Size = 5;
            items.Put(all[0]);
            Check.Equal("a5 c9", shown.Value);
            items.SortByDescending(item => item.Key);
            Check.Equal("c9 a5", shown.Value);
            items.Remove("a");
            Check.Equal("c9", shown.Value);
            items.Put(new("x", 1));
            Check.Equal("c9 x1", shown.Value);
            chosen.Value = ["b"];
            Check.Equal("b3", shown.Value);
            Check.That(ReferenceEquals(all[1], items.Selected(ui.State(new[] { "b" })).Value[0]));
            chosen.Value = [];
            Check.Equal("", shown.Value);
            // Without a selection no change of a record is a change.
            var before = runs;
            items.Put(new("b", 7));
            Check.Equal("", shown.Value);
            Check.Equal(before, runs);
            yield break;
        }
    }

    public static void Several_tables_until_they_get_others_or_go()
    {
        InScene(Tables);

        static IEnumerable Tables(Scene scene)
        {
            var (files, ui) = (scene.Files, scene.Ui);
            var second = scene.Shows(files, file => [file.Name.ToUpperInvariant()], 1);
            yield return scene.Expect("A B C D", second);
            files.Remove("a");
            yield return scene.Expect("B C D", second);
            yield return scene.Expect("b3 c2 d1");

            var others = ui.Records([1, 2], n => $"{n}");
            scene.Table.Records(others, n => [$"{n}", "!"]);
            yield return scene.Expect("1! 2!");
            // Neither changes what the other one has.
            files.Set([]);
            yield return scene.Expect("1! 2!");
            yield return scene.Expect("", second);
            others.Put(3);
            yield return scene.Expect("1! 2! 3!");
            second.Destroy();
            files.Put(new("e", 1));
            yield return null;
        }
    }

    public static void A_change_may_change_the_records_itself()
    {
        InScene(Changes);

        static IEnumerable Changes(Scene scene)
        {
            var files = scene.Files;
            Check.That(files.Update("b", b =>
            {
                files.Remove("a");
                files.Insert(0, new("z", 0));
                files.Insert(0, new("y", 0));
                return b with { Size = 8 };
            }));
            yield return scene.Expect("y0 z0 b8 c2 d1");
            // It was there.
            Check.That(files.Update("c", c =>
            {
                files.Remove("c");
                return c with { Size = 8 };
            }));
            yield return scene.Expect("y0 z0 b8 d1");
        }
    }

    public static void The_selection_goes_with_the_record()
    {
        InScene(Selects);

        static IEnumerable Selects(Scene scene)
        {
            var (files, table) = (scene.Files, scene.Table);
            var chosen = scene.Ui.State<IReadOnlyList<string>>(["b"]);
            var submitted = "";
            table.Selection(chosen).OnChange(chosen.Set)
                .OnSubmit(() => submitted += string.Join(" ", chosen.Value));
            files.SortBy(file => file.Size);
            yield return scene.Expect("d1 c2 *b3 a4");
            // Without a rest between the change and the user.
            files.Put(new("\u00e4", 9));
            yield return null;
            Perform(table, "select a d");
            yield return null;
            Check.Equal("d a", string.Join(" ", chosen.Value));
            Perform(table, "submit");
            yield return null;
            Check.Equal("d a", submitted);
            chosen.Value = ["\u00e4", "gone"];
            yield return scene.Expect("d1 c2 b3 a4 *\u00e49");
        }
    }

    public static void A_new_record_is_scrolled_to()
    {
        InScene(Scrolls);

        static IEnumerable Scrolls(Scene scene)
        {
            scene.Files.Set(Enumerable.Range(0, 200).Select(n => new File($"{n}", n)));
            scene.Files.Put(new("last", 0));
            scene.Table.ScrollTo("last");
            yield return Until(() => scene.Shown(scene.Table).EndsWith("last0"));
        }
    }

    public static void Any_changes_give_what_a_plain_list_gives()
    {
        var errors = new List<Exception>();
        InScene(Changes, errors);
        // Those with a key that was there.
        Check.That(errors.Count > 0);
        Check.That(errors.All(e => Without(e).StartsWith("Records.Insert: two records have")));
        errors.Clear();

        static IEnumerable Changes(Scene scene)
        {
            var files = scene.Files;
            var random = new Random(7);
            var plain = new List<File>();
            files.Set([]);
            for (var turn = 0; turn < 600; turn++)
            {
                var file = new File($"{random.Next(8)}", random.Next(4));
                var place = plain.FindIndex(one => one.Name == file.Name);
                switch (random.Next(8))
                {
                    case 0 or 1:
                        files.Put(file);
                        if (place >= 0)
                        {
                            plain[place] = file;
                        }
                        else
                        {
                            plain.Add(file);
                        }
                        break;
                    case 2:
                        var index = random.Next(plain.Count + 1);
                        files.Insert(index, file);
                        if (place < 0)
                        {
                            plain.Insert(index, file);
                        }
                        break;
                    case 3:
                        Check.Equal(place >= 0, files.Update(file.Name, _ => file));
                        if (place >= 0)
                        {
                            plain[place] = file;
                        }
                        break;
                    case 4:
                        Check.Equal(place >= 0, files.Remove(file.Name));
                        if (place >= 0)
                        {
                            plain.RemoveAt(place);
                        }
                        break;
                    case 5:
                        files.SortBy(one => one.Size);
                        plain = [.. plain.OrderBy(one => one.Size)];
                        break;
                    case 6:
                        files.SortByDescending(one => one.Size);
                        plain = [.. plain.OrderByDescending(one => one.Size)];
                        break;
                    default:
                        yield return null;
                        break;
                }
                if (turn % 3 == 0)
                {
                    for (var n = 0; n < 8; n++)
                    {
                        Check.Equal(plain.Find(one => one.Name == $"{n}"), files.Get($"{n}"));
                    }
                }
                Check.That(files.SequenceEqual(plain));
            }
            yield return scene.Expect(string.Join(" ", plain.Select(f => $"{f.Name}{f.Size}")));
        }
    }

    public static void Wrong_calls_are_errors_that_change_nothing()
    {
        var errors = new List<Exception>();
        InScene(Calls, errors);
        Check.Equal(0, errors.Count);

        IEnumerable Calls(Scene scene)
        {
            var (files, ui) = (scene.Files, scene.Ui);
            var first = Line(1);
            files.Insert(0, new("b", 1));
            files.Insert(5, new("e", 1));
            files.Insert(-1, new("e", 1));
            files.Set([new("x", 1), new("y", 1), new("x", 2)]);
            Check.That(files.Update("a", file => file with { Name = "b" }));
            files.Put(new("", 1));
            files.Put(new(null!, 1));
            files.Put(new("\ud800", 1));
            files.Set(null!);
            files.Update("a", _ => null!);
            Check.That(!files.Update("a", null!));
            files.SortBy((Func<File, int>)null!);
            files.Sort((Comparison<File>)null!);
            files.Get(null!);
            files.Remove(null!);
            Check.Equal(0, ui.Records([1, 1], n => $"{n}").Count);
            ui.Records([1], null!).Put(2);
            files.Map((Func<IReadOnlyList<File>, int>)null!);
            files.Selected((Signal<string[]>)null!);
            files.Selected(ui.State<string[]>([null!]));
            files.Get("\ud800");
            Check.That(!files.TryGet("\ud800", out _));
            Check.That(!files.Remove("\ud800"));
            Check.That(!files.Update("\ud800", file => file));
            files.Selected(ui.State<string[]>(["a", "\ud800"]));
            scene.Table.Records((Records<File>)null!, _ => []);
            scene.Table.Records(files, null!);
            yield return scene.Expect("a4 b3 c2 d1");
            Check.Equal("", scene.Asked);
            Check.Lines(
                Enumerable.Range(0, 27).Select(n => $"{n}"),
                errors.Select(error => $"{((NativaneException)error).Line - first}"));
            Check.Lines(
                [
                    "Records.Insert: two records have the key \"b\"",
                    "Records.Insert: there is no record 5, counted from 0, among 4",
                    "Records.Insert: takes a position counted from 0, not -1",
                    "Records.Set: two records have the key \"x\"",
                    "Records.Update: the key of a record cannot change from \"a\" to \"b\", put "
                        + "another record in",
                    "Records.Put: the key of a record cannot be empty",
                    "Records.Put: the key of a record has to be a text, not null",
                    "Records.Put: the key of a record has to be a text, not one with half of a "
                        + "surrogate pair",
                    "Records.Set: takes records, not null",
                    "Records.Update: the function has returned null, not the new record",
                    "Records.Update: takes a function, not null",
                    "Records.SortBy: takes a function, not null",
                    "Records.Sort: takes a function, not null",
                    "Records.Get: takes a key, not null",
                    "Records.Remove: takes a key, not null",
                    "Ui.Records: two records have the key \"1\"",
                    "Ui.Records: takes a function, not null",
                    "Records.Map: takes a function, not null",
                    "Records.Selected: takes a signal of keys, not null",
                    "Records.Selected: takes keys, not null",
                    .. new[] { "Get", "TryGet", "Remove", "Update", "Selected" }.Select(method =>
                        $"Records.{method}: takes a text, not one with half of a surrogate pair"),
                    "Table.Records: takes records, not null",
                    "Table.Records: takes a function, not null",
                ],
                errors.Select(Without));
            errors.Clear();
        }
    }

    public static void What_only_computes_changes_nothing()
    {
        var errors = new List<Exception>();
        InScene(Computing, errors);

        IEnumerable Computing(Scene scene)
        {
            var (files, ui) = (scene.Files, scene.Ui);
            var state = ui.State(0);
            var isFirst = true;
            files.SortBy(file =>
            {
                // Reading is allowed.
                if (isFirst)
                {
                    isFirst = false;
                    Check.That(files.TryGet("b", out _));
                    Check.That(!files.Remove("a"));
                    state.Set(1);
                }
                return file.Size;
            });
            yield return scene.Expect("d1 c2 b3 a4");
            Check.Equal(0, state.Value);
            Told($"Records.Remove: {Computes}", $"State.Set: {Computes}");

            scene.Table.Records(files, file =>
            {
                files.Set([]);
                return [file.Name, ""];
            });
            yield return scene.Expect("d c b a");
            yield return null;
            Told([.. Enumerable.Repeat($"Records.Set: {Computes}", 4)]);

            var count = files.Map(all =>
            {
                files.SortBy(file => file.Name);
                return all.Count;
            });
            Check.Equal(4, count.Value);
            var numbers = ui.Records([1], n =>
            {
                files.Set([]);
                return $"{n}";
            });
            Check.Equal(1, numbers.Get("1"));
            yield return null;
            yield return null;
            Told($"Records.SortBy: {Computes}", $"Records.Set: {Computes}");

            // The key of one record as well.
            var isSetting = false;
            var keyed = ui.Records([1], n =>
            {
                if (isSetting)
                {
                    state.Set(1);
                }
                return $"{n}";
            });
            isSetting = true;
            keyed.Put(2);
            Check.Equal(0, state.Value);
            yield return null;
            yield return null;
            Told($"State.Set: {Computes}");
        }

        void Told(params string[] expected)
        {
            Check.Lines(expected, errors.Select(Without));
            errors.Clear();
        }
    }

    public static void A_record_that_was_replaced_meanwhile()
    {
        var errors = new List<Exception>();
        InScene(Replaces, errors);

        IEnumerable Replaces(Scene scene)
        {
            var files = scene.Files;
            bool While(string key, Action change) => files.Update(key, file =>
            {
                change();
                return file with { Size = file.Size + 1 };
            });
            While("a", () => files.Update("a", file => file with { Size = 99 }));
            While("b", () => files.Put(new("b", 98)));
            While("c", () => files.Set([new("a", 99), new("b", 98), new("c", 97), new("d", 1)]));
            While("d", () =>
            {
                files.Remove("d");
                files.Put(new("d", 96));
            });
            yield return scene.Expect("a99 b98 c97 d96");
            Check.Lines(
                "abcd".Select(key =>
                    $"Records.Update: the record \"{key}\" was replaced while Update changed it: "
                    + "make all of the change in one Update"),
                errors.Select(Without));
            errors.Clear();
            // What moves a record or changes another one replaces nothing.
            While("a", () =>
            {
                files.Put(new("b", 1));
                files.SortBy(file => file.Size);
            });
            yield return scene.Expect("b1 d96 c97 a100");
        }
    }

    public static void A_row_that_fails_stays_empty()
    {
        var errors = new List<Exception>();
        InScene(Fails, errors);

        IEnumerable Fails(Scene scene)
        {
            var (files, answers) = (scene.Files, new Dictionary<string, string[]?>());
            var first = Line(1);
            scene.Table.Records(files, file => file.Size == 77
                ? throw new TimeoutException("no")
                : answers.GetValueOrDefault(file.Name, [file.Name, "!"])!);
            yield return scene.Expect("a! b! c! d!");
            files.Put(new("b", 77));
            yield return scene.Expect("a!  c! d!");
            string[]?[] wrong = [["b"], ["b", "!", "!"], null, ["b", null!], ["b", "\ud83d"]];
            foreach (var answer in wrong)
            {
                answers["b"] = answer;
                files.Put(new("b", 1));
                yield return scene.Expect("a!  c! d!");
                yield return null;
            }
            yield return null;
            const string start = "Table.Records: the function has to return";
            const string each = $"{start} a text for each column, of which there are 2, not";
            Check.Lines(
                [
                    "Table.Records: TimeoutException: no",
                    $"{each} 1 as for the record \"b\"",
                    $"{each} 3 as for the record \"b\"",
                    $"{start} texts, not null, as for the record \"b\"",
                    $"{start} a text, not null, as for the record \"b\"",
                    $"{start} a text, not one with half of a surrogate pair, as for the record "
                        + "\"b\"",
                ],
                errors.Select(Without));
            Check.That(errors.All(error => ((NativaneException)error).Line == first));
            Check.That(errors[0].InnerException is TimeoutException);
            errors.Clear();
            answers.Clear();
            files.SortBy(file => file.Name);
            files.Put(new("b", 1));
            yield return scene.Expect("a! b! c! d!");
        }
    }

    public static void What_a_function_throws_leaves_the_method()
    {
        InScene(Throws);

        static IEnumerable Throws(Scene scene)
        {
            var (files, ui) = (scene.Files, scene.Ui);
            Action[] calls =
            [
                () => files.Update("a", File (_) => throw new TimeoutException()),
                () => files.SortBy(int (_) => throw new TimeoutException()),
                () => files.Sort((_, _) => throw new TimeoutException()),
                () => ui.Records([1], string (_) => throw new TimeoutException()),
                () => files.Map(int (_) => throw new TimeoutException()),
                () => files.KeepSorted(ui.TableColumn(), int (_) => throw new TimeoutException()),
                () => files.Set(files.Select(File (_) => throw new TimeoutException())),
            ];
            foreach (var call in calls)
            {
                Check.Throws<TimeoutException>(call);
            }
            Check.Throws<NullReferenceException>(() => files.Put(null!));
            // And nothing is left over from it.
            files.Update("a", file => file with { Size = 9 });
            files.Insert(0, new("e", 8));
            yield return scene.Expect("e8 a9 b3 c2 d1");
        }
    }

    public static void A_hundred_thousand_are_no_more_trouble_than_ten()
    {
        InScene(Many);

        static IEnumerable Many(Scene scene)
        {
            var files = scene.Files;
            files.Set(Enumerable.Range(0, 100_000).Select(n => new File($"{n}", n)));
            yield return null;
            scene.Asked = "";
            for (var n = 0; n < 1000; n++)
            {
                files.Update($"{n * 97}", file => file with { Size = 0 });
            }
            for (var n = 0; n < 1000; n++)
            {
                files.Insert(0, new($"new {n}", 1));
            }
            Check.Equal(99_999, files.Get("99999")!.Size);
            yield return Until(() => Rows(scene.Table).StartsWith("101000 rows"));
            Check.That(scene.Asked.Length < 2000);
        }
    }

    public static void A_hundred_thousand_that_are_kept_sorted_neither()
    {
        InScene(Many);

        static IEnumerable Many(Scene scene)
        {
            const int count = 300;
            var all = Enumerable.Range(0, 100_000).Select(n => new File($"{n}", 2 * n)).ToList();
            var sorted = scene.Ui.Records(all, file => file.Name);
            sorted.KeepSorted(scene.Ui.TableColumn(), file => file.Size);
            scene.Files.Set(all);
            yield return null;
            // That moves all records by one, but looks for none.
            var watch = Stopwatch.StartNew();
            for (var n = 0; n < count; n++)
            {
                scene.Files.Insert(0, new($"new {n}", 1));
            }
            var inserting = watch.Elapsed;
            watch.Restart();
            for (var n = 0; n < count; n++)
            {
                // Two places on.
                sorted.Update($"{n * 7}", file => file with { Size = file.Size + 5 });
            }
            var moving = watch.Elapsed;
            Check.Equal("1 2 0 3", string.Join(" ", sorted.Take(4).Select(file => file.Name)));
            // Many times that, if the places of all are written again.
            Check.That(
                moving < (10 * inserting) + TimeSpan.FromMilliseconds(500),
                $"{moving} for moving, {inserting} for inserting");
        }
    }

    public static void Those_that_are_kept_sorted_are_found_after_any_changes()
    {
        Run(Changes);

        static IEnumerable Changes(Ui ui)
        {
            ui.Window();
            var random = new Random(11);
            var files = ui.Records<File>([], file => file.Name);
            files.KeepSorted(ui.TableColumn(), file => file.Size);
            var plain = new Dictionary<string, File>();
            for (var turn = 0; turn < 5000; turn++)
            {
                var file = new File($"{random.Next(12)}", random.Next(9));
                if (random.Next(6) == 0)
                {
                    Check.Equal(plain.Remove(file.Name), files.Remove(file.Name));
                }
                else
                {
                    files.Put(file);
                    plain[file.Name] = file;
                }
                var name = $"{random.Next(12)}";
                Check.Equal(plain.GetValueOrDefault(name), files.Get(name));
                if (turn % 5 == 0)
                {
                    foreach (var one in plain.Values)
                    {
                        Check.Equal(one, files.Get(one.Name));
                    }
                    Check.That(files.Count == plain.Count);
                    Check.That(files.Select(one => one.Size).Order()
                        .SequenceEqual(files.Select(one => one.Size)));
                }
            }
            yield break;
        }
    }

    public static void Another_thread_is_told_to_post()
    {
        var errors = new List<Exception>();
        InScene(Calls, errors);

        IEnumerable Calls(Scene scene)
        {
            var (files, ui) = (scene.Files, scene.Ui);
            var first = Line(3);
            OnThread(() =>
            {
                files.Put(new("e", 1));
                files.Set([]);
                files.SortBy(int (_) => throw new TimeoutException());
                Check.That(!files.Remove("a"));
                Check.That(!files.Update("a", File (_) => throw new TimeoutException()));
                Check.That(files.Get("a") is null);
                ui.Records([1], string (_) => throw new TimeoutException());
                scene.Table.Records(files, _ => []);
                files.Map(int (_) => throw new TimeoutException());
                Check.Equal(0, files.Count);
                Check.Equal(0, files.ToArray().Length);
                // It has nothing to give, and is not told of a second time.
                var error = Check.Throws<NativaneException>(() => _ = files[0]);
                Check.Contains(
                    "Records.Item: this is another thread than that of the application: use "
                        + "Ui.Post",
                    error.Message);
                Check.Equal("<Records>", $"{files}");
                ui.Post(() => files.Put(new("f", 1)));
            });
            yield return scene.Expect("a4 b3 c2 d1 f1");
            Check.Lines(
                [
                    "Records.Put 0", "Records.Set 1", "Records.SortBy 2", "Records.Remove 3",
                    "Records.Update 4", "Records.Get 5", "Ui.Records 6", "Table.Records 7",
                    "Records.Map 8", .. OfStack("Records.Count 9", "Records.GetEnumerator 10"),
                ],
                Places(errors, first));
            Check.That(errors.All(error => error.Message.Contains("use Ui.Post")));
            errors.Clear();
        }
    }

    public static void After_the_end_every_thread_may_read_them()
    {
        Records<File>? files = null;
        InScene(Ends);
        var threads = Enumerable.Range(0, 4).Select(_ => new Thread(() =>
        {
            foreach (var key in new[] { "a", "z", "d" })
            {
                Check.Equal(key, files!.Get(key)?.Name);
            }
            Check.Equal(5, files!.Count);
        })).ToList();
        threads.ForEach(thread => thread.Start());
        threads.ForEach(thread => thread.Join());
        // And calls do nothing.
        files!.Put(new("b", 1));
        Check.Equal(3, files.Get("b")!.Size);
        // Another application does not take them.
        Check.Lines(
            ["Table.Records: the signals or nodes belong to different applications"],
            Refusal(ui => ui.Table().Records(files, file => [file.Name])));

        IEnumerable Ends(Scene scene)
        {
            files = scene.Files;
            // The places are not looked up again before the end.
            files.Insert(0, new("z", 5));
            yield break;
        }
    }

    public static void After_the_end_looking_for_a_record_changes_nothing()
    {
        const int count = 50_000;
        for (var round = 0; round < 5; round++)
        {
            Records<File>? files = null;
            InScene(Ends);
            // None has the place in which it was found before. All threads look at once.
            using var start = new Barrier(4);
            var wrong = 0;
            var threads = Enumerable.Range(0, 4).Select(of => new Thread(() =>
            {
                start.SignalAndWait();
                for (var n = of; n < count; n += count / 20)
                {
                    try
                    {
                        if (files!.Get($"{n}")?.Name != $"{n}")
                        {
                            Interlocked.Increment(ref wrong);
                        }
                    }
                    catch (Exception)
                    {
                        Interlocked.Increment(ref wrong);
                    }
                }
            })).ToList();
            threads.ForEach(thread => thread.Start());
            threads.ForEach(thread => thread.Join());
            Check.Equal(0, wrong);

            IEnumerable Ends(Scene scene)
            {
                files = scene.Ui.Records(
                    Enumerable.Range(0, count).Select(n => new File($"{n}", n)), file => file.Name);
                files.Insert(0, new("first", 0));
                yield break;
            }
        }
    }

    public static void A_table_keeps_its_records_and_function_until_it_goes()
    {
        Run(Keeps);

        static IEnumerable Keeps(Ui ui)
        {
            var column = ui.Column();
            ui.Window().Child(column);
            var (stays, goes, replaced) = (Make(ui, column), Make(ui, column), Make(ui, column));
            Destroy(goes.Table);
            Replace(ui, replaced.Table);
            yield return UntilCollected(() => !goes.Thing.IsAlive && !replaced.Thing.IsAlive);
            yield return UntilCollected(() => IsGone(goes.Signal) && IsGone(replaced.Signal));
            Check.That(stays.Thing.IsAlive && !IsGone(stays.Signal));
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static (WeakReference Table, WeakReference Thing, ulong Signal) Make(Ui ui, Column column)
        {
            var thing = new object();
            var records = ui.Records([1], n => $"{n}");
            var table = ui.Table().Child(ui.TableColumn());
            // It holds the records, their function and the Table.
            table.Records(records, n => [$"{records.Get("1")} {n} {thing} {table.Handle}"]);
            column.Child(table);
            return (new(table), new(thing), records.Handle);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Destroy(WeakReference table) => ((Table)table.Target!).Destroy();

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Replace(Ui ui, WeakReference table) =>
            ((Table)table.Target!).Records(ui.Records([2], n => $"{n}"), n => [$"{n}"]);
    }

    public static void Records_that_nobody_uses_any_more_are_released()
    {
        Run(Releases);

        static IEnumerable Releases(Ui ui)
        {
            ui.Window();
            yield return null;
            var handles = new List<ulong>();
            for (var i = 0; i < 100; i++)
            {
                Make(ui, handles);
            }
            yield return UntilCollected(() => handles.All(IsGone));
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Make(Ui ui, List<ulong> handles)
        {
            var records = ui.Records([1], n => $"{n}");
            // Each function holds its own signal, through the variables that all share.
            Signal<int>? count = null, some = null;
            count = records.Map(all => all.Count < 0 ? count!.Value + records.Count : 1);
            some = records.Selected(ui.State(new[] { "1" }))
                .Map(found => found.Count < 0 ? some!.Value : 1);
            handles.AddRange([records.Handle, count.Handle, some.Handle]);
        }
    }

    // Returns the errors in `errors`, or has none without it.
    private static void InScene(Func<Scene, IEnumerable> steps, List<Exception>? errors = null)
    {
        Run(Begin, errors is null ? null : errors.Add);

        IEnumerable Begin(Ui ui)
        {
            var scene = new Scene(ui);
            yield return null;
            yield return scene.Expect("a4 b3 c2 d1");
            scene.Asked = "";
            yield return steps(scene);
            yield return null;
            yield return null;
        }
    }

    private sealed record File(string Name, int Size);

    // One that can be changed in place.
    private sealed class Item(string key, int size)
    {
        internal string Key { get; } = key;

        internal int Size { get; set; } = size;
    }

    // An application with a Table of files, `a` to `d`.
    private sealed class Scene
    {
        internal Scene(Ui ui)
        {
            Ui = ui;
            Files = ui.Records(
                [new("a", 4), new("b", 3), new("c", 2), new File("d", 1)], file => file.Name);
            Table = Shows(
                Files,
                file =>
                {
                    Asked += file.Name;
                    return [file.Name, $"{file.Size}"];
                },
                2);
        }

        internal Ui Ui { get; }

        internal Records<File> Files { get; }

        internal Table Table { get; }

        // The names for which texts were made since the last look.
        internal string Asked { get; set; } = "";

        // A Table in a window of its own.
        internal Table Shows<T>(Records<T> records, Func<T, IEnumerable<string>> texts, int columns)
        {
            // As high as all rows: what a Table shows is what is in view.
            var table = Ui.Table().Multiple(true).Height(400).Records(records, texts)
                .Children(Enumerable.Range(0, columns).Select(_ => Ui.TableColumn()));
            Ui.Window().Child(table);
            return table;
        }

        // What a Table shows, such as `a4 b3`, with a `*` for what is selected.
        internal string Shown(Table table) =>
            string.Join(" ", RowsInView(table).Select(row =>
                (row.Key.StartsWith('*') ? "*" : "") + row.Text.Replace("|", "")));

        // In a later turn if it is not there yet.
        internal IEnumerable Expect(
            string expected, Table? table = null, [CallerLineNumber] int line = 0)
        {
            yield return null;
            // With a screen that takes a frame, and many turns may come before.
            for (var watch = Stopwatch.StartNew();
                Shown(table ?? Table) != expected && watch.Elapsed.TotalSeconds < 10;)
            {
                yield return null;
            }
            Check.Equal(expected, Shown(table ?? Table), line);
        }
    }
}
