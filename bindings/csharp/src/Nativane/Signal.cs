using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Nativane;

// The value of a signal, which the callbacks hold, and not the signal.
internal sealed class Cell<T>
{
    internal T Value = default!;
    internal bool Has;

    // What computes it, which the library holds weakly: whoever reads the value keeps it.
    internal Computed? Source;
}

// The computation of a derived signal.
internal abstract class Computed
{
    internal abstract bool Run();

    internal abstract void Failed(Exception e);
}

internal sealed class Computed<T>(
    Ui ui, Func<T> compute, Cell<T> cell, string method, string file, int line) : Computed
{
    internal override bool Run()
    {
        var value = compute();
        if (cell.Has && Signal.IsSame(cell.Value, value))
        {
            return false;
        }
        cell.Value = value;
        cell.Has = true;
        return true;
    }

    internal override void Failed(Exception e)
    {
        ui.Failed(method, e, file, line);
        Callbacks.Fail();
    }
}

// What does not depend on the type of the value.
internal static class Signal
{
    // One object that is set again may have been changed in place, so it counts as a change.
    internal static bool IsSame<T>(T old, T value) =>
        (typeof(T).IsValueType || value is null || value is string || !ReferenceEquals(old, value))
        && EqualityComparer<T>.Default.Equals(old, value);
}

/// <summary>A value that changes over time, which properties can follow.</summary>
/// <typeparam name="T">The type of the value.</typeparam>
public class Signal<T>
{
    internal readonly Ui Ui;

    // 0 for a signal that could not be made.
    internal readonly ulong Handle;
    internal readonly Cell<T> Cell;

    internal Signal(Ui ui, ulong handle, Cell<T> cell)
    {
        Ui = ui;
        Handle = handle;
        Cell = cell;
    }

    /// <summary>Releases the handle of the signal, on the thread of the application.</summary>
    ~Signal()
    {
        if (Handle != 0)
        {
            Ui.ReleaseLater(Handle);
        }
    }

    /// <summary>The value that it has now.</summary>
    public T Value
    {
        get
        {
            if (Handle != 0 && !Ui.Ended && !Ui.IsElsewhere)
            {
                // A failure leaves the value that there is.
                _ = Native.nva_signal_refresh(Handle);
            }
            var value = Cell.Value;
            GC.KeepAlive(this);
            return value;
        }
    }

    /// <summary>A signal whose value is computed from that of this one.</summary>
    /// <typeparam name="TResult">The type of the value.</typeparam>
    /// <param name="compute">Computes it, at once and after each change.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The new signal.</returns>
    public unsafe Signal<TResult> Map<TResult>(
        Func<T, TResult> compute,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        var cell = new Cell<TResult>();
        if (compute is null)
        {
            if (Handle != 0)
            {
                Ui.Wrong("Signal.Map", "takes a function, not null", file, line);
            }
            return new Signal<TResult>(Ui, 0, cell);
        }
        var from = Cell;
        var computed = new Computed<TResult>(Ui, () => compute(from.Value), cell, "Signal.Map", file, line);
        cell.Source = computed;
        ulong handle = 0;
        if (Handle != 0)
        {
            var input = Handle;
            // Weak: functions that are made in one place share their variables in C#, so
            // the function may hold the signal that is returned here.
            handle = Native.nva_derived_new(
                Ui.App, &input, 1, &Callbacks.Recompute,
                Callbacks.Keep(computed, GCHandleType.Weak), &Callbacks.Release);
            if (handle == 0)
            {
                Ui.Check(Native.nva_last_error(), "Signal.Map", file, line);
            }
        }
        GC.KeepAlive(this);
        return new Signal<TResult>(Ui, handle, cell);
    }
}

/// <summary>A signal whose value the application sets.</summary>
/// <typeparam name="T">The type of the value.</typeparam>
public sealed class State<T> : Signal<T>
{
    internal State(Ui ui, ulong handle, T value)
        : base(ui, handle, new Cell<T> { Value = value, Has = true })
    {
    }

    /// <summary>The value that it has now. Setting it changes what follows it.</summary>
    public new T Value
    {
        get => base.Value;
        set => Set(value, "", 0);
    }

    /// <summary>Changes the value.</summary>
    /// <param name="value">The new value.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    // Preferred for `Set(value)`. A method with optional parameters is no Action<T>, so
    // `OnChange(name.Set)` takes the other one.
    [OverloadResolutionPriority(1)]
    public void Set(T value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        if (Handle == 0 || Ui.Ended || (!Ui.IsElsewhere && Signal.IsSame(Cell.Value, value)))
        {
            return;
        }
        // The library says first whether it may change, on another thread for example.
        var status = Native.nva_source_changed(Handle);
        if (status == 0)
        {
            Cell.Value = value;
        }
        else
        {
            Ui.Check(status, "State.Set", file, line);
        }
        GC.KeepAlive(this);
    }

    /// <summary>Changes the value, for a method that is given as a handler.</summary>
    /// <param name="value">The new value.</param>
    public void Set(T value) => Set(value, "", 0);
}
