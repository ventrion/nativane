// The handle of an extension: a class of its own, which is used like those of Nativane. The tests
// of the bindings for Go and Python are the model. Without a screen the library is a stand-in, and
// with GTK it shows a widget.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Threading.Tasks;
using Nativane.Extensions;
using Nativane.ExtensionTest;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class ExtensionTests
{
    public static void HasWhatEveryNodeHas()
    {
        Run(Steps);
        Check.Equal(0, Testing.Count);

        static IEnumerable Steps(Ui ui)
        {
            var menu = ui.Menu().Child(ui.MenuItem().Text("Reset"));
            var number = new Stepper(ui).Id("number").Width(120).Grow(1).Enabled(ui.State(false));
            var same = number.AccessibleLabel("Amount").ContextMenu(menu);
            Check.That(ReferenceEquals(same.Focus().ScrollIntoView(), number));
            ui.Window().Child(ui.Column().Child(number));
            yield return null;
            Check.Equal("String(\"number\")", Library.Property(number, "id"));
            Check.Equal("String(\"Stepper\")", Library.Property(number, "kind_name"));
            Check.Equal("Bool(false)", Library.Property(number, "enabled"));
            Check.Contains("more", Library.PartsOf(number));
        }
    }

    public static void SharedAndOwnMethodsChainInAnyOrder()
    {
        var followed = new List<double>();
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["2", "3"], followed.Select(Text));
        Check.Lines(
            ["Stepper.Width", "Stepper.Amount", "Stepper.Grow", "Stepper.Reset", "Stepper.Amount"],
            told.Select(e => e.Method));
        Check.That(told.All(e => e.Line == told[0].Line && e.Line > 0));

        IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui);
            // A shared one, an own one, a shared one, an own one.
            Stepper chained = number.Width(200).Amount(5).Grow(1).Unit("m").Focus().Wrap(true);
            Check.That(ReferenceEquals(chained, number));
            ui.Window().Child(chained);
            var signal = ui.State(2.0);
            number.Width(100).Follow(signal, followed.Add).Amount(7);
            yield return null;
            Check.Equal(7, Testing.Amount);
            signal.Value = 3;
            number.Visible(true).Amount(8);
            Check.Equal(8, Testing.Amount);
            yield return null;
            // After the end of the node each of them is refused.
            number.Destroy();
            number.Width(1).Amount(9).Grow(1).Reset().Amount(10);
            Check.Equal(0, Testing.Count);
        }
    }

    public static void APropertyTakesAValueOrFollowsASignal()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Stepper.Amount: the amount cannot be -1"], told.Select(Without));

        static IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui).Amount(2);
            ui.Window().Child(number);
            Check.Equal(2, Testing.Amount);
            var (first, second) = (ui.State(3.0), ui.State(4.0));
            number.Amount(first);
            Check.Equal(2, Testing.Amount);
            yield return null;
            Check.Equal(3, Testing.Amount);
            Value("3", number);
            number.Amount(second.Map(n => n));
            first.Value = 30;
            yield return null;
            Check.Equal(4, Testing.Amount);
            number.Amount(5.5);
            Check.Equal(5.5, Testing.Amount);
            second.Value = 40;
            yield return null;
            Check.Equal(5.5, Testing.Amount);
            Check.Equal(4, Testing.Given);
            Value("5.5", number);
            // One that is refused changes nothing.
            number.Amount(second).Amount(-1);
            yield return null;
            Check.Equal(40, Testing.Amount);
            // A number for an agent is written as C writes it, in every language.
            (double, string)[] all =
            [
                (0.0000001, "1e-07"), (double.PositiveInfinity, "inf"), (0.1, "0.1"), (1e21, "1e+21"),
                (1.0 / 3, "0.3333333333333333"), (123456789, "123456789"),
                (0.1 + 0.2, "0.30000000000000004"),
            ];
            foreach (var (value, text) in all)
            {
                number.Amount(value);
                Value(text, number);
            }
        }
    }

    public static void ASignalThatIsCollectedIsFollowedStill()
    {
        Run(Steps);

        static IEnumerable Steps(Ui ui)
        {
            var state = ui.State(1.0);
            ui.Window().Child(Follow(ui, state));
            yield return null;
            Collect();
            state.Value = 4;
            yield return null;
            Check.Equal(8, Testing.Amount);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static Stepper Follow(Ui ui, State<double> state) =>
            new Stepper(ui).Amount(state.Map(now => now * 2));
    }

    public static void AHandlerRunsInTheNextTurnAndReplacesTheOneBefore()
    {
        var log = new List<string>();
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(
            ["Stepper.OnChange: InvalidOperationException: no"], told.Select(Without));

        IEnumerable Steps(Ui ui)
        {
            Testing.Begin(7, false);
            var number = new Stepper(ui);
            number.OnChange(_ => log.Add("it was replaced"));
            number.OnChange(now => log.Add($"first {Text(now)}"));
            ui.Window().Child(number);
            yield return null;
            Testing.Idle();
            Testing.Step(1);
            Check.Equal(0, log.Count);
            yield return null;
            Check.Lines(["first 7", "first 8"], log);
            Value("8", number);
            var held = Hold(number, log);
            Testing.Step(1);
            Testing.Step(1);
            yield return null;
            Check.Lines(["first 7", "first 8", "held 1024", "next 10"], log);
            yield return UntilCollected(() => !held.IsAlive);
            number.OnChange((double _) => throw new InvalidOperationException("no"));
            Testing.Step(1);
            yield return null;
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Hold(Stepper number, List<string> log)
        {
            var held = new byte[1024];
            number.OnChange(_ =>
            {
                number.OnChange(Next(log));
                log.Add($"held {held.Length}");
            });
            return new WeakReference(held);
        }

        // With nothing but the list.
        static Action<double> Next(List<string> log) => now => log.Add($"next {Text(now)}");
    }

    public static void AnAsyncHandlerGoesOnWhereTheHandlersRun()
    {
        var told = new List<NativaneException>();
        var line = 0;
        Run(Steps, told.Add);
        Check.Lines(["Stepper.OnChange: InvalidOperationException: no"], told.Select(Without));
        Check.Equal(line, told[0].Line);

        IEnumerable Steps(Ui ui)
        {
            var state = ui.State(0.0);
            line = Line(1);
            var number = new Stepper(ui).OnChange(async now =>
            {
                await Task.Yield();
                state.Value = now;
                throw new InvalidOperationException("no");
            });
            ui.Window().Child(number);
            yield return null;
            Testing.Step(3);
            yield return Until(() => state.Value == 3);
            yield return null;
        }
    }

    public static void AnEventThatWaitsEndsWithAValueThatIsSet()
    {
        var log = new List<double>();
        Run(Steps);

        IEnumerable Steps(Ui ui)
        {
            Testing.Begin(7, false);
            ui.Window().Child(new Stepper(ui).Amount(5).OnChange(log.Add));
            yield return null;
            Testing.Idle();
            yield return null;
            Check.Equal(0, log.Count);
        }
    }

    public static void AnEventTakesItsTurnAmongThePostedFunctions()
    {
        var log = new List<string>();
        Run(Steps);

        IEnumerable Steps(Ui ui)
        {
            ui.Window().Child(new Stepper(ui).OnChange(now => log.Add($"heard {Text(now)}")));
            yield return null;
            ui.Post(() => log.Add("before"));
            Testing.Step(1);
            ui.Post(() => log.Add("after"));
            yield return null;
            Check.Lines(["before", "heard 1", "after"], log);
        }
    }

    public static void WhatIsPostedAfterAnEventFindsTheWidgetCompared()
    {
        var seen = new List<double>();
        Run(Steps);

        IEnumerable Steps(Ui ui)
        {
            ui.Window().Child(new Stepper(ui).Amount(ui.State(1.0)).OnChange(_ => { }));
            yield return null;
            // Nobody takes the edits over, so they are undone before what follows the last of them.
            for (var i = 0; i < 3; i++)
            {
                Testing.Step(1);
                ui.Post(() => seen.Add(Testing.Amount));
            }
            yield return null;
            Check.Lines(["4", "4", "1"], seen.Select(Text));
        }
    }

    public static void WhatTheUserDoesIsNotOverwritten()
    {
        Run(Steps);

        static IEnumerable Steps(Ui ui)
        {
            var state = ui.State(1.0);
            var number = new Stepper(ui).Amount(state);
            ui.Window().Child(number);
            yield return null;
            // The handler sets the state: the widget has it all already.
            number.OnChange(state.Set);
            var given = Twice(1);
            yield return null;
            Check.Equal(3, state.Value);
            Check.Equal(3, Testing.Amount);
            Check.Equal(given, Testing.Given);
            // It changes the value, here to what the state has already.
            number.OnChange(now => state.Value = Math.Min(now, 3));
            given = Twice(1);
            yield return null;
            Check.Equal(3, state.Value);
            Check.Equal(3, Testing.Amount);
            Check.Equal(given + 1, Testing.Given);
            Value("3", number);
            // It does nothing: an edit that nobody takes over is undone.
            number.OnChange(_ => { });
            given = Twice(1);
            yield return null;
            Check.Equal(3, Testing.Amount);
            Check.Equal(given + 1, Testing.Given);
            state.Value = 4;
            yield return null;
            Check.Equal(4, Testing.Amount);
            // But not without a signal, and the last of two values counts.
            number.Amount(1).OnChange(now => { number.Amount(now * 10); });
            given = Twice(1);
            yield return null;
            Check.Equal(30, Testing.Amount);
            Check.Equal(given + 1, Testing.Given);
            number.OnChange(_ => { }).Reset();
            Check.Equal(0, Testing.Amount);
            yield return null;
            Value("0", number);
            // One that is given after a call waits for the event of that.
            number.Reset().Amount(4);
            Testing.Step(1);
            number.Amount(6);
            yield return null;
            Check.Equal(6, Testing.Amount);
            Value("6", number);
            Testing.Step(1);
            yield return null;
            Check.Equal(7, Testing.Amount);
        }

        static int Twice(double by)
        {
            var given = Testing.Given;
            Testing.Step(by);
            Testing.Step(by);
            return given;
        }
    }

    public static void PropertiesEventsAndCallsHaveEveryTypeOfValue()
    {
        var log = new List<string>();
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(
            [
                "Stepper.Unit: the unit \"a unit that is too long\" is too long",
                "Stepper.Tone: there is no such tone",
                "Stepper.Unit: takes a text, not null",
                "Stepper.Rename: takes a text, not null",
            ],
            told.Select(Without));

        IEnumerable Steps(Ui ui)
        {
            var (wraps, unit, look) = (ui.State(true), ui.State("m"), ui.State(Tone.Strong));
            var number = new Stepper(ui).Wraps(wraps).Unit(unit).Tone(look)
                .OnWrapsChange(now =>
                {
                    log.Add(Text(now));
                    wraps.Value = now;
                })
                .OnUnitChange(now =>
                {
                    log.Add(now);
                    unit.Value = now;
                })
                .OnToneChange(now =>
                {
                    log.Add(Text(now));
                    look.Value = now;
                });
            ui.Window().Child(number);
            yield return null;
            Check.Equal((true, "m", Tone.Strong), Testing.Has);
            number.Wrap(false).Rename("km").Paint(Tone.Plain);
            Check.Equal((false, "km", Tone.Plain), Testing.Has);
            Check.Equal(0, log.Count);
            yield return null;
            Check.Lines(["False", "km", "Plain"], log);
            Check.Equal((false, "km", Tone.Plain), (wraps.Value, unit.Value, look.Value));
            Check.Equal(3, Testing.Given);
            number.Wraps(true).Unit("s").Tone(Tone.Strong);
            Check.Equal((true, "s", Tone.Strong), Testing.Has);
            number.Unit("").Unit("s");
            yield return null;
            number.Unit("a unit that is too long").Tone((Tone)7);
            number.Unit((string)null!).Rename(null!);
            Check.Equal((true, "s", Tone.Strong), Testing.Has);
        }
    }

    public static void WhatIsNullIsAnError()
    {
        Check.Lines(
            [
                "Stepper.Amount: takes a signal, not null",
                "Stepper.OnChange: takes a handler, not null",
                "Stepper.OnAsk: takes a function, not null",
                "Stepper.Follow: takes a function, not null",
            ],
            Refusal(ui => new Stepper(ui).Amount((Signal<double>)null!)
                .OnChange((Action<double>)null!).OnAsk(null!)
                .Follow(ui.State(1), (Action<int>)null!)));
        Check.Throws<ArgumentNullException>(() => new Stepper(null!));
    }

    public static void AValueThatWaitedAndIsRefusedChangesNothing()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Stepper.Amount: the amount cannot be -1"], told.Select(Without));

        static IEnumerable Steps(Ui ui)
        {
            var state = ui.State(1.0);
            var number = new Stepper(ui).Amount(state).OnChange(state.Set);
            ui.Window().Child(number);
            yield return null;
            Testing.Step(1);
            number.Amount(-1);
            yield return null;
            Check.Equal(2, Testing.Amount);
            // The signal is still followed.
            state.Value = 8;
            yield return null;
            Check.Equal(8, Testing.Amount);
        }
    }

    public static void WhatAHandlerSaysOfAnEditIsDroppedWhenAnotherOneWaits()
    {
        Run(Steps);

        static IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui);
            ui.Window().Child(number);
            number.OnChange(now =>
            {
                if (now == 1)
                {
                    number.Amount(50);
                }
            });
            yield return null;
            Testing.Step(1);
            Testing.Step(1);
            yield return null;
            yield return null;
            Check.Equal(2, Testing.Amount);
        }
    }

    public static void ASignalWithoutAValueGivesNone()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Signal.Map: takes a function, not null"], told.Select(Without));

        static IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui).Amount(5);
            ui.Window().Child(number);
            yield return null;
            number.Amount(ui.State(1).Map((Func<int, double>)null!));
            yield return null;
            yield return null;
            Check.Equal(5, Testing.Amount);
        }
    }

    public static void AHandlerThatThrowsLeavesNothingBehind()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Stepper.OnChange: InvalidOperationException: no"], told.Select(Without));

        static IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui).Amount(ui.State(1.0))
                .OnChange((double _) => throw new InvalidOperationException("no"));
            ui.Window().Child(number);
            yield return null;
            Testing.Step(1);
            yield return null;
            // The edit that nobody has taken over is undone, and the next value is given at once.
            Check.Equal(1, Testing.Amount);
            number.Amount(3);
            Check.Equal(3, Testing.Amount);
        }
    }

    public static void AnAgentReadsWhatTheWidgetKeepsAndNotWhatItWasGiven()
    {
        Run(Steps);

        static IEnumerable Steps(Ui ui)
        {
            var state = ui.State(1.0);
            var number = new Stepper(ui).Amount(state);
            ui.Window().Child(number);
            yield return null;
            // The signal says 1, and the widget has gone from there to 8.
            Testing.Lead(8);
            yield return null;
            Check.Equal(2, Testing.Calls);
            Shows(8);
            state.Value = 2;
            yield return null;
            Shows(2);
            // What it was led to is no longer what it has.
            state.Value = 8;
            yield return null;
            Shows(8);
            Testing.Lead(9);
            yield return null;
            // A value takes the place of the signal also then.
            number.Amount(8);
            Shows(9);
            state.Value = 3;
            yield return null;
            Shows(9);
            Testing.Lead(10);
            number.Amount(9);
            yield return null;
            Shows(10);
            number.Amount(4);
            Shows(4);
            Testing.Lead(5);
            yield return null;
            Shows(5);
            // A status that there is not is as 0.
            Testing.KeepWith(2);
            number.Amount(4);
            Testing.KeepWith(1);
            Value("4", number);

            void Shows(double amount)
            {
                Check.Equal(amount, Testing.Amount);
                Value(Text(amount), number);
            }
        }
    }

    public static void AHandlerThatTakesOverWhatTheWidgetKeepsGivesNothingBack()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Stepper.Amount: the amount cannot be -1"], told.Select(Without));

        static IEnumerable Steps(Ui ui)
        {
            var state = ui.State(1.0);
            var number = new Stepper(ui).Amount(state).OnChange(state.Set);
            ui.Window().Child(number);
            yield return null;
            Testing.Lead(8);
            yield return null;
            Check.Equal(8, state.Value);
            Check.Equal(1, Testing.Calls);
            Value("8", number);
            state.Value = 1;
            yield return null;
            // It is known to have it still, also after a value that is refused.
            Check.Equal(2, Testing.Calls);
            Value("8", number);
            number.Amount(-1);
            Value("8", number);
            state.Value = 8;
            yield return null;
            Check.Equal(3, Testing.Calls);
            Check.Equal(8, Testing.Amount);
            Value("8", number);
        }
    }

    public static void TheLibraryLearnsThatAnEventWasHandled()
    {
        var log = new List<string>();
        Run(Steps);

        IEnumerable Steps(Ui ui)
        {
            // The handler rounds the number, which comes to the widget by three states.
            var (first, second, third) = (ui.State(0.0), ui.State(0.0), ui.State(0.0));
            var number = new Stepper(ui).Amount(third).OnChange(now =>
            {
                log.Add($"handler {Text(now)}{Testing.Heard}");
                first.Value = Math.Round(now);
            });
            number.Follow(first, second.Set).Follow(second, third.Set);
            ui.Window().Child(number);
            Testing.OnHeard(() =>
            {
                log.Add(Library.Property(number, "value"));
                return 0;
            });
            yield return null;
            Testing.Step(3.4);
            yield return Until(() => log.Count == 2);
            Check.Lines(["handler 3.4", "String(\"3\")"], log);
            Check.Equal("change 3;", Testing.Heard);
            // What the handler itself has posted comes before it too.
            log.Clear();
            number.OnChange((double _) => ui.Post(() => log.Add("posted")));
            Testing.Step(1);
            yield return Until(() => log.Count == 2);
            Check.Lines(["posted", "String(\"3\")"], log);
            Testing.OnHeard(null);
        }
    }

    public static void TheLibraryLearnsOfEachEventOnceAndWithoutAHandler()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Equal(1, told.Count);

        static IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui);
            ui.Window().Child(number);
            const string before = "change 99;change 99;limit 99;change 99;";
            yield return null;
            Testing.Step(60);
            Testing.Step(40);
            Testing.Step(-1);
            yield return null;
            yield return null;
            Check.Equal(before, Testing.Heard);
            // One that replaces itself takes none away, nor does one that fails.
            number.OnChange(_ =>
                number.OnChange((double _) => throw new InvalidOperationException("no")));
            Testing.Step(1);
            Testing.Step(-2);
            number.Amount(5).Rename("kg").Wrap(true);
            yield return null;
            yield return null;
            Check.Equal($"{before}change 5;limit 5;change 5;", Testing.Heard);
        }
    }

    public static void MuchThatIsPostedDoesNotBringItBeforeTheHandler()
    {
        var log = new List<string>();
        Run(Steps);
        Check.Lines(["before", "before", "handler", "after", "after", "change 1;"], log);

        IEnumerable Steps(Ui ui)
        {
            ui.Window().Child(new Stepper(ui).OnChange(_ => Note("handler")));
            yield return null;
            ui.Post(() => Work("before"));
            ui.Post(() => Work("before"));
            Testing.Step(1);
            ui.Post(() => Work("after"));
            ui.Post(() => Work("after"));
            yield return Until(() => Testing.Heard.Length > 0);
            Note("");
        }

        void Note(string name) => log.Add(name + Testing.Heard);

        void Work(string name)
        {
            // Each takes more than all of a turn has.
            var begun = System.Diagnostics.Stopwatch.StartNew();
            while (begun.Elapsed.TotalMilliseconds < 9)
            {
            }
            Note(name);
        }
    }

    public static void TheLibraryDoesNotLearnOfItOnceTheNodeHasEnded()
    {
        // The handler ends the node, or what it has posted does, or it ends the application.
        for (var way = 0; way < 3; way++)
        {
            Run(Steps);
            Check.Equal("", Testing.Heard);
            Check.Equal(0, Testing.Count);

            IEnumerable Steps(Ui ui)
            {
                var number = new Stepper(ui);
                Action end = way switch
                {
                    0 => () => number.Destroy(),
                    1 => () => ui.Post(() => number.Destroy()),
                    _ => () => ui.Quit(),
                };
                number.OnChange(_ => end());
                ui.Window().Child(ui.Column().Child(number));
                yield return null;
                Testing.Step(1);
                yield return null;
                yield return null;
                Check.Equal(0, Testing.Count);
            }
        }
    }

    public static void TheLibraryMayBeCalledWhenItLearnsOfAnEvent()
    {
        var line = 0;
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Stepper.ChangeHeard: it has ended"], told.Select(Without));
        Check.Equal(line, told[0].Line);

        IEnumerable Steps(Ui ui)
        {
            line = Line(1);
            ui.Window().Child(new Stepper(ui));
            yield return null;
            // It tells of another event within it.
            Testing.WhenHeard(2, false);
            Testing.Step(1);
            yield return Until(() => Testing.Heard == "change 1;change 3;");
            Testing.WhenHeard(0, true);
            Testing.Step(1);
            yield return Until(() => told.Count > 0);
        }
    }

    public static void AValueOfAnEnumThatIsUnknownRunsNoHandler()
    {
        var log = new List<string>();
        var told = new List<NativaneException>();
        var (handled, made) = (0, 0);
        Run(Steps, told.Add);
        Check.Lines(
            new[] { 7, 7, 8 }.Select(value => "Stepper.OnToneChange: the library tells the value "
                + $"{value}, which this binding does not know"),
            told.Select(Without));
        Check.Lines(
            new[] { handled, handled, made }.Select(line => $"{line}"),
            told.Select(e => $"{e.Line}"));

        IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui).Tone(ui.State(Tone.Plain));
            handled = Line(1);
            number.OnToneChange(now => log.Add(Text(now)));
            ui.Window().Child(number);
            yield return null;
            Testing.TellTone(7);
            Testing.TellTone(2);
            yield return null;
            Check.Lines(["Strong"], log);
            // The signal is compared as after every event.
            Testing.TellTone(7);
            yield return null;
            Check.Equal(Tone.Plain, Testing.Has.Tone);
            number.Destroy();
            // Without a handler, the line that has made the node.
            made = Line(1);
            var other = new Stepper(ui);
            ui.Window().Child(other);
            Testing.TellTone(8);
            yield return null;
        }
    }

    public static void ADrawingGoesToTheLibraryWithAllThatIsInIt()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(
            [
                "Stepper.Draw: the drawing is too large", "Stepper.Find: nothing is everywhere",
                "Stepper.Draw: takes a text, not null",
            ],
            told.Select(Without));

        static IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui);
            ui.Window().Child(number);
            var drawing = new StepperDrawing()
                .Dot((1.5, -2), 3, (0xff0000ff, -2))
                .Panel(new Rect(1, 2, 3, 4), true, Tone.Strong)
                .Sign("n\u00e9", [(5, 6)], "\u20ac b", [(7, 8), (9, 10)], 0.5)
                .Clear();
            yield return null;
            Check.That(ReferenceEquals(number.Draw(drawing), number));
            Has();
            Check.Equal(4, number.Count());
            Check.Equal((3, false), number.Find("\u20ac"));
            var (at, isLast) = number.Find(" b");
            Check.Equal((6, true), (at, isLast));
            // What is refused leaves the drawing as it was, and a result that is none is zero.
            for (var i = 0; i < 100; i++)
            {
                drawing.Clear();
            }
            number.Draw(drawing);
            Check.Equal((0, false), number.Find(""));
            number.Draw(new StepperDrawing().Sign(null!, [], "", [], 1));
            Has();
            number.Draw(null);
            Check.Equal(0, number.Count());
        }

        static void Has()
        {
            var (numbers, text) = Testing.Shown;
            Check.Lines(
                new[]
                {
                    2, 1.5, -2, 3, 0xff0000ff, -2, 3, 1, 2, 3, 4, 1, 2, 40, 3, 1, 5, 6, 5, 2, 7, 8, 9,
                    10, 0.5, 1,
                }.Select(Text),
                numbers.Select(Text));
            Check.Equal("n\u00e9\u20ac b", text);
        }
    }

    public static void AnEventMayHaveNoValueAndACallSeveral()
    {
        var log = new List<string>();
        Run(Steps);

        IEnumerable Steps(Ui ui)
        {
            var state = ui.State(96.0);
            var number = new Stepper(ui).Amount(state)
                .OnChange(now =>
                {
                    log.Add(Text(now));
                    state.Value = now;
                })
                .OnLimit(() => log.Add("limit"));
            ui.Window().Child(number);
            yield return null;
            number.Step(2, 3);
            Check.Equal(102, Testing.Amount);
            yield return null;
            Check.Lines(["98", "100", "limit", "102"], log);
        }
    }

    public static void ALibraryThatDoesNotServeIsAnErrorOfNew()
    {
        var errors = Refusal(ui =>
        {
            new Unserved(ui, Fault.Version).Width(1).Destroy();
            // Before 1.0 nothing is promised, so a newer library does not serve either.
            new Unserved(ui, Fault.Newer).Width(1);
            new Unserved(ui, Fault.Missing).Width(1);
            new Unserved(ui, Fault.Advised).Width(1);
            Check.Equal(0, Testing.Count);
        });
        Check.Lines(
            [
                "Unserved.new: the library has the version 0.1, and this needs 0.2",
                "Unserved.new: the library has the version 0.1, and this needs 0.0",
            ],
            errors[..2]);
        // A line, and not the places where .NET has looked.
        Check.Equal(
            "Unserved.new: the library nativane_nowhere cannot be loaded: there is none "
                + "beside the program, which runs on " + RuntimeInformation.RuntimeIdentifier,
            errors[2]);
        Check.Equal(errors[2] + ". Install it.", errors[3]);
        Check.Equal(4, errors.Length);
    }

    public static void APackageForAnotherNativaneIsAnExceptionOfNew()
    {
        var line = 0;
        NativaneException Thrown(Fault fault)
        {
            NativaneException? thrown = null;
            Run(Steps);
            return thrown!;

            IEnumerable Steps(Ui ui)
            {
                ui.Window();
                line = Line(1);
                thrown = Check.Throws<NativaneException>(() => new Unserved(ui, fault));
                yield return null;
            }
        }
        var older = Thrown(Fault.Older);
        Check.Equal(
            "Unserved.new: the package was made for an older Nativane: take a newer package",
            Without(older));
        Check.Equal(line, older.Line);
        Check.Contains("for a newer Nativane: take an older package", Thrown(Fault.Younger).Reason);
    }

    // One whose calls this Nativane does not have: tests/Older makes it.
    public static void APackageWhoseCallsAreGoneIsToldBeforeTheyAreMade()
    {
        // A program that is compiled ahead of time has its packages in it.
        if (RuntimeFeature.IsDynamicCodeSupported)
        {
            Check.Equal(
                "Dial.new: the package was made for an older Nativane: take a newer package "
                + "(App.cs:7)",
                Dial().Message);
        }

        [UnconditionalSuppressMessage(
            "Trimming", "IL2026:RequiresUnreferencedCode", Justification = "Not ahead of time.")]
        [UnconditionalSuppressMessage(
            "Trimming", "IL2075:DynamicallyAccessedMembers", Justification = "Not ahead of time.")]
        static Exception Dial()
        {
            var place = Path.Combine(AppContext.BaseDirectory, "older", "OlderPackage.dll");
            var dial = AssemblyLoadContext.Default.LoadFromAssemblyPath(place)
                .GetType("Nativane.Shapes.Bare.Dial", true)!;
            var make = dial.GetConstructors()[0];
            Exception? thrown = null;
            Run(Steps);
            return thrown!;

            IEnumerable Steps(Ui ui)
            {
                ui.Window();
                thrown = Check.Throws<TargetInvocationException>(
                    () => make.Invoke([ui, "App.cs", 7])).InnerException;
                yield return null;
            }
        }
    }

    public static void WithoutAScreenTheInstanceIsMadeAndItsWidgetIsNotShown()
    {
        var shown = 0;
        ShowWith(
            (_, _) =>
            {
                shown++;
                return -11;
            },
            () => Run(Steps));
        Check.Equal(1, shown);

        static IEnumerable Steps(Ui ui)
        {
            ui.Window().Child(new Stepper(ui).Amount(2));
            yield return null;
            Check.Equal(1, Testing.Count);
            Check.Equal(2, Testing.Amount);
        }
    }

    [Only(Platform.Headless)]
    public static void AWidgetThatCannotBeShownIsAnError()
    {
        Testing.ShowSomething(true);
        try
        {
            Check.Lines(
                [
                    "Stepper.new: there is a widget, and the library of Nativane has no function that "
                    + "shows the widget: it is built without the platform",
                ],
                Refusal(ui => new Stepper(ui)));
        }
        finally
        {
            Testing.ShowSomething(false);
        }
        Check.Equal(0, Testing.Count);
    }

    public static void ANodeWithoutItsWidgetIsDestroyed()
    {
        var node = 0UL;
        ShowWith(
            (of, _) =>
            {
                node = of;
                Check.Contains("NativeHost", Library.Describe(of));
                return -1;
            },
            () => Run(Steps, _ => { }));

        IEnumerable Steps(Ui ui)
        {
            ui.Window();
            yield return null;
            _ = new Stepper(ui);
            Check.That(node != 0);
            Check.Equal("the node was destroyed", Library.Describe(node));
            Check.Equal(0, Testing.Count);
        }
    }

    public static void TheInstanceIsFreedWhenItsNodeEnds()
    {
        var calls = 0;
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Equal(0, Testing.Count);
        Check.Lines(
            ["Stepper.Amount", "Stepper.OnChange", "Stepper.Reset", "Stepper.Width"],
            told.Select(e => e.Method));

        IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui).Amount(ui.State(1.0));
            ui.Window().Child(ui.Label());
            ui.Window().Child(number);
            number.OnChange(_ =>
            {
                calls++;
                number.Destroy();
            });
            yield return null;
            Testing.Step(1);
            Testing.Step(1);
            Check.Equal(1, Testing.Count);
            yield return null;
            Check.Equal(1, calls);
            Check.Equal(0, Testing.Count);
            number.Amount(2).OnChange(_ => { }).Reset().Width(1);
            Check.That(number.Size is null);
            var window = ui.Window();
            window.Child(new Stepper(ui));
            window.Close();
            Check.Equal(1, Testing.Count);
            yield return null;
            Check.Equal(0, Testing.Count);
            // The end of the application ends this one. The library tells of an event within `free`.
            _ = new Stepper(ui).Amount(ui.State(1.0)).OnChange(_ => calls++);
            Testing.TellOnFree();
        }
    }

    public static void TheHandleAndItsHandlersAreCollectedWithTheNode()
    {
        Run(Steps);

        static IEnumerable Steps(Ui ui)
        {
            var column = ui.Column();
            ui.Window().Child(column);
            var (number, held) = Make(ui, column);
            yield return null;
            Testing.Step(1);
            yield return null;
            Collect();
            Check.That(held.IsAlive);
            End(number);
            yield return UntilCollected(() => !number.IsAlive && !held.IsAlive);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static (WeakReference, WeakReference) Make(Ui ui, Column column)
        {
            var held = new byte[1024];
            var number = new Stepper(ui).Amount(ui.State(1.0));
            number.OnChange(_ => number.Id($"{held.Length}")).OnAsk(() => held[0]++);
            column.Child(number);
            return (new(number), new(held));
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void End(WeakReference number) => ((Stepper)number.Target!).Destroy();
    }

    public static void AnErrorNamesTheLineOfTheApplication()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            first = Line();
            new Stepper(ui).Amount(-1);
            Testing.Begin(-1, true);
            new Stepper(ui).Amount(-2).OnChange(_ => { }).Reset().Width(-3);
            new Stepper(ui).Width(-4);
        });
        Check.Lines(
            ["Stepper.Amount 1", "Stepper.new 3", "Stepper.Width 4"], Places(errors, first));
        Check.Equal("the engine is missing", ((NativaneException)errors[1]).Reason);
        Check.That(errors.Cast<NativaneException>().All(e => e.File.EndsWith("ExtensionTests.cs")));

        // In a later value of a signal, that of the call which was given the signal.
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Stepper.Amount 1"], Places(told, first));
        Check.Equal(0, Testing.Count);

        IEnumerable Steps(Ui ui)
        {
            var amount = ui.State(1.0);
            first = Line();
            ui.Window().Child(new Stepper(ui).Amount(amount));
            yield return null;
            amount.Value = -7;
            yield return null;
        }
    }

    public static void AnErrorInTheCodeOfAnExtensionNamesTheApplication()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            _ = new Stepper(ui);
            var state = ui.State(1);
            _ = ui.State(2).Map(now =>
            {
                first = Line();
                Testing.Change(state, now);
                return now;
            });
        });
        Check.Lines(OfStack("State.Value 1"), Places(errors, first));
    }

    public static void AnAgentEntersAValueAndClicksAPart()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(
            ["Stepper.Enter: \"many\" is no number"], told.Select(Without));

        IEnumerable Steps(Ui ui)
        {
            var amount = ui.State(3.0);
            var number = new Stepper(ui).Amount(amount).OnChange(amount.Set);
            ui.Window().Child(number);
            yield return null;
            Library.Perform(number, "type 12");
            yield return Until(() => amount.Value == 12);
            Library.Perform(number, "part more");
            yield return Until(() => amount.Value == 13);
            Library.Perform(number, "type many");
            yield return Until(() => told.Count == 1);
            Check.Equal(13, amount.Value);
        }
    }

    public static void AnotherThreadIsRefusedBeforeAnythingIsTouched()
    {
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(
            [
                "Stepper.Amount", "Stepper.Amount", "Stepper.Reset", "Stepper.OnChange",
                "Stepper.Follow",
            ],
            told.Select(e => e.Method));
        Check.That(told.All(e => e.Reason == told[0].Reason && e.Reason.Contains("thread")));

        IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui).Amount(2);
            ui.Window().Child(number);
            var signal = ui.State(5.0);
            yield return null;
            OnThread(() => number.Amount(3).Amount(signal).Reset()
                .OnChange(_ => Check.That(false)).Follow(signal, _ => Check.That(false)));
            Check.Equal(2, Testing.Amount);
            Testing.Step(1);
            yield return null;
            Check.Equal(3, Testing.Amount);
        }
    }

    public static void AnInternalEventRunsAtOnceAndOnlyComputes()
    {
        var (line, calls) = (0, 0);
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(
            [
                "State.Value: nothing can be changed while a signal, a text of a row or an order is "
                + "computed",
                "Stepper.OnAsk: InvalidOperationException: no",
            ],
            told.Select(Without));
        Check.Equal(line, told[1].Line);

        IEnumerable Steps(Ui ui)
        {
            var count = ui.State(0);
            var number = new Stepper(ui);
            ui.Window().Child(number);
            line = Line(1);
            number.OnAsk(() =>
            {
                calls++;
                // Never within itself.
                Testing.Ask();
                if (calls == 2)
                {
                    throw new InvalidOperationException("no");
                }
                count.Value = 1;
            });
            yield return null;
            Testing.Ask();
            // At once, and told in a turn that comes.
            Check.Equal((1, 0, 0), (calls, count.Value, told.Count));
            yield return null;
            Testing.Ask();
            Check.Equal(2, calls);
            yield return Until(() => told.Count == 2);
        }
    }

    public static void AnInternalEventWithAValueGivesItAtOnce()
    {
        var line = 0;
        var heard = new List<double>();
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Stepper.OnLevel: InvalidOperationException: no"], told.Select(Without));
        Check.Equal(line, told[0].Line);

        IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui);
            ui.Window().Child(number);
            line = Line(1);
            number.OnLevel(amount =>
            {
                heard.Add(amount);
                if (amount > 3)
                {
                    throw new InvalidOperationException("no");
                }
            });
            yield return null;
            Testing.Level(3);
            Check.Lines(["3"], heard.Select(Text));
            Testing.Level(5);
            yield return Until(() => told.Count == 1);
            Check.Lines(["3", "5"], heard.Select(Text));
        }
    }

    public static void AWaitingEventIsDroppedWhenAnInternalEventEndsItsNode()
    {
        var changed = 0;
        Run(Steps);
        Check.Equal(0, changed);

        IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui);
            ui.Window().Child(number);
            number.OnAsk(() => number.Destroy()).OnChange(_ => changed++);
            yield return null;
            // It waits for its turn when the code of the package ends the node.
            Testing.Step(1);
            Testing.Ask();
            yield return null;
        }
    }

    public static void AnInstanceIsNeverFreedWithinAnInternalEvent()
    {
        Run(Steps);
        // The end of the application has freed the last one.
        Check.Equal((0, 0), (Testing.Count, Testing.FreedWithin));

        static IEnumerable Steps(Ui ui)
        {
            var column = ui.Column();
            ui.Window().Child(column);
            foreach (var isOfTheExtension in new[] { false, true })
            {
                var number = Make();
                yield return null;
                if (isOfTheExtension)
                {
                    number.AskOf();
                }
                else
                {
                    Testing.Ask();
                }
                // Kept until the library is through with it.
                Check.Equal((1, -1), (Testing.Count, Testing.FreedWithin));
                yield return null;
                Check.Equal((0, 0), (Testing.Count, Testing.FreedWithin));
            }
            // The application ends before the turn that would free it.
            Make();
            Testing.Ask();
            ui.Quit();
            yield return null;

            Stepper Make()
            {
                var number = new Stepper(ui);
                column.Child(number);
                return number.OnAsk(() => number.Destroy());
            }
        }
    }

    [Only(Platform.WithScreen)]
    public static void AnInstanceWhoseApplicationEndsWithinAnInternalEventIsFreedLater()
    {
        Running? running = null;
        running = new App(Id).Start(ui =>
        {
            var number = new Stepper(ui);
            ui.Window().Child(number);
            number.OnAsk(() => running!.Quit());
        });
        Testing.Ask();
        // No turn is left, so the next one that is made here does it.
        Check.Equal((1, -1), (Testing.Count, Testing.FreedWithin));
        Run(Next);
        Check.Equal((0, 0), (Testing.Count, Testing.FreedWithin));

        static IEnumerable Next(Ui ui)
        {
            ui.Window().Child(new Stepper(ui));
            Check.Equal(1, Testing.Count);
            yield return null;
        }
    }

    public static void APackageReportsAMistakeAndReadsTheSize()
    {
        var line = 0;
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(["Pen.Rect: this is no number"], told.Select(Without));
        Check.Equal(line, told[0].Line);

        IEnumerable Steps(Ui ui)
        {
            var number = new Stepper(ui).Width(70).Height(50);
            ui.Window().Child(ui.Row().Child(number));
            yield return Until(() => number.Size is { Width: > 0 });
            Check.Equal((70, 50), number.Size!.Value);
            line = Line(1);
            number.Mistake();
        }
    }

    public static void WhatAPackageComputesKnowsWhetherItIsOutdated()
    {
        var line = 0;
        var seen = new List<double>();
        var told = new List<NativaneException>();
        Run(Steps, told.Add);
        Check.Lines(
            [
                "Stepper.Draw: takes a signal, not null",
                "Stepper.Draw: InvalidOperationException: no",
                "Stepper.Draw: this state is read but is no input: name it with Combine",
                "State.Value: nothing can be changed while a signal, a text of a row or an order is "
                + "computed",
                "Stepper.Draw: it is too large",
            ],
            told.Select(Without));
        Check.That(told[1].Line == line && told[2].Line == line && told[4].Line == line);

        IEnumerable Steps(Ui ui)
        {
            var (state, other) = (ui.State(1.0), ui.State(5.0));
            var twice = state.Map(now => now * 2);
            var number = new Stepper(ui);
            ui.Window().Child(number);
            line = Line(1);
            var computed = number.Compute(twice, now =>
            {
                seen.Add(now);
                switch (now)
                {
                    case 4:
                        throw new InvalidOperationException("no");
                    case 6:
                        _ = other.Value;
                        other.Value = 1;
                        break;
                }
            });
            yield return null;
            Check.That(!number.Compute<double>(null!, _ => { }).IsUsable);
            Check.That(computed.IsUsable && computed.IsOutdated && computed.Run());
            Check.That(!computed.IsOutdated);
            state.Value = 2;
            // At once, though the turn has not computed it.
            Check.That(computed.IsOutdated && !computed.Run() && !computed.IsOutdated);
            state.Value = 2;
            Check.That(!computed.IsOutdated);
            state.Value = 3;
            computed.Run();
            computed.Complain("it is too large");
            Check.Lines(["2", "4", "6"], seen.Select(Text));
            yield return Until(() => told.Count == 5);
        }
    }

    [Only(Platform.WithThreads)]
    public static void WhatAPackageComputesIsOfItsOwnApplication()
    {
        Run(Steps);

        static IEnumerable Steps(Ui ui)
        {
            var state = ui.State(1.0);
            ui.Window();
            yield return null;
            var told = new List<NativaneException>();
            OnThread(() => Run(Others, told.Add));
            Check.Lines(
                ["Stepper.Draw: the signal belongs to another application"], told.Select(Without));

            IEnumerable Others(Ui other)
            {
                var number = new Stepper(other);
                other.Window().Child(number);
                yield return null;
                Check.That(!number.Compute(state, _ => { }).IsUsable);
            }
        }
    }

    public static void WhatIsComputedFromARowIsOutdatedWhenItsRecordIsPutAgain()
    {
        var seen = new List<double>();
        Run(Steps);
        Check.Lines(["1", "2"], seen.Select(Text));

        IEnumerable Steps(Ui ui)
        {
            var items = ui.Records([("a", 1.0)], item => item.Item1);
            Computed<(string, double)>? computed = null;
            ui.Window().Child(ui.List().Height(100).Records(items, item =>
            {
                var number = new Stepper(ui);
                computed = number.Compute(item, now => seen.Add(now.Item2));
                return number;
            }));
            yield return Until(() => computed is not null);
            Check.That(computed!.Run() && !computed.IsOutdated);
            items.Put(("a", 2));
            yield return Until(() => computed.IsOutdated);
            Check.That(computed.Run() && !computed.IsOutdated);
        }
    }

    private static void Value(string expected, Stepper number, [CallerLineNumber] int line = 0) =>
        Check.Equal($"String(\"{expected}\")", Library.Property(number, "value"), line);

    private static string Text<T>(T value) =>
        Convert.ToString(value, CultureInfo.InvariantCulture) ?? "";

    // With a widget, and another function that shows it.
    private static void ShowWith(Func<ulong, nint, int> show, Action run)
    {
        ref var place = ref Show(null);
        var before = place;
        place = show;
        Testing.ShowSomething(true);
        try
        {
            run();
        }
        finally
        {
            Show(null) = before;
            Testing.ShowSomething(false);
        }
    }

    [UnsafeAccessor(UnsafeAccessorKind.StaticField, Name = "show")]
    private static extern ref Func<ulong, nint, int> Show(ExtensionInstance? of);
}
