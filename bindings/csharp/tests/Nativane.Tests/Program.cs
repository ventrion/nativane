// Operates a first interface against the real library without a screen. The library
// has the feature `test-support`, whose functions act as the user. The environment
// variable NATIVANE_LIBRARY is the path of it.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using Nativane;

[assembly: DisableRuntimeMarshalling]

var library = NativeLibrary.Load(
    Environment.GetEnvironmentVariable("NATIVANE_LIBRARY")
    ?? throw new InvalidOperationException("NATIVANE_LIBRARY is not set"));
DllImportResolver resolve = (_, _, _) => library;
NativeLibrary.SetDllImportResolver(typeof(App).Assembly, resolve);
NativeLibrary.SetDllImportResolver(typeof(Test).Assembly, resolve);

var failures = 0;

// A length says what it is, and not how the library is told.
Check(Length.Auto.ToString() == "Auto", Length.Auto.ToString());
Check($"{(Length)2.5}" == "2.5", $"{(Length)2.5}");
Check((Length)3 == new Length(3) && (Length)3 != Length.Auto, "lengths compare wrongly");

void Check(bool isRight, string what, [CallerLineNumber] int line = 0)
{
    if (isRight)
    {
        return;
    }
    failures++;
    Console.Error.WriteLine($"failed at line {line}: {what}");
}

static int Line([CallerLineNumber] int line = 0) => line;

// What must be said of an error: its method, its reason and the line in this file.
void Is(Exception? error, string method, string reason, int line, [CallerLineNumber] int at = 0)
{
    var message = error?.Message ?? "no error";
    Check(
        message.StartsWith($"{method}: ", StringComparison.Ordinal) && message.Contains(reason)
        && message.EndsWith($"(Program.cs:{line})", StringComparison.Ordinal),
        $"{message}\n  expected {method}, \"{reason}\", line {line}", at);
}

