// What is wrong, where it is told, and when.
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class ErrorTests
{
    public static void All_wrong_calls_of_an_interface_come_together_with_their_lines()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            first = Line(1);
            ui.Column().Gap(-1);
            var row = ui.Row()
                .Gap(-2);
            // A call in a function that .NET calls.
            Array.ForEach([-3], gap => row.Gap(gap));
            // Those with `params` look for the line in the stack.
            ui.Select().Options("twice", "twice");
            row.Children(ui.Label(), null!);
        });
        Check.Lines(
            [
                "Column.Gap 0", "Row.Gap 2", "Row.Gap 4",
                .. OfStack("Select.Options 6", "Row.Children 7"),
            ],
            Places(errors, first));
        var error = (NativaneException)errors[0];
        Check.Equal("property \"gap\" takes numbers >= 0, not -1", error.Reason);
        Check.Equal($"Column.Gap: {error.Reason} (ErrorTests.cs:{first})", error.Message);
        Check.Equal("ErrorTests.cs", Path.GetFileName(error.File));
    }

    public static void An_exception_while_building_comes_out_as_it_is()
    {
        var mine = new FileNotFoundException("notes.txt");
        void Fail(Ui ui)
        {
            ui.Window();
            throw mine;
        }
        var thrown = Check.Throws<FileNotFoundException>(() => new App(Id).Run(Fail));
        Check.That(ReferenceEquals(mine, thrown));
        Check.Contains(nameof(Fail), thrown.StackTrace!);
    }

    public static void Or_after_the_wrong_calls()
    {
        var mine = new FileNotFoundException("notes.txt");
        var errors = Wrong(ui =>
        {
            ui.Row().Gap(-1);
            throw mine;
        });
        Check.Equal(2, errors.Count);
        Check.Equal("Row.Gap", ((NativaneException)errors[0]).Method);
        Check.That(ReferenceEquals(mine, errors[1]));
    }

    // .NET prints this if nobody catches it.
    public static void As_a_text_they_are_a_list_with_each_once()
    {
        var first = 0;
        void Fail(Ui ui)
        {
            first = Line(1);
            ui.Row().Gap(-1);
            ui.Column().Gap(-2);
            throw new FileNotFoundException("no notes");
        }
        var error = Check.Throws<InterfaceException>(() => new App(Id).Run(Fail));
        const string reason = "property \"gap\" takes numbers >= 0, not";
        string[] wrong =
        [
            "the interface could not be built:",
            $"  Row.Gap: {reason} -1 (ErrorTests.cs:{first})",
            $"  Column.Gap: {reason} -2 (ErrorTests.cs:{first + 1})",
        ];
        Check.Lines([.. wrong, "  FileNotFoundException: no notes"], error.Message.Split('\n'));
        var text = error.ToString();
        Check.Lines(
            [
                $"Nativane.InterfaceException: {wrong[0]}", .. wrong[1..],
                "  System.IO.FileNotFoundException: no notes",
            ],
            text.ReplaceLineEndings("\n").Split('\n')[..4]);
        Check.Equal(2, text.Split("no notes").Length);
        // Where the application has thrown it, and where it has called `Run`.
        Check.Contains(nameof(Fail), text);
        Check.Contains(nameof(As_a_text_they_are_a_list_with_each_once), text);
    }

    public static void Null_is_an_error_with_its_line()
    {
        var first = 0;
        var errors = Wrong(ui =>
        {
            var (count, text) = (ui.State(0), ui.State<string>(null!));
            first = Line(1);
            ui.Label().Text((string)null!);
            ui.Label().Text((Signal<string>)null!);
            ui.Label().Text(text);
            ui.Select().Options((IEnumerable<string>)null!);
            ui.Select().Options("a", null!);
            ui.Image().Data((byte[])null!);
            ui.Button().OnClick((Action)null!);
            ui.TextInput().OnChange((Func<string, Task>)null!);
            ui.Column().Child(null!);
            ui.Column().Insert(0, null!);
            ui.Column().Children((IEnumerable<IChild>)null!);
            count.Map((Func<int, int>)null!);
            count.Combine((Signal<int>)null!, (a, b) => a + b);
            count.Combine(count, (Func<int, int, int>)null!);
            ui.Post((Action)null!);
            ui.CopyText(null!);
            ui.PasteText((Func<string, Task>)null!);
        });
        string[] methods =
        [
            "Label.Text", "Label.Text", "Label.Text", "Select.Options", "Select.Options",
            "Image.Data", "Button.OnClick", "TextInput.OnChange", "Column.Child", "Column.Insert",
            "Column.Children", "Signal.Map", "Signal.Combine", "Signal.Combine", "Ui.Post",
            "Ui.CopyText", "Ui.PasteText",
        ];
        var places = methods.Select((method, at) => $"{method} {at}").ToArray();
        // `Options("a", null!)`, which has no room for a line.
        places[4] = OfStack(places[4])[0];
        Check.Lines(places, Places(errors, first));
        foreach (var error in errors)
        {
            Check.Contains("not null", error.Message);
        }
    }

    public static void Half_of_a_surrogate_pair_is_no_text()
    {
        const string why = "takes a text, not one with half of a surrogate pair";
        Check.Lines(
            [$"Label.Text: {why}", $"Label.Text: {why}", $"Select.Options: {why}",
                $"Ui.CopyText: {why}"],
            Refusal(ui =>
            {
                ui.Label().Text("secret \ud83d").Text(ui.State("\ude00"));
                ui.Select().Options("good", "bad \ud83d");
                ui.CopyText("secret \ud83d");
            }));
    }

    public static void What_could_not_be_made_is_one_error()
    {
        var (first, none) = (0, "");
        var errors = Wrong(ui =>
        {
            var count = ui.State(1);
            first = Line(1);
            var wrong = count.Map((Func<int, string>)null!);
            var thrown = Check.Throws<NativaneException>(() => _ = wrong.Value);
            none = Without(thrown);
            Check.Lines(OfStack("Signal.Value 1"), Places([thrown], first));
            // What is done with it is none.
            var both = wrong.Map(text => text.Length).Combine(count, (a, b) => a + b);
            ui.Label().Text(wrong).Width(both.Map(n => (Length)n));
        });
        Check.Lines(["Signal.Map 0"], Places(errors, first));
        Check.Equal(
            "Signal.Value: there is no value, as the signal could not be computed", none);
    }

    public static void A_function_that_throws_at_once_leaves_the_map()
    {
        Run(Fails);

        static IEnumerable Fails(Ui ui)
        {
            ui.Window();
            var count = ui.State(0);
            static int Fail() => throw new TimeoutException("no luck");
            // Caught, it is no error of the interface.
            var thrown = Check.Throws<TimeoutException>(() => count.Map(_ => Fail()));
            Check.Contains(nameof(Fail), thrown.StackTrace!);
            yield return null;
            Check.Throws<TimeoutException>(() => count.Combine(count, (_, _) => Fail()));
        }
    }

    public static void What_a_handler_throws_goes_to_the_handler_for_errors()
    {
        var errors = new List<Exception>();
        var first = 0;
        var mine = new TimeoutException("no luck");
        Run(Handlers, errors.Add);
        Check.Lines(
            ["Button.OnClick 0", "TextInput.OnChange 1", "Button.OnClick 2", "Ui.Post 7",
                "Button.OnClick 0"],
            Places(errors, first));
        foreach (var error in errors)
        {
            Check.Equal("TimeoutException: no luck", ((NativaneException)error).Reason);
            Check.That(ReferenceEquals(mine, error.InnerException));
        }

        IEnumerable Handlers(Ui ui)
        {
            first = Line(1);
            var button = ui.Button().OnClick(() => throw mine);
            var input = ui.TextInput().OnChange((string _) => throw mine);
            var late = ui.Button().OnClick(async () =>
            {
                await Task.CompletedTask;
                throw mine;
            });
            ui.Post(() => throw mine);
            ui.Window().Child(ui.Column().Children(button, input, late));
            foreach (var wait in Until(() => errors.Count == 1))
            {
                yield return wait;
            }
            // In the order of the calls below.
            errors.Clear();
            Perform(button, "click");
            Perform(input, "type a");
            Perform(late, "click");
            foreach (var wait in Until(() => errors.Count == 3))
            {
                yield return wait;
            }
            ui.Post(() => throw mine, "ErrorTests.cs", first + 7);
            // It goes on.
            yield return null;
            Perform(button, "click");
            foreach (var wait in Until(() => errors.Count == 5))
            {
                yield return wait;
            }
        }
    }

    public static void A_handler_that_returns_no_task_is_told_of_in_words()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Returns, errors.Add);
        Check.Lines(["Button.OnClick 0", "Ui.PasteText 1"], Places(errors, first).Order());
        foreach (var error in errors)
        {
            Check.Equal(
                "the function has returned null in place of a Task",
                ((NativaneException)error).Reason);
        }

        IEnumerable Returns(Ui ui)
        {
            first = Line(1);
            var button = ui.Button().OnClick(Task () => null!);
            ui.PasteText(Task (_) => null!);
            ui.Window().Child(button);
            yield return null;
            Perform(button, "click");
            foreach (var wait in Until(() => errors.Count == 2))
            {
                yield return wait;
            }
        }
    }

    public static void Later_values_and_functions_that_compute_are_told_of_with_their_line()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Later, errors.Add);
        Check.Lines(["Row.Gap 0", "Signal.Map 1"], Places(errors, first).Order());

        IEnumerable Later(Ui ui)
        {
            var (row, count) = (ui.Row(), ui.State(1.0));
            first = Line(1);
            row.Gap(count);
            var inverse = count.Map(n => n < 0 ? throw new TimeoutException() : 1 / n);
            ui.Window().Child(row.Child(ui.Label().Width(inverse)));
            yield return null;
            count.Value = -1;
            foreach (var wait in Until(() => errors.Count == 2))
            {
                yield return wait;
            }
            // It keeps its value, and goes on.
            Check.Equal(1, inverse.Value);
            count.Value = 2;
            Check.Equal(0.5, inverse.Value);
        }
    }

    [Only(Platform.WithThreads)]
    public static void A_method_that_is_given_itself_has_the_line_of_that()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Given, errors.Add);
        Check.Lines(["State.Set 0"], Places(errors, first));

        IEnumerable Given(Ui ui)
        {
            var name = ui.State("");
            ui.Window();
            yield return null;
            // An application on another thread, where the library calls `Set`.
            OnThread(() => Run(other => Pastes(other, name)));
            foreach (var wait in Until(() => errors.Count == 1))
            {
                yield return wait;
            }
        }

        IEnumerable Pastes(Ui ui, State<string> name)
        {
            ui.Window();
            first = Line(1);
            ui.PasteText(name.Set);
            var isPasted = false;
            ui.PasteText(_ => isPasted = true);
            return Until(() => isPasted);
        }
    }

    public static void The_handler_for_errors_may_set_a_state_whatever_the_error_is()
    {
        State<string>? shown = null;
        var computing = false;
        Check.Equal("", Printed(() => Run(Fails, error => shown!.Value += $"{error.Method} ")));

        IEnumerable Fails(Ui ui)
        {
            shown = ui.State("");
            var count = ui.State(0);
            var label = ui.Label().Text(count.Map(n =>
            {
                computing = true;
                ui.Row().Gap(-n);
                Check.Equal("", shown.ToString()[7..^1]);
                computing = false;
                return n == 0 ? "" : throw new TimeoutException();
            }));
            ui.Window().Child(label);
            yield return null;
            count.Value = 1;
            // While it is computed the handler does not run.
            Check.Equal("", shown.Value);
            foreach (var wait in Until(() => shown.Value != ""))
            {
                yield return wait;
            }
            Check.That(!computing);
            Check.Equal("Row.Gap Signal.Map ", shown.Value);
        }
    }

    public static void Errors_keep_their_order()
    {
        var errors = new List<Exception>();
        Run(Two, errors.Add);

        IEnumerable Two(Ui ui)
        {
            ui.Window();
            var count = ui.State(1);
            yield return null;
            count.Map(n => ui.Row().Gap(-n));
            Check.Equal(0, errors.Count);
            // It brings the one before along.
            ui.Column().Gap(-1);
            Check.Lines(["Row.Gap", "Column.Gap"], errors.Select(e => ((NativaneException)e).Method));
        }
    }

    public static void What_the_handler_for_errors_does_wrong_is_printed()
    {
        var told = 0;
        var text = Printed(() => Run(Fails, _ =>
        {
            told++;
            throw new Unreadable();
        }));
        Check.Equal(1, told);
        Check.Contains("nativane: Row.Gap: property", text);
        Check.Contains("nativane: App.OnError: Unreadable\n", text);

        told = 0;
        Ui? own = null;
        text = Printed(() => Run(Fails, _ =>
        {
            told++;
            own!.Column().Gap(-2);
            own.State(1).Map(n => own.Column().Gap(-n));
        }));
        Check.Equal(1, told);
        Check.Equal(2, text.Split("nativane: Column.Gap: ").Length - 1);

        IEnumerable Fails(Ui ui)
        {
            own = ui;
            ui.Window();
            yield return null;
            ui.Row().Gap(-1);
            yield return null;
        }
    }

    // An application can override `Message` with what throws.
    private sealed class Unreadable : Exception
    {
        public override string Message => throw new InvalidOperationException("not to be read");
    }

    public static void An_exception_that_cannot_be_read_is_told_of_all_the_same()
    {
        var errors = new List<Exception>();
        Run(Throws, errors.Add);
        Check.Lines(["Button.OnClick: Unreadable"], errors.Select(Without));

        static IEnumerable Throws(Ui ui)
        {
            var button = ui.Button().OnClick(() => throw new Unreadable());
            ui.Window().Child(button);
            yield return null;
            Perform(button, "click");
            yield return null;
        }
    }

    public static void Without_a_handler_an_error_is_printed_with_its_stack()
    {
        var text = Printed(() => new App(Id).Run(ui =>
        {
            ui.Window();
            ui.Post(Fail);
            ui.Post(ui.Quit);
        }));
        Check.Contains("nativane: Ui.Post: TimeoutException: no luck (ErrorTests.cs:", text);
        Check.Contains($"   at {typeof(ErrorTests).FullName}.", text);
        Check.Contains(nameof(Fail), text);

        static void Fail() => throw new TimeoutException("no luck");
    }

    public static void An_error_that_still_waits_at_the_end_is_printed()
    {
        var told = new List<Exception>();
        var text = Printed(() => Run(Late, told.Add));
        Check.Equal(0, told.Count);
        Check.Contains("nativane: Row.Gap: ", text);
        Check.Contains("nativane: Ui.Column: this is another thread", text);

        static IEnumerable Late(Ui ui)
        {
            var count = ui.State(1);
            ui.Window().OnClosed(() =>
            {
                count.Map(n => ui.Row().Gap(-n));
                OnThread(() => ui.Column());
            });
            yield break;
        }
    }

    public static void Without_a_line_of_the_compiler_it_is_that_of_the_stack()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Given, errors.Add);
        Check.Lines(OfStack("Button.OnClick 0", "Signal.Map 1"), Places(errors, first).Order());

        IEnumerable Given(Ui ui)
        {
            var count = ui.State(0);
            first = Line(1);
            var button = ui.Button().OnClick(() => throw new TimeoutException(), "", 0);
            var text = count.Map(n => n == 0 ? "" : throw new TimeoutException(), "", 0);
            ui.Window().Child(button.Text(text));
            yield return null;
            Perform(button, "click");
            count.Value++;
            foreach (var wait in Until(() => errors.Count == 2))
            {
                yield return wait;
            }
        }
    }

    // An optimized program does not know the line of each call.
    public static void No_line_is_better_than_that_of_another_call()
    {
        var error = (NativaneException)Wrong(Hidden)[0];
        Check.Equal(("", 0), (error.File, error.Line));
        // .NET has none either, but it only calls.
        var first = 0;
        var errors = Wrong(ui =>
        {
            Func<IChild[], Row> add = ui.Row().Children;
            IChild[][] all = [[null!]];
            first = Line(1);
            _ = all.Select(add).ToList();
        });
        Check.Lines(OfStack("Row.Children 0"), Places(errors, first));
    }

