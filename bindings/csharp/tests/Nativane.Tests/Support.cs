// What the tests share: they act as the user, with the functions that the feature
// `test-support` of the library adds (crates/nativane-ffi/tests/c/support.h).
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Text;
using System.Threading;

[assembly: DisableRuntimeMarshalling]

namespace Nativane.Tests;

internal static class Support
{
    internal const string Id = "dev.nativane.Test";

    // Runs an application that ends by itself. `steps` builds the interface until its first
    // `yield`, and goes on after each in a turn of its own. What it yields may be steps again,
    // such as `Until`. What it throws comes out of here, and so do errors if there is no handler
    // for them.
    internal static void Run(
        Func<Ui, IEnumerable> steps, Action<NativaneException>? onError = null)
    {
        var errors = new List<NativaneException>();
        ExceptionDispatchInfo? failure = null;
        new App(Id).OnError(onError ?? errors.Add).Run(ui =>
        {
            var left = new Stack<IEnumerator>([steps(ui).GetEnumerator()]);
            left.Peek().MoveNext();
            // In the first turn there are no controls yet.
            ui.Post(() => ui.Post(Next));

            void Next()
            {
                try
                {
                    while (left.TryPeek(out var steps))
                    {
                        if (!steps.MoveNext())
                        {
                            left.Pop();
                        }
                        else if (steps.Current is IEnumerable within)
                        {
                            left.Push(within.GetEnumerator());
                        }
                        else
                        {
                            ui.Post(Next);
                            return;
                        }
                    }
                }
                catch (Exception e)
                {
                    failure = ExceptionDispatchInfo.Capture(e);
                }
                ui.Quit();
            }
        });
        if (failure is not null && errors.Count > 0)
        {
            Console.Error.WriteLine(string.Join("\n", errors));
        }
        failure?.Throw();
        Check.Equal("", string.Join("\n", errors.Select(error => error.Message)));
    }

    // For a step that looks at what comes later.
    internal static IEnumerable Until(Func<bool> isThere, [CallerLineNumber] int line = 0)
    {
        var watch = Stopwatch.StartNew();
        while (!isThere())
        {
            Check.That(watch.Elapsed.TotalSeconds < 10, "it does not come", line);
            yield return null;
        }
    }

    // The errors of an interface, which has to be refused.
    internal static IReadOnlyList<Exception> Wrong(Action<Ui> build) =>
        Check.Throws<InterfaceException>(() => new App(Id).Run(build)).InnerExceptions;

    // The same as texts, without their places.
    internal static string[] Refusal(Action<Ui> build) => [.. Wrong(build).Select(Without)];

    internal static string Without(Exception error) =>
        error is NativaneException wrong ? $"{wrong.Method}: {wrong.Reason}" : error.Message;

    // The errors as their method and how far below a line the call is.
    internal static string[] Places(IEnumerable<Exception> errors, int first) =>
        [
            .. errors.Cast<NativaneException>()
                .Select(e => $"{e.Method} {(e.Line == 0 ? "none" : e.Line - first)}"),
        ];

    // Such places whose line the binding looks for in the stack, which has none if the program
    // is compiled ahead of time.
    internal static string[] OfStack(params string[] places) =>
        RuntimeFeature.IsDynamicCodeSupported
            ? places
            : [.. places.Select(place => $"{place.Split(' ')[0]} none")];

    // The line of the call, or one so many below it.
    internal static int Line(int below = 0, [CallerLineNumber] int line = 0) => line + below;

    // The same on a thread of its own, in the apartment that Windows Forms and WPF want. On Windows,
    // `Run` leaves its thread with one scale for each monitor.
    [SupportedOSPlatform("windows")]
    internal static void RunApart(Func<Ui, IEnumerable> steps) =>
        OnThread(() => Run(steps), thread => thread.SetApartmentState(ApartmentState.STA));

    // Runs something on a thread of its own, and waits for that.
    internal static void OnThread(Action run, Action<Thread>? prepare = null)
    {
        ExceptionDispatchInfo? failure = null;
        var thread = new Thread(() =>
        {
            try
            {
                run();
            }
            catch (Exception e)
            {
                failure = ExceptionDispatchInfo.Capture(e);
            }
        });
        prepare?.Invoke(thread);
        thread.Start();
        thread.Join();
        failure?.Throw();
    }

    // What is printed to stderr meanwhile, and until all that is expected is there.
    internal static string Printed(Action run, params string[] expected)
    {
        var before = Console.Error;
        using var text = new StringWriter();
        var error = TextWriter.Synchronized(text);
        Console.SetError(error);
        try
        {
            run();
            Check.That(SpinWait.SpinUntil(
                () =>
                {
                    lock (error)
                    {
                        return expected.All(text.ToString().Contains);
                    }
                },
                10_000));
        }
        finally
        {
            Console.SetError(before);
        }
        return text.ToString().ReplaceLineEndings("\n");
    }

    internal static void Collect()
    {
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
    }

    // For a step that waits until something is collected, and what its finalizer has posted
    // has run.
    internal static IEnumerable UntilCollected(
        Func<bool> isGone, [CallerLineNumber] int line = 0) =>
        Until(
            () =>
            {
                Collect();
                return isGone();
            },
            line);
}

