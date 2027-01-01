// Values, signals, and what a property takes.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class SignalTests
{
    public static void A_property_follows_a_signal_until_it_is_set() => Run(Steps);

    private static IEnumerable Steps(Ui ui)
    {
        var count = ui.State(1);
        var label = ui.Label().Text(count.Map(n => $"{n}"));
        ui.Window().Child(label);
        Check.Equal("String(\"1\")", Property(label, "text"));
        yield return null;
        count.Value++;
        Check.Equal(2, count.Value);
        yield return null;
        Check.Equal("String(\"2\")", Property(label, "text"));
        label.Text("fixed");
        count.Value = 3;
        yield return null;
        Check.Equal("String(\"fixed\")", Property(label, "text"));
    }

    public static void Every_type_of_property_takes_values_and_signals()
    {
        Run(Both);

        static IEnumerable Both(Ui ui)
        {
            byte[] bytes = [1, 2];
            string[] texts = ["a", "b"];
            var byValue = ui.Column()
                .Gap(1.5).Width(10).Height(Length.Auto).Visible(false).Justify(Justify.SpaceBetween)
                .Padding(new Insets(1, 2.5, 3, 4))
                .Children(
                    ui.Row().Width((Length)7).Padding(3),
                    ui.Select().Options(texts).Value("b"),
                    ui.Image().Data(bytes),
                    ui.Image().Data(new ReadOnlyMemory<byte>(bytes)));
            var bySignal = ui.Column()
                .Gap(ui.State(1.5)).Width(ui.State(10.0)).Height(ui.State(Length.Auto))
                .Visible(ui.State(false)).Justify(ui.State(Justify.SpaceBetween))
                .Padding(ui.State(new Insets(1, 2.5, 3, 4)))
                .Children(
                    ui.Row().Width(ui.State((Length)7)).Padding(ui.State(3.0)),
                    ui.Select().Options(ui.State(texts)).Value(ui.State("b")),
                    ui.Image().Data(ui.State(bytes)),
                    ui.Image().Data(ui.State(new ReadOnlyMemory<byte>(bytes))));
            ui.Window().Child(ui.Column().Children(byValue, bySignal));
            yield return null;
            Check.Contains("SpaceBetween", Describe(byValue));
            Check.Equal(Describe(byValue), Describe(bySignal));
        }
    }

    public static void Lengths_say_what_they_are()
    {
        Check.Equal("Auto", Length.Auto.ToString());
        Check.Equal("2.5", $"{(Length)2.5}");
        Check.That((Length)3 == new Length(3) && (Length)3 != Length.Auto);
    }

    public static void One_number_for_insets_is_for_all_sides()
    {
        Check.Equal(new Insets(8, 8, 8, 8), new Insets(8));
        Check.Equal(new Insets(8), (Insets)8);
        Check.Equal(new Insets(4, 0, 0, 2), new Insets(Top: 4, Left: 2));
        Check.Equal(new Insets(0), new Insets());
    }

    public static void Any_list_of_texts_will_do()
    {
        Run(Lists);

        static IEnumerable Lists(Ui ui)
        {
            string[] names = ["a", "", "b"];
            var selects = new[]
            {
                ui.Select().Options("a", "b"),
                ui.Select().Options(names.Where(name => name != "")),
                ui.Select().Options([.. names[..1], "b"]),
                ui.Select().Options(ui.State(new List<string> { "a", "b" })),
            };
            ui.Window().Child(ui.Column().Children(selects));
            yield return null;
            foreach (var select in selects)
            {
                Check.Equal(Describe(selects[0]), Describe(select));
            }
        }
    }

    public static void Texts_arrive_as_they_are()
    {
        Run(Texts);

        static IEnumerable Texts(Ui ui)
        {
            const string text = "a\0b Zo\u00eb \ud83d\ude00";
            var name = ui.State("");
            var input = ui.TextInput().Value(name).OnChange(name.Set);
            var label = ui.Label().Text(text);
            var bound = ui.Label().Text(ui.State(text));
            ui.Window().Child(ui.Column().Children(input, label, bound));
            yield return null;
            Check.Equal(Describe(label), Describe(bound));
            Perform(input, "type Zo\u00eb \ud83d\ude00");
            yield return null;
            Check.Equal("Zo\u00eb \ud83d\ude00", name.Value);
        }
    }

    public static void What_counts_as_a_change()
    {
        Run(Changes);

        static IEnumerable Changes(Ui ui)
        {
            ui.Window();
            var computed = 0;
            var state = ui.State<object?>(1);
            var derived = state.Map(value =>
            {
                computed++;
                return value;
            });
            bool IsChange(object? value)
            {
                var before = computed;
                state.Value = value;
                _ = derived.Value;
                return computed > before;
            }
            Check.That(!IsChange(1));
            Check.That(IsChange(1.0));
            Check.That(IsChange("text"));
            Check.That(!IsChange(new string("text")));
            Check.That(IsChange(double.NaN));
            Check.That(!IsChange(double.NaN));
            Check.That(IsChange(null));
            Check.That(!IsChange(null));
            // A record equals another one, but this may have been changed in place.
            var note = new Note("a");
            Check.That(IsChange(note));
            Check.That(!IsChange(new Note("a")));
            Check.That(IsChange(note));
            Check.That(IsChange(note));
            // When in doubt it is one.
            Check.That(IsChange(new Odd()));
            Check.That(IsChange(new Odd()));
            // What is in an array may be another picture, also for one who looks at a part.
            ReadOnlyMemory<byte> bytes = new byte[] { 1 };
            Check.That(IsChange(bytes));
            Check.That(IsChange(bytes));
            var picture = ui.State(bytes);
            var pictures = 0;
            var seen = picture.Map(_ => ++pictures);
            picture.Value = bytes;
            Check.Equal(2, seen.Value);
            yield break;
        }
    }

    private sealed record Note(string Text);

    private sealed class Odd
    {
        public override bool Equals(object? obj) => throw new InvalidOperationException();

        public override int GetHashCode() => 0;
    }

    public static void Signals_of_signals_are_current_at_once()
    {
        Run(Signals);

        static IEnumerable Signals(Ui ui)
        {
            ui.Window();
            var a = ui.State(1);
            var b = ui.State("x");
            var length = b.Map(text => text.Length);
            var runs = 0;
            var both = a.Combine(length, (one, two) =>
            {
                runs++;
                return one + two;
            });
            Check.Equal(2, both.Value);
            a.Value = 2;
            b.Value = "xy";
            Check.Equal(4, both.Value);
            // A signal that stays the same is no change for those after it.
            var before = runs;
            b.Value = "ab";
            Check.Equal(4, both.Value);
            Check.Equal(before, runs);
            yield break;
        }
    }

    public static void Signals_say_what_they_are_in_a_text()
    {
        Run(Texts);

        static IEnumerable Texts(Ui ui)
        {
            ui.Window();
            var name = ui.State("a");
            Check.Equal("<State a>", $"{name}");
            Check.Equal("<Signal 1>", $"{name.Map(text => text.Length)}");
            // It may be changing there.
            OnThread(() => Check.Equal("<State>", $"{name}"));
            yield break;
        }
    }

    public static void Signals_of_another_application_are_refused()
    {
        var different = "the signals or nodes belong to different applications";
        Run(Other);

        IEnumerable Other(Ui other)
        {
            other.Window();
            var foreign = other.State(7);
            var text = foreign.Map(n => $"{n}");
            var twice = foreign.Map(n => 2 * n);
            Check.Lines(
                [
                    $"Signal.Combine: {different}", $"Signal.Combine: {different}",
                    $"Label.Text: {different}", $"Column.Child: {different}",
                    "Signal.Map: takes a function, not null",
                ],
                Refusal(ui =>
                {
                    var both = ui.State(1).Combine(foreign, (a, b) => a + b);
                    // It has the value computed once.
                    Check.Equal(8, both.Value);
                    foreign.Value++;
                    // Also of a signal that has changed since.
                    Check.Equal(17, ui.State(1).Combine(twice, (a, b) => a + b).Value);
                    Check.Equal(8, both.Value);
                    ui.Label().Text(text).Text(both.Map(n => $"{n}"));
                    ui.Column().Child(other.Label());
                    // What could not be made is one error, whatever it is combined with.
                    ui.State(1).Map((Func<int, int>)null!).Combine(foreign, (a, b) => a + b);
                }));
            yield break;
        }
    }

    public static void After_the_end_signals_keep_their_value_and_calls_say_nothing()
    {
        Action? use = null;
        Run(Kept);
        Check.Equal("", Printed(() =>
        {
            use!();
            OnThread(use);
        }));

        IEnumerable Kept(Ui ui)
        {
            var count = ui.State(1);
            var next = count.Map(n => n + 1);
            var column = ui.Column();
            var window = ui.Window().Child(column);
            var button = ui.Button();
            use = () =>
            {
                Check.Equal(3, count.Value + next.Value);
                count.Value = 5;
                count.Set(5);
                Check.Equal(1, count.Value);
                Check.Equal(-1, count.Map(n => -n).Value);
                Check.Equal(3, count.Combine(next, (a, b) => a + b).Value);
                Check.Equal(4, ui.State(4).Value);
                // Nothing keeps an old value any more.
                Check.Equal(3, count.Map(n => n + next.Value).Value);
                column.Gap(-1).Gap(ui.State(-1.0)).Child(ui.Label()).Children(button, button)
                    .Insert(-1, button).Clear();
                button.OnClick(() => { }).Text((string)null!).Focus().Destroy();
                window.OnClosed(() => { }).Close();
                Check.That(!ui.Post(() => Check.That(false)));
                ui.CopyText("a");
                ui.PasteText(_ => Check.That(false));
                ui.Quit();
            };
            yield break;
        }
    }
}
