using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

namespace Nativane;

// The library orders the updates, and the values live here. Who holds what, so that nothing
// keeps itself through the library, where the collector sees nothing:
//
// - a cell has the value, and what computes it;
// - the signal that the application gets has the cell and the handle, which its finalizer
//   releases;
// - a property that follows a signal holds the cell, and never the signal;
// - what computes a signal is held by its cell alone, and by the library weakly. Functions that
//   are made in one place share their variables in C#, so the function given to `Map` may hold
//   the signal that `Map` returns. Whoever reads the value keeps what computes it.
internal abstract class Cell
{
    // There is no value if it could not be computed.
    internal bool Has { get; private protected set; }

    internal Computed? Source;

    // How often a value was put, for who looks at it from time to time. 0 without one.
    internal ulong Version { get; private protected set; }
}

internal sealed class Cell<T> : Cell
{
    internal T Value { get; private set; } = default!;

    // The one way to a value, so that nobody forgets the version.
    internal Cell<T> Put(T value)
    {
        (Value, Has) = (value, true);
        Version++;
        return this;
    }
}

// A signal from which another one is computed.
internal readonly record struct Input(Ui Ui, ulong Handle, Cell Cell);

// What computes a signal.
internal abstract class Computed(Ui ui, Input[] inputs, string method, string file, int line)
    : Given(ui, method, file, line)
{
    private readonly Ui ui = ui;
    private readonly string method = method;
    private bool isTold;

    internal bool HasRun { get; private protected set; }

    // What the function has thrown the first time, for the caller of `Map`.
    internal Exception? Failure { get; private set; }

    // Returns whether the value has changed. An exception leaves it as it is.
    internal bool Run()
    {
        // After the end any thread may be here.
        var isFollowed = !ui.Ended;
        var before = Callbacks.Running;
        Callbacks.Running = this;
        if (isFollowed)
        {
            ui.Computations.Push(this);
        }
        try
        {
            return inputs.All(input => input.Cell.Has) && Compute();
        }
        catch (Exception e) when (!HasRun)
        {
            Failure = e;
            return false;
        }
        catch (Exception e)
        {
            Failed(e);
            return false;
        }
        finally
        {
            HasRun = true;
            if (isFollowed)
            {
                ui.Computations.Pop();
            }
            Callbacks.Running = before;
        }
    }

    protected abstract bool Compute();

    // Whether its function must not read this signal. Only the first time is an error.
    internal bool IsWrongInput(ulong signal)
    {
        if (isTold || inputs.Any(input => input.Handle == signal))
        {
            return false;
        }
        isTold = true;
        return true;
    }

    internal void Wrong(string reason) => ui.Wrong(method, reason, File, Line);
}

internal sealed class Computed<T> : Computed
{
    private readonly Func<T> compute;

    internal Computed(
        Ui ui, Func<T> compute, Input[] inputs, string method, string file, int line)
        : base(ui, inputs, method, file, line)
    {
        this.compute = compute;
        Cell.Source = this;
    }

    internal Cell<T> Cell { get; } = new();

    protected override bool Compute()
    {
        var value = compute();
        if (Cell.Has && Signal.IsSame(Cell.Value, value))
        {
            return false;
        }
        Cell.Put(value);
        return true;
    }
}

// What does not depend on the type of the value.
internal static class Signal
{
    internal const string NotAsync =
        "a function that computes a signal cannot be async, as the value has to be there when it "
        + "returns: load in a handler, and set a state";

    // When in doubt a value is another one. One object that is set again may have been changed
    // in place, and so may the bytes that a memory shows.
    internal static bool IsSame<T>(T old, T value)
    {
        if (value is ReadOnlyMemory<byte>
            || (!typeof(T).IsValueType && value is not (null or string)
                && ReferenceEquals(old, value)))
        {
            return false;
        }
        try
        {
            return EqualityComparer<T>.Default.Equals(old, value);
        }
        catch (Exception)
        {
            return false;
        }
    }