internal static class Check
{
    internal static void That(
        bool isSo,
        [CallerArgumentExpression(nameof(isSo))] string what = "",
        [CallerLineNumber] int line = 0)
    {
        if (!isSo)
        {
            throw new InvalidOperationException($"line {line}: not true: {what}");
        }
    }

    internal static void Equal<T>(T expected, T found, [CallerLineNumber] int line = 0) =>
        That(
            EqualityComparer<T>.Default.Equals(expected, found),
            $"\nexpected: {expected}\nfound:    {found}", line);

    internal static void Lines(
        IEnumerable<string> expected, IEnumerable<string> found, [CallerLineNumber] int line = 0) =>
        Equal(string.Join("\n", expected), string.Join("\n", found), line);

    internal static void Contains(string part, string text, [CallerLineNumber] int line = 0) =>
        That(text.Contains(part), $"\n{part}\nis in\n{text}", line);

    internal static T Throws<T>(Action run, [CallerLineNumber] int line = 0)
        where T : Exception
    {
        try
        {
            run();
        }
        catch (T e)
        {
            return e;
        }
        throw new InvalidOperationException($"line {line}: no {typeof(T).Name} is thrown");
    }
}

// What the library has for tests.
internal static unsafe partial class Library
{
    private const string Name = "nativane_ffi";

    [LibraryImport(Name)]
    private static partial int nva_test_perform(ulong node, byte* action);

    [LibraryImport(Name)]
    private static partial byte* nva_test_property(ulong node, byte* name);

    [LibraryImport(Name)]
    private static partial byte* nva_test_describe(ulong node);

    [LibraryImport(Name)]
    private static partial byte* nva_test_parts(ulong node);

    [LibraryImport(Name)]
    private static partial byte* nva_test_rows(ulong node);

    [LibraryImport(Name)]
    private static partial ulong nva_test_child(ulong node, nuint index);

    [LibraryImport(Name)]
    private static partial byte* nva_last_error_message();

    [LibraryImport(Name)]
    internal static partial ulong nva_derived_new(
        ulong app, ulong* inputs, nuint count, delegate* unmanaged<void*, int> run, void* data,
        delegate* unmanaged<void*, void> release);

    [LibraryImport(Name)]
    private static partial int nva_signal_refresh(ulong signal);

    [LibraryImport(Name)]
    internal static partial ulong nva_effect_new(
        ulong node, ulong* signals, nuint count, delegate* unmanaged<void*, void> run, void* data,
        delegate* unmanaged<void*, void> release);

    // Does what a user does: "click", "toggle", "submit", "close", "type <text>" or
    // "number <n>". The effect is there after the next turn.
    internal static void Perform(Node node, string action) => Perform(node.Handle, action);

    internal static void Perform(ulong node, string action)
    {
        fixed (byte* text = Encoding.UTF8.GetBytes(action + "\0"))
        {
            Check.That(
                nva_test_perform(node, text) == 0,
                $"{action}: {Text(nva_last_error_message())}");
        }
    }

    // The same for a node that may not be on the screen yet. Whether it is done.
    internal static bool TryPerform(Node node, string action)
    {
        fixed (byte* text = Encoding.UTF8.GetBytes(action + "\0"))
        {
            return nva_test_perform(node.Handle, text) == 0;
        }
    }

    // The value of a property as Rust shows it.
    internal static string Property(Node node, string name)
    {
        fixed (byte* text = Encoding.UTF8.GetBytes(name + "\0"))
        {
            return Text(nva_test_property(node.Handle, text));
        }
    }

    // The node with all that is in it, as the core has it.
    internal static string Describe(Node node) => Describe(node.Handle);

    // Of one that has ended, that.
    internal static string Describe(ulong node) => Text(nva_test_describe(node));

    // The parts that a NativeHost tells, asked for now: "a=text 0,0,20,10; b= 20.5,0,20,10".
    internal static string PartsOf(Node node) => Text(nva_test_parts(node.Handle));

    // The rows that the platform was sent: "3 rows, 0-2 in view, a=x|y, *b=" with a * for a
    // selected one and a ? for one without texts. Of a List, the place and the text of each.
    internal static string Rows(Node node) => Text(nva_test_rows(node.Handle));

    // Those in view, as their key and their text.
    internal static (string Key, string Text)[] RowsInView(Node node) =>
        [
            .. Rows(node).Split(" in view")[1].Split(", ").Skip(1).Select(row =>
            {
                var parts = row.Split('=', 2);
                return (parts[0], parts.Length > 1 ? parts[1] : "");
            }),
        ];

    // The handle of a child at its place, such as a column of a Table or a row of a List.
    internal static ulong ChildOf(Node node, int index) => nva_test_child(node.Handle, (nuint)index);

    // Whether the library has given a signal up.
    internal static bool IsGone(ulong signal) => nva_signal_refresh(signal) != 0;

    private static string Text(byte* text) => Marshal.PtrToStringUTF8((nint)text) ?? "";
}