// Values, signals, events and children.
var errors = new List<Exception>();
var finished = false;
var wrongLine = 0;
var throwingLine = 0;
var asyncLine = 0;
var unreadableLine = 0;
var unreadableAsyncLine = 0;
new App("dev.nativane.Tests").OnError(errors.Add).Run(ui =>
{
    var count = ui.State(0);
    var name = ui.State("");
    var accepted = ui.State(false);
    var picked = ui.State(25.0);
    var clicks = 0;

    var label = ui.Label().Text(count.Map(n => $"Count: {n}")).Wrap(false).Style(TextStyle.Heading);
    var add = ui.Button().Text("Add").OnClick(() => count.Value++);
    var input = ui.TextInput().Value(name).OnChange(name.Set);
    var terms = ui.Checkbox().Text("I accept").Checked(accepted).OnChange(accepted.Set);
    var slider = ui.Slider().Value(picked).OnChange(value => picked.Value = value);
    var select = ui.Select().Options("A4", "Letter").Value("A4");
    // Texts that are no list.
    ui.Select().Options(new[] { "a", "", "b" }.Where(text => text.Length > 0));
    var later = ui.Button().Text("Later").OnClick(async () =>
    {
        await Task.CompletedTask;
        clicks++;
    });
    wrongLine = Line() + 1;
    var wrong = ui.Button().Text("Wrong").OnClick(() => label.Width(-1));
    throwingLine = Line() + 1;
    var throwing = ui.Button().OnClick(() => throw new InvalidOperationException("no luck"));
    asyncLine = Line() + 1;
    var failing = ui.Button().OnClick(async () =>
    {
        await Task.CompletedTask;
        throw new TimeoutException("too late");
    });
    // An application can override `Message` with what throws.
    unreadableLine = Line() + 1;
    var unreadable = ui.Button().OnClick(() => throw new Unreadable());
    unreadableAsyncLine = Line() + 1;
    var unreadableLater = ui.Button().OnClick(async () =>
    {
        await Task.CompletedTask;
        throw new Unreadable();
    });
    var column = ui.Column().Gap(12).Padding(new Insets(Top: 4, Left: 2)).Align(Align.Stretch)
        .Children(label, add, input, terms, slider, select, later, wrong, throwing, failing, unreadable, unreadableLater);
    ui.Window().Title("Tests").Width(320).Child(column);

    // Each step runs in a turn of its own, so that what the one before did has arrived.
    var steps = new Queue<Action>();
    // The first task runs before the platform has made the controls.
    steps.Enqueue(() => { });
    steps.Enqueue(() =>
    {
        Check(Test.Property(label, "text") == "String(\"Count: 0\")", Test.Property(label, "text"));
        Check(Test.Describe(column).StartsWith("Column ", StringComparison.Ordinal), Test.Describe(column));
        Test.Perform(add, "click");
        Test.Perform(input, "type Zo\u00eb \ud83d\ude00");
        Test.Perform(terms, "toggle");
        Test.Perform(slider, "number 40");
        Test.Perform(later, "click");
    });
    steps.Enqueue(() =>
    {
        Check(count.Value == 1, $"count is {count.Value}");
        Check(name.Value == "Zo\u00eb \ud83d\ude00", $"name is {name.Value}");
        Check(accepted.Value, "not accepted");
        Check(picked.Value == 40, $"picked is {picked.Value}");
        Check(clicks == 1, $"{clicks} clicks of the async handler");
        // Nothing here holds the signal that the label follows.
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        Test.Perform(add, "click");
    });
    steps.Enqueue(() =>
    {
        Check(Test.Property(label, "text") == "String(\"Count: 2\")", Test.Property(label, "text"));
        Check(errors.Count == 0, string.Join("; ", errors.Select(e => e.Message)));
        Test.Perform(wrong, "click");
        Test.Perform(throwing, "click");
        Test.Perform(failing, "click");
        Test.Perform(unreadable, "click");
        Test.Perform(unreadableLater, "click");
    });
    // The error of the `async` handler arrives by a task of its own.
    steps.Enqueue(() => { });
    steps.Enqueue(() =>
    {
        var said = string.Join("; ", errors.Select(e => e.Message));
        Check(errors.Count == 5, said);
        Is(errors.ElementAtOrDefault(0), "Label.Width", "-1", wrongLine);
        Is(errors.ElementAtOrDefault(1), "Button.OnClick", "InvalidOperationException: no luck", throwingLine);
        // Those of `async` handlers arrive a turn later, and so after those of the others.
        Is(errors.ElementAtOrDefault(2), "Button.OnClick", "Unreadable", unreadableLine);
        Is(errors.ElementAtOrDefault(3), "Button.OnClick", "TimeoutException: too late", asyncLine);
        Is(errors.ElementAtOrDefault(4), "Button.OnClick", "Unreadable", unreadableAsyncLine);
        finished = true;
        ui.Quit();
    });
    void Next()
    {
        // An exception of a step would only go to `errors`, and the application would not end.
        try
        {
            steps.Dequeue()();
        }
        catch (Exception e)
        {
            Check(false, e.ToString());
            ui.Quit();
        }
        if (steps.Count > 0)
        {
            ui.Post(Next);
        }
    }
    ui.Post(Next);
});
Check(finished, "the application ended before the last step");

// A handler of errors that throws ends nothing, whatever it throws.
var told = 0;
new App("dev.nativane.Tests").OnError(_ =>
{
    told++;
    throw new Unreadable();
}).Run(ui =>
{
    var button = ui.Button().OnClick(() => throw new Unreadable());
    ui.Window().Child(button);
    ui.Post(() => ui.Post(() =>
    {
        Test.Perform(button, "click");
        ui.Post(ui.Quit);
    }));
});
Check(told == 1, $"the handler of errors ran {told} times");