    internal static unsafe Signal<T> Derive<T>(
        Func<T> compute, string method, string file, int line, params Input[] inputs)
    {
        // An input of an application that has ended is an error of the one that goes on.
        var ui = inputs.Select(input => input.Ui).FirstOrDefault(one => !one.Ended, inputs[0].Ui);
        var computed = new Computed<T>(ui, compute, inputs, method, file, line);
        // The error of an input that could not be made was reported. It never changes.
        var handles = inputs.Select(input => input.Handle).Where(one => one != 0).ToArray();
        var isReported = handles.Length < inputs.Length;
        if (inputs.Any(input => input.Ui.IsElsewhere))
        {
            // The values may be changing, and no function of the application runs here.
            if (!isReported)
            {
                computed.Wrong(NativaneException.Elsewhere);
            }
            return new Signal<T>(ui, 0, computed.Cell);
        }
        ulong handle = 0;
        if (!ui.Ended)
        {
            fixed (ulong* first = handles)
            {
                handle = Native.nva_derived_new(
                    ui.Handle, first, (nuint)handles.Length, &Callbacks.Recompute,
                    Callbacks.Keep(computed, GCHandleType.Weak), &Callbacks.Release);
            }
            if (!isReported)
            {
                ui.Made(handle, method, computed.File, computed.Line);
            }
        }
        if (!computed.HasRun)
        {
            // It gets the value that it would have now.
            foreach (var input in inputs)
            {
                Refresh(input);
            }
            computed.Run();
        }
        if (computed.Failure is { } failure)
        {
            if (handle != 0)
            {
                _ = Native.nva_signal_release(handle);
            }
            ExceptionDispatchInfo.Throw(failure);
        }
        return new Signal<T>(ui, handle, computed.Cell);
    }

    // Brings the value up to date.
    internal static void Refresh(Input signal)
    {
        // Nothing computes that of a state.
        if (signal.Cell.Source is not null && signal.Handle != 0 && !signal.Ui.Ended)
        {
            _ = Native.nva_signal_refresh(signal.Handle);
        }
    }
}

/// <summary>A value that changes over time, to be read and to be followed by properties: a
/// <see cref="State{T}"/>, or what <c>Map</c> and <c>Combine</c> make of one.</summary>
/// <remarks>
/// <para>A function given to <c>Map</c> or <c>Combine</c> computes a value from those that it
/// gets, and changes nothing. It runs at once, and again when one of them has changed, and only
/// then. So it is an error if it reads another state or signal: name each with <c>Combine</c>.
/// What it throws the first time leaves <c>Map</c>; later the signal keeps its value, and the
/// error goes where errors go.</para>
/// <para>A value has changed unless it equals the old one. An object that is set again counts as
/// changed, as it may have been changed in place.</para>
/// <para>A signal lives as long as something needs it. Once the application has ended, it keeps
/// its last value.</para>
/// </remarks>
/// <typeparam name="T">The type of the value.</typeparam>
public class Signal<T>
{
    internal readonly Ui Ui;
    internal readonly Cell<T> Cell;

    internal Signal(Ui ui, ulong handle, Cell<T> cell)
    {
        Ui = ui;
        Handle = handle;
        Cell = cell;
        if (handle == 0)
        {
            GC.SuppressFinalize(this);
        }
    }

    /// <summary>Releases the handle, in a later turn and on the thread of the
    /// application.</summary>
    ~Signal() => Ui.ReleaseLater(Handle);

    /// <summary>The <c>nva_signal</c> of the C ABI, for tools and tests, or 0 if the signal could
    /// not be made, which is an error of its own. An application does not need it.</summary>
    public ulong Handle { get; }

    /// <summary>The value that it has now, also right after a state that it depends on was
    /// set.</summary>
    /// <remarks>On another thread than that of the application this is an error, and the value may
    /// be out of date.</remarks>
    /// <exception cref="NativaneException">It has no value, as that could not be
    /// computed.</exception>
    public T Value
    {
        get
        {
            if (!Ui.IsElsewhere)
            {
                Ui.Reads(Handle, Type);
                Signal.Refresh(Input);
            }
            else if (Handle != 0)
            {
                Ui.Wrong($"{Type}.Value", NativaneException.Elsewhere, "", 0);
            }
            if (!Cell.Has)
            {
                var (file, line) = NativaneException.Caller();
                throw new NativaneException(
                    "Signal.Value", "there is no value, as the signal could not be computed",
                    file, line);
            }
            return Cell.Value;
        }
    }

    // For errors.
    private protected virtual string Type => "Signal";

    internal Input Input => new(Ui, Handle, Cell);

    /// <summary>Makes a signal whose value is computed from that of this one.</summary>
    /// <typeparam name="TResult">The type of the value.</typeparam>
    /// <param name="compute">Computes it, at once and after each change.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The new signal.</returns>
    public Signal<TResult> Map<TResult>(
        Func<T, TResult> compute,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        if (compute is null)
        {
            return None<TResult>("Signal.Map", "takes a function, not null", file, line);
        }
        var cell = Cell;
        return Signal.Derive(() => compute(cell.Value), "Signal.Map", file, line, Input);
    }

