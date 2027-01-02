// What the programs for Windows Forms and WPF share: a page of Nativane, and waiting in a handler
// of the program.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;

namespace Nativane.Tests;

internal static class Within
{
#if PER_MONITOR
    internal const int Awareness = 2;
#else
    internal const int Awareness = 1;
#endif

    // Waits while the loop of the program goes on.
    internal static async Task Until(Func<bool> isThere, [CallerLineNumber] int line = 0)
    {
        var watch = Stopwatch.StartNew();
        while (!isThere())
        {
            Check.That(watch.Elapsed.TotalSeconds < 10, "it does not come", line);
            await Task.Delay(5);
        }
    }

    // Presses Tab, and looks at where the focus is then.
    internal static async Task Tab(
        bool isBackwards, string expected, Func<string> where, [CallerLineNumber] int line = 0)
    {
        Win32Program.PressTab(isBackwards);
        await Comes(expected, where, line);
        Win32Program.Shift(false);
    }

    internal static async Task Comes(
        string expected, Func<string> where, [CallerLineNumber] int line = 0)
    {
        var watch = Stopwatch.StartNew();
        while (where() != expected && watch.Elapsed.TotalSeconds < 3)
        {
            await Task.Delay(5);
        }
        Check.Equal(expected, where(), line);
    }
}

internal sealed class Page
{
    internal readonly List<NativaneException> Errors = [];
    private State<int>? lines;
    private Button? button;

    internal Page() => App = new App("org.example.Page").OnError(Errors.Add);

    internal App App { get; }

    internal Ui? Ui { get; private set; }

    internal int Closed { get; private set; }

    internal int Clicks { get; private set; }

    internal Func<Task>? Act { get; set; }

    // How many lines of text it has, and so how high it has to be.
    internal int Lines
    {
        set => lines!.Value = value;
    }

    internal Window Build(Ui ui)
    {
        Ui = ui;
        lines = ui.State(1);
        button = ui.Button().Text("Save").OnClick(() =>
        {
            Clicks++;
            return Act?.Invoke() ?? Task.CompletedTask;
        });
        return ui.Window().OnClosed(() => Closed++).Child(
            ui.Column().Align(Align.Stretch).Children(
                ui.TextInput().AccessibleLabel("Name"),
                button,
                ui.Label().Text(lines.Map(count => string.Join('\n', new string('x', count).ToCharArray())))));
    }

    // Once the page is on the screen.
    internal async Task Click(Func<Task>? act = null)
    {
        Act = act;
        var before = Clicks;
        await Within.Until(() => Library.TryPerform(button!, "click"));
        await Within.Until(() => Clicks > before);
    }

    // A handler that waits, with the thread and the context that it has after that.
    internal async Task<(int Thread, SynchronizationContext? Context)> Waits()
    {
        (int, SynchronizationContext?)? found = null;
        await Click(async () =>
        {
            await Task.Delay(1);
            await Task.Run(() => { });
            found = (Environment.CurrentManagedThreadId, SynchronizationContext.Current);
        });
        await Within.Until(() => found is not null);
        return found!.Value;
    }
}