// Wrong calls while the interface is built: nothing is shown, and all are named.
var lines = new int[9];
try
{
    new App("dev.nativane.Tests").Run(ui =>
    {
        lines[0] = Line() + 1;
        var column = ui.Column().Gap(-1);
        lines[1] = Line() + 1;
        var label = ui.Label().Text((string)null!);
        lines[2] = Line() + 1;
        var button = ui.Button().Text("half \ud83d of a pair");
        // A method with `params` finds its line in the stack.
        lines[3] = Line() + 1;
        ui.Select().Options("twice", "twice");
        var window = ui.Window().Child(column.Children(label, button));
        lines[4] = Line() + 1;
        window.Child(ui.Button());
        // A handler that is null is an error, and not none.
        var count = ui.State(0);
        lines[5] = Line() + 1;
        ui.Button().OnClick((Action)null!);
        lines[6] = Line() + 1;
        ui.TextInput().OnChange((Action<string>)null!);
        lines[7] = Line() + 1;
        count.Map<int>(null!);
        lines[8] = Line() + 1;
        ui.Post(null!);
        ui.Post(() => Check(false, "a task of an application that does not run"));
    });
    Check(false, "an interface with errors was run");
}
catch (InterfaceException e)
{
    var all = e.InnerExceptions;
    Check(all.Count == 9, string.Join("; ", all.Select(one => one.Message)));
    Is(all.ElementAtOrDefault(0), "Column.Gap", "-1", lines[0]);
    Is(all.ElementAtOrDefault(1), "Label.Text", "not null", lines[1]);
    Is(all.ElementAtOrDefault(2), "Button.Text", "half of a surrogate pair", lines[2]);
    Is(all.ElementAtOrDefault(3), "Select.Options", "the same", lines[3]);
    Is(all.ElementAtOrDefault(4), "Window.Child", "", lines[4]);
    Is(all.ElementAtOrDefault(5), "Button.OnClick", "not null", lines[5]);
    Is(all.ElementAtOrDefault(6), "TextInput.OnChange", "not null", lines[6]);
    Is(all.ElementAtOrDefault(7), "Signal.Map", "not null", lines[7]);
    Is(all.ElementAtOrDefault(8), "Ui.Post", "not null", lines[8]);
}

Console.WriteLine(failures == 0 ? "all checks passed" : $"{failures} checks failed");
return failures == 0 ? 0 : 1;

// What the library with the feature `test-support` has besides.
internal static unsafe partial class Test
{
    [LibraryImport("nativane_ffi")]
    private static partial int nva_test_perform(ulong node, byte* action);

    [LibraryImport("nativane_ffi")]
    private static partial byte* nva_test_property(ulong node, byte* name);

    [LibraryImport("nativane_ffi")]
    private static partial byte* nva_test_describe(ulong node);

    [LibraryImport("nativane_ffi")]
    private static partial byte* nva_last_error_message();

    // The number of a node, which is internal: this reads it without making the assembly
    // of the binding open to this one, also when compiled ahead of time.
    [UnsafeAccessor(UnsafeAccessorKind.Field, Name = "Handle")]
    private static extern ref readonly ulong HandleOf(Node node);

    internal static void Perform(Node node, string action)
    {
        fixed (byte* text = Encoding.UTF8.GetBytes(action + "\0"))
        {
            if (nva_test_perform(HandleOf(node), text) != 0)
            {
                throw new InvalidOperationException($"{action}: {Text(nva_last_error_message())}");
            }
        }
    }

    internal static string Property(Node node, string name)
    {
        fixed (byte* text = Encoding.UTF8.GetBytes(name + "\0"))
        {
            return Text(nva_test_property(HandleOf(node), text));
        }
    }

    internal static string Describe(Node node) => Text(nva_test_describe(HandleOf(node)));

    private static string Text(byte* text) => Marshal.PtrToStringUTF8((nint)text) ?? "";
}

internal sealed class Unreadable : Exception
{
    public override string Message => throw new InvalidOperationException("not to be read");
}
