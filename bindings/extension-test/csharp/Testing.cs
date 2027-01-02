// What the library has for the tests alone (nativane_extension_test_test.h), and what an author
// writes by hand, as an extension of others would have it.
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Nativane.Extensions;

namespace Nativane.ExtensionTest;

public sealed unsafe partial class Stepper
{
    private static readonly ExtensionEvent<ValueTuple> askEvent =
        ExtensionEvent.Plain("OnAsk", &Testing.nativane_extension_test_stepper_test_on_ask);

    private static readonly ExtensionEvent<double> levelEvent =
        ExtensionEvent.Number("OnLevel", &Testing.nativane_extension_test_stepper_test_on_level);

    /// <summary>Hears an internal event, as a package hears one of its extension.</summary>
    public Stepper OnAsk(
        Action function, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        Instance.Hear(askEvent, function, file, line);
        return this;
    }

    /// <summary>Hears one with a value.</summary>
    public Stepper OnLevel(
        Action<double> function, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        Instance.Hear(levelEvent, function, file, line);
        return this;
    }

    /// <summary>A call of the library within which the first event comes.</summary>
    public Stepper AskOf([CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        Instance.Call(
            "AskOf", of => Testing.nativane_extension_test_stepper_test_ask_of(of), file, line);
        return this;
    }

    /// <summary>What the layout has given the node.</summary>
    public (double Width, double Height)? Size => Instance.Size;

    /// <summary>A mistake with something of the package that is no method of a node.</summary>
    public void Mistake([CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Instance.Report("Pen.Rect", "this is no number", file, line);

    /// <summary>Has a function compute something from a signal, when <c>Computed.Run</c>
    /// says.</summary>
    public Computed<T> Compute<T>(
        Signal<T> signal, Action<T> function, [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        new(new ExtensionComputed<T>(Instance, "Draw", signal, file, line), function);
}

/// <summary>What the code by hand of a package computes.</summary>
public sealed class Computed<T>(ExtensionComputed<T> computed, Action<T> function)
{
    /// <summary>Whether there is a signal.</summary>
    public bool IsUsable => computed.IsUsable;

    /// <summary>Whether that has another value than in the last run.</summary>
    public bool IsOutdated => computed.IsOutdated;

    /// <summary>Runs the function, and says whether it has come to its end.</summary>
    public bool Run() => computed.Run(function);

    /// <summary>Tells of something wrong with what it does.</summary>
    public void Complain(string reason) => computed.Complain(reason);
}

/// <summary>Why a kind cannot be used.</summary>
public enum Fault
{
    /// <summary>The package needs a newer library.</summary>
    Version,

    /// <summary>The package was made for an older library.</summary>
    Newer,

    /// <summary>The package was made for an older Nativane.</summary>
    Older,

    /// <summary>The package was made for a newer one.</summary>
    Younger,

    /// <summary>There is no library.</summary>
    Missing,

    /// <summary>There is none, and the package says what to install.</summary>
    Advised,
}

/// <summary>A kind whose library does not serve.</summary>
public sealed unsafe class Unserved(
    Ui ui, Fault fault, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    : Extension<Unserved>(
        ui,
        ExtensionLibrary.Frame + fault switch { Fault.Older => -1, Fault.Younger => 1, _ => 0 },
        () => KindOf(fault), file, line)
{
    private static ExtensionKind KindOf(Fault fault) => new(
        fault switch
        {
            Fault.Version => new(
                "nativane_extension_test", 2,
                &Native.nativane_extension_test_version, &Native.nativane_extension_test_last_error),
            Fault.Newer => new(
                "nativane_extension_test", 0,
                &Native.nativane_extension_test_version, &Native.nativane_extension_test_last_error),
            _ => new(
                "nativane_nowhere", 1, &Testing.nativane_nowhere_version,
                &Native.nativane_extension_test_last_error)
            {
                Missing = fault == Fault.Advised
                    ? new Dictionary<string, string>
                    {
                        ["somewhat"] = "Not this.",
                        ["nativane_nowhere"] = "Install it.",
                    }
                    : [],
            },
        },
        "Unserved", &Native.nativane_extension_test_stepper_new,
        &Native.nativane_extension_test_stepper_widget, &Native.nativane_extension_test_stepper_free);
}

/// <summary>What the library has for the tests: most is about the instance that was made
/// last.</summary>
public static unsafe partial class Testing
{
    private const string Name = "nativane_extension_test";

    private static Func<int>? onHeard;

    /// <summary>How many instances there are.</summary>
    public static int Count => nativane_extension_test_test_count();

    /// <summary>Its number.</summary>
    public static double Amount => nativane_extension_test_test_amount();

    /// <summary>What else it has.</summary>
    public static (bool Wraps, string Unit, Tone Tone) Has =>
        (nativane_extension_test_test_wraps() != 0, Text(nativane_extension_test_test_unit()),
            (Tone)nativane_extension_test_test_tone());

    /// <summary>How often its number was set.</summary>
    public static int Calls => nativane_extension_test_test_calls();

    /// <summary>How often it was given another value.</summary>
    public static int Given => nativane_extension_test_test_given();

    /// <summary>What the application has handled.</summary>
    public static string Heard => Text(nativane_extension_test_test_heard());

    /// <summary>Whether an instance was freed within an internal event.</summary>
    public static int FreedWithin => nativane_extension_test_test_freed_within();

    /// <summary>Its drawing.</summary>
    public static (double[] Numbers, string Text) Shown
    {
        get
        {
            double* first;
            var count = nativane_extension_test_test_numbers(&first);
            return (new ReadOnlySpan<double>(first, (int)count).ToArray(),
                Text(nativane_extension_test_test_text()));
        }
    }

    /// <summary>What the next one begins with, or that it fails.</summary>
    public static void Begin(double amount, bool fails) =>
        nativane_extension_test_test_begin(amount, fails ? 1 : 0);

    /// <summary>The user presses a button.</summary>
    public static void Step(double by) => nativane_extension_test_test_step(by);

    /// <summary>It goes on to another number by itself, and keeps that.</summary>
    public static void Lead(double to) => nativane_extension_test_test_lead(to);

    /// <summary>The status with which it keeps it.</summary>
    public static void KeepWith(int status) => nativane_extension_test_test_keep_with(status);

    /// <summary>What it does when it learns that an event was handled.</summary>
    public static void OnHeard(Func<int>? function)
    {
        onHeard = function;
        nativane_extension_test_test_on_heard(function is null ? null : &RunOnHeard, null);
    }

    /// <summary>Then the user presses a button too, or it refuses that.</summary>
    public static void WhenHeard(double step, bool refuses) =>
        nativane_extension_test_test_when_heard(step, refuses ? 1 : 0);

    /// <summary>A newer library, which tells of this tone.</summary>
    public static void TellTone(int tone) => nativane_extension_test_test_tell_tone(tone);

    /// <summary>The next one that is freed tells of an event first.</summary>
    public static void TellOnFree() => nativane_extension_test_test_tell_on_free();

    /// <summary>Whether the stand-in has a widget.</summary>
    public static void ShowSomething(bool isThere) =>
        nativane_extension_test_test_show_something(isThere ? 1 : 0);

    /// <summary>The loop comes back to the library.</summary>
    public static void Idle() => nativane_extension_test_test_idle();

    /// <summary>It tells of the internal event.</summary>
    public static void Ask() => nativane_extension_test_test_ask();

    /// <summary>It tells of the one with a value.</summary>
    public static void Level(double level) => nativane_extension_test_test_level(level);

    /// <summary>Sets a state with a call that the compiler gives no line.</summary>
    public static void Change<T>(State<T> state, T value) => state.Value = value;

    [UnmanagedCallersOnly]
    private static int RunOnHeard(void* data)
    {
        try
        {
            return onHeard!();
        }
        catch (Exception e)
        {
            Console.Error.WriteLine(e);
            return -1;
        }
    }

    private static string Text(byte* text) => Marshal.PtrToStringUTF8((nint)text) ?? "";

    [LibraryImport("nativane_nowhere")]
    internal static partial uint nativane_nowhere_version();

    [LibraryImport(Name)]
    internal static partial int nativane_extension_test_stepper_test_on_ask(
        nint of, delegate* unmanaged<void*, void> function, void* data);

    [LibraryImport(Name)]
    internal static partial int nativane_extension_test_stepper_test_on_level(
        nint of, delegate* unmanaged<void*, double, void> function, void* data);

    [LibraryImport(Name)]
    internal static partial int nativane_extension_test_stepper_test_ask_of(nint of);

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_begin(double amount, int fails);

    [LibraryImport(Name)]
    private static partial int nativane_extension_test_test_count();

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_step(double by);

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_lead(double to);

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_keep_with(int status);

    [LibraryImport(Name)]
    private static partial byte* nativane_extension_test_test_heard();

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_on_heard(
        delegate* unmanaged<void*, int> function, void* data);

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_when_heard(double step, int refuses);

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_tell_tone(int tone);

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_tell_on_free();

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_show_something(int isThere);

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_idle();

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_ask();

    [LibraryImport(Name)]
    private static partial void nativane_extension_test_test_level(double level);

    [LibraryImport(Name)]
    private static partial int nativane_extension_test_test_freed_within();

    [LibraryImport(Name)]
    private static partial double nativane_extension_test_test_amount();

    [LibraryImport(Name)]
    private static partial int nativane_extension_test_test_wraps();

    [LibraryImport(Name)]
    private static partial byte* nativane_extension_test_test_unit();

    [LibraryImport(Name)]
    private static partial int nativane_extension_test_test_tone();

    [LibraryImport(Name)]
    private static partial nuint nativane_extension_test_test_numbers(double** numbers);

    [LibraryImport(Name)]
    private static partial byte* nativane_extension_test_test_text();

    [LibraryImport(Name)]
    private static partial int nativane_extension_test_test_calls();

    [LibraryImport(Name)]
    private static partial int nativane_extension_test_test_given();
}