#line hidden
    private static void Hidden(Ui ui) => ui.Row().Children(ui.Label(), null!);
#line default

    // Nothing that the binding has can do it, so this takes an effect of the C ABI.
    public static unsafe void A_turn_that_never_comes_to_rest_is_told_of_and_ends_in_an_exception()
    {
        var errors = new List<Exception>();
        var order = new List<string>();
        NativaneException? thrown = null;
        // It is told of again after each further turn, and after the last one it is printed.
        Printed(() => thrown = Check.Throws<NativaneException>(() => Run(Restless, error =>
        {
            errors.Add(error);
            order.Add("error");
        })));
        Check.Equal("App.Run", ((NativaneException)errors[0]).Method);
        Check.Equal(errors[0].Message, thrown!.Message);
        // The library was in the middle of its work.
        Check.Lines(["posted", "error"], order.Take(2));

        IEnumerable Restless(Ui ui)
        {
            var count = ui.State(0);
            var label = ui.Label();
            ui.Window().Child(label);
            yield return null;
            Start(label, count);
            ui.Post(() => order.Add("posted"));
            foreach (var wait in Until(() => errors.Count > 0))
            {
                yield return wait;
            }
        }

        static void Start(Node node, State<int> count)
        {
            var signal = count.Handle;
            var data = (void*)GCHandle.ToIntPtr(GCHandle.Alloc(count));
            Check.That(nva_effect_new(node.Handle, &signal, 1, &Increase, data, &Free) != 0);
        }
    }

    [UnmanagedCallersOnly]
    private static unsafe void Increase(void* data) =>
        ((State<int>)GCHandle.FromIntPtr((nint)data).Target!).Value++;

    [UnmanagedCallersOnly]
    private static unsafe void Free(void* data) => GCHandle.FromIntPtr((nint)data).Free();
}
