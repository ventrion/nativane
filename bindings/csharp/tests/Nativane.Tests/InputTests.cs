// What a function that computes a signal may read: the inputs of the signal (ADR 0036).
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class InputTests
{
    public static void What_is_no_input_is_told_with_the_line_of_the_signal()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            var (amount, tip) = (ui.State(100), ui.State(10));
            first = Line(1);
            var share = amount.Map(n => n + tip.Value);
            // The value is the one that was computed.
            Check.Equal(110, share.Value);
            var twice = tip.Map(n => 2 * n);
            var both = amount.Combine(tip, (a, b) => a + b + twice.Value);
            Check.Equal(130, both.Value);
        });
        Check.Lines(["Signal.Map 0", "Signal.Combine 4"], Places(errors, first));
        Check.Lines(
            [
                "Signal.Map: this state is read but is no input: name it with Combine",
                "Signal.Combine: this signal is read but is no input: name it with Combine",
            ],
            errors.Select(Without));
    }

    public static void Records_that_are_read_are_told_of_too()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            var names = ui.Records(["Ada", "Bob"], name => name);
            var (chosen, tip) = (ui.State("Ada"), ui.State(10));
            first = Line(1);
            Check.Equal("Ada", chosen.Map(key => names.Get(key) ?? "").Value);
            Check.Equal(2, chosen.Map(_ => names.Count).Value);
            chosen.Map(_ => names.TryGet("Ada", out var _));
            chosen.Map(_ => names[0] + string.Concat(names));
            // Its own.
            Check.That(names.Map(all => all.Count == names.Count).Value);
            Check.That(!names.Map(all => all.Count > tip.Value).Value);
        });
        Check.Lines(
            ["Signal.Map 0", "Signal.Map 1", "Signal.Map 2", "Signal.Map 3", "Records.Map 6"],
            Places(errors, first));
        const string reason = "these records are read but are no input: name what Selected or Map "
            + "makes of them with Combine";
        Check.Lines(
            [
                .. Enumerable.Repeat($"Signal.Map: {reason}", 4),
                "Records.Map: this state is read but is no input: name it with Combine",
            ],
            errors.Select(Without));
    }

    public static void A_line_is_told_of_once()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            var (amount, tip) = (ui.State(100), ui.State(10));
            first = Line(3);
            for (var i = 0; i < 3; i++)
            {
                amount.Map(n => n + tip.Value + tip.Value);
            }
            amount.Map(n => n - tip.Value);
        });
        Check.Lines(["Signal.Map 0", "Signal.Map 2"], Places(errors, first));
    }

    public static void Inputs_and_nested_functions_are_read()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            var (a, b) = (ui.State(1), ui.State(2));
            var twice = b.Map(n => n + b.Value);
            var both = a.Combine(twice, (_, _) => a.Value + twice.Value);
            Check.Equal(5, both.Value);
            b.Value = 3;
            Check.Equal(7, both.Value);
            // A signal that is made within a function has inputs of its own.
            Check.That(a.Map(_ => b.Map(n => n + b.Value).Handle != 0).Value);
            first = Line(1);
            var hidden = a.Map(n => n + b.Map(m => -m).Value);
            Check.Equal(-2, hidden.Value);
        });
        Check.Lines(["Signal.Map 0"], Places(errors, first));
    }

    public static void It_is_told_once_and_not_at_each_change()
    {
        var errors = new List<Exception>();
        Run(Changes, errors.Add);
        Check.Equal(1, errors.Count);

        static IEnumerable Changes(Ui ui)
        {
            var (amount, tip) = (ui.State(100), ui.State(10));
            var label = ui.Label().Text(amount.Map(n => $"{(n > 100 ? n + tip.Value : n)}"));
            ui.Window().Child(label);
            yield return null;
            for (var i = 0; i < 3; i++)
            {
                amount.Value++;
                yield return null;
            }
            Check.Equal("String(\"113\")", Property(label, "text"));
        }
    }

    public static void What_computes_no_signal_reads_what_it_likes()
    {
        var seen = new List<string>();
        Run(Reads);
        Check.Lines(["build", "click", "posted"], seen);

        IEnumerable Reads(Ui ui)
        {
            var unit = ui.State("kB");
            var size = unit.Map(text => text.Length);
            void See(string what)
            {
                Check.Equal(size.Value, unit.Value.Length);
                seen.Add(what);
            }
            See("build");
            var button = ui.Button().OnClick(() =>
            {
                See("click");
                ui.Post(() => See("posted"));
            });
            ui.Window().Child(button);
            yield return null;
            Perform(button, "click");
            foreach (var wait in Until(() => seen.Count == 3))
            {
                yield return wait;
            }
        }
    }

    public static void Nothing_is_changed_while_a_signal_is_computed()
    {
        const string why =
            "nothing can be changed while a signal, a text of a row or an order is computed";
        Check.Lines(
            [
                $"State.Value: {why}", $"State.Set: {why}", $"Ui.CopyText: {why}",
                $"Ui.PasteText: {why}",
            ],
            Refusal(ui =>
            {
                var (a, b) = (ui.State(1), ui.State(2));
                a.Map(_ => b.Value = 3);
                a.Map(n =>
                {
                    b.Set(3);
                    ui.CopyText("x");
                    ui.PasteText(_ => { });
                    return n;
                });
                Check.Equal(2, b.Value);
            }));
    }

    // For a function that only the library knows of.
    public static unsafe void What_the_library_refuses_has_not_changed()
    {
        Check.Lines(
            ["State.Value 2"],
            Refusal(ui =>
            {
                var state = ui.State(0);
                var data = (void*)GCHandle.ToIntPtr(GCHandle.Alloc(state));
                _ = nva_derived_new(ui.Handle, null, 0, &Increase, data, &Free);
                Check.Equal(0, state.Value);
            }).Select(text => $"{text.Split(':')[0]} {text.Split(':').Length}"));
    }

    [UnmanagedCallersOnly]
    private static unsafe int Increase(void* data)
    {
        ((State<int>)GCHandle.FromIntPtr((nint)data).Target!).Value++;
        return 1;
    }

    [UnmanagedCallersOnly]
    private static unsafe void Free(void* data) => GCHandle.FromIntPtr((nint)data).Free();

    // The library does not know of a function that computes a signal which cannot be made.
    public static void Nor_while_one_that_cannot_be_made_is()
    {
        Run(Other);

        static IEnumerable Other(Ui other)
        {
            other.Window();
            var foreign = other.State(1);
            var errors = Refusal(ui =>
            {
                var (a, b) = (ui.State(1), ui.State(2));
                a.Combine(foreign, (n, _) => b.Value = n);
                Check.Equal(2, b.Value);
            });
            Check.Equal(2, errors.Length);
            Check.Contains("State.Value: nothing can be changed", errors[1]);
            yield break;
        }
    }
}