    /// <summary>Makes a signal whose value is computed from those of this one and of another one
    /// of the same application.</summary>
    /// <typeparam name="TOther">The type of the other value.</typeparam>
    /// <typeparam name="TResult">The type of the new value.</typeparam>
    /// <param name="other">The other signal.</param>
    /// <param name="compute">Computes it, at once and after each change of one of them.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The new signal.</returns>
    public Signal<TResult> Combine<TOther, TResult>(
        Signal<TOther> other,
        Func<T, TOther, TResult> compute,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "Signal.Combine";
        if (other is null)
        {
            return None<TResult>(method, "takes a signal, not null", file, line);
        }
        if (compute is null)
        {
            return None<TResult>(method, "takes a function, not null", file, line);
        }
        var (one, two) = (Cell, other.Cell);
        return Signal.Derive(
            () => compute(one.Value, two.Value), method, file, line, Input, other.Input);
    }

    /// <summary>The value as a text within <c>&lt;State &gt;</c> or <c>&lt;Signal &gt;</c>, so
    /// that a signal in place of its value is seen.</summary>
    /// <returns>The text.</returns>
    public override string ToString() =>
        Cell.Has && !Ui.IsElsewhere ? $"<{Type} {Cell.Value}>" : $"<{Type}>";

    /// <summary>Not for use: an <c>async</c> function cannot compute a signal.</summary>
    /// <typeparam name="TResult">The type of the value.</typeparam>
    /// <param name="compute">The function.</param>
    /// <returns>Nothing.</returns>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Signal.NotAsync, true)]
    public Signal<TResult> Map<TResult>(Func<T, Task<TResult>> compute) =>
        throw new NotSupportedException();

    /// <inheritdoc cref="Map{TResult}(Func{T, Task{TResult}})"/>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Signal.NotAsync, true)]
    public Signal<Task> Map(Func<T, Task> compute) => throw new NotSupportedException();

    /// <summary>Not for use: an <c>async</c> function cannot compute a signal.</summary>
    /// <typeparam name="TOther">The type of the other value.</typeparam>
    /// <typeparam name="TResult">The type of the new value.</typeparam>
    /// <param name="other">The other signal.</param>
    /// <param name="compute">The function.</param>
    /// <returns>Nothing.</returns>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Signal.NotAsync, true)]
    public Signal<TResult> Combine<TOther, TResult>(
        Signal<TOther> other, Func<T, TOther, Task<TResult>> compute) =>
        throw new NotSupportedException();

    /// <inheritdoc cref="Combine{TOther, TResult}(Signal{TOther}, Func{T, TOther, Task{TResult}})"/>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Signal.NotAsync, true)]
    public Signal<Task> Combine<TOther>(Signal<TOther> other, Func<T, TOther, Task> compute) =>
        throw new NotSupportedException();

    // A signal without a value, after its error.
    private Signal<TResult> None<TResult>(string method, string reason, string file, int line)
    {
        Ui.Wrong(method, reason, file, line);
        return new Signal<TResult>(Ui, 0, new Cell<TResult>());
    }
}

/// <summary>A signal whose value the application sets. <c>ui.State(value)</c> makes it.</summary>
/// <typeparam name="T">The type of the value.</typeparam>
public sealed class State<T> : Signal<T>
{
    internal State(Ui ui, ulong handle, T value)
        : base(ui, handle, new Cell<T>().Put(value))
    {
    }

    /// <summary>The value that it has now. Properties follow a change in the next turn. The same
    /// value does nothing.</summary>
    /// <remarks>On another thread than that of the application, and in a function that computes a
    /// signal, setting it is an error that changes nothing.</remarks>
    public new T Value
    {
        get => base.Value;
        set => Change(value, "State.Value", "", 0);
    }

    private protected override string Type => "State";

    /// <summary>Sets the value, as <see cref="Value"/> does.</summary>
    /// <param name="value">The new value.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    // Preferred for `Set(value)`. A method with optional parameters is no Action<T>, so
    // `OnChange(name.Set)` takes the other one.
    [OverloadResolutionPriority(1)]
    public void Set(T value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Change(value, "State.Set", file, line);

    /// <summary>Sets the value, for a method that is given as a handler:
    /// <c>OnChange(name.Set)</c>.</summary>
    /// <param name="value">The new value.</param>
    public void Set(T value) => Change(value, "State.Set", "", 0);

    private void Change(T value, string method, string file, int line)
    {
        // The error of a state that could not be made was reported.
        if (Handle == 0 || (!Ui.IsElsewhere && Signal.IsSame(Cell.Value, value))
            || !Ui.CanChange(method, file, line))
        {
            return;
        }
        // The library runs nothing of the application inside this call.
        var status = Native.nva_source_changed(Handle);
        if (status == 0)
        {
            Cell.Put(value);
        }
        Ui.Check(status, method, file, line);
    }
}
