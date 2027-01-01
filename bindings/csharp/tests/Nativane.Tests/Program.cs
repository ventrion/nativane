// Operates a first interface against the real library without a screen. The library
// has the feature `test-support`, whose functions act as the user. The environment
// variable NATIVANE_LIBRARY is the path of it.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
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
    var column = ui.Column().Gap(12).Padding(new Insets(Top: 4, Left: 2)).Align(Align.Stretch)
        .Children(label, add, input, terms, slider, select, later, wrong, throwing, failing);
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
    });
    // The error of the `async` handler arrives by a task of its own.
    steps.Enqueue(() => { });
    steps.Enqueue(() =>
    {
        var said = string.Join("; ", errors.Select(e => e.Message));
        Check(errors.Count == 3, said);
        Is(errors.ElementAtOrDefault(0), "Label.Width", "-1", wrongLine);
        Is(errors.ElementAtOrDefault(1), "Button.OnClick", "InvalidOperationException: no luck", throwingLine);
        Is(errors.ElementAtOrDefault(2), "Button.OnClick", "TimeoutException: too late", asyncLine);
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

// Wrong calls while the interface is built: nothing is shown, and all are named.
var lines = new int[5];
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
        ui.Post(() => Check(false, "a task of an application that does not run"));
    });
    Check(false, "an interface with errors was run");
}
catch (InterfaceException e)
{
    var all = e.InnerExceptions;
    Check(all.Count == 5, string.Join("; ", all.Select(one => one.Message)));
    Is(all.ElementAtOrDefault(0), "Column.Gap", "-1", lines[0]);
    Is(all.ElementAtOrDefault(1), "Label.Text", "not null", lines[1]);
    Is(all.ElementAtOrDefault(2), "Button.Text", "", lines[2]);
    Is(all.ElementAtOrDefault(3), "Select.Options", "the same", lines[3]);
    Is(all.ElementAtOrDefault(4), "Window.Child", "", lines[4]);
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

    internal static void Perform(Node node, string action)
    {
        fixed (byte* text = Utf8.Encode(action + "\0"))
        {
            if (nva_test_perform(node.Handle, text) != 0)
            {
                throw new InvalidOperationException($"{action}: {Utf8.LastError()}");
            }
        }
    }

    internal static string Property(Node node, string name)
    {
        fixed (byte* text = Utf8.Encode(name + "\0"))
        {
            return Text(nva_test_property(node.Handle, text));
        }
    }

    internal static string Describe(Node node) => Text(nva_test_describe(node.Handle));

    private static string Text(byte* text) => Marshal.PtrToStringUTF8((nint)text) ?? "";
}
