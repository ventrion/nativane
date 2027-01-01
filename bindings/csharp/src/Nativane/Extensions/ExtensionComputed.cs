using System;
using System.ComponentModel;

namespace Nativane.Extensions;

/// <summary>A function of the application that computes something from the value of a signal, such
/// as a drawing, at times that the extension chooses. For code that is written by hand in the
/// package of an extension.</summary>
/// <remarks>What holds for the function of <c>Map</c> holds for it: it is an error if it reads
/// another state or signal, or sets a state. An exception is an error at the line that has made
/// this.</remarks>
/// <typeparam name="T">The type of the value.</typeparam>
[EditorBrowsable(EditorBrowsableState.Never)]
public sealed class ExtensionComputed<T>
{
    // It keeps the signal, so that this can have it computed, for as long as the node is there.
    private readonly Signal<T>? signal;
    private readonly Computation? computation;
    // The version of the value that was run last, plus 1, or 0.
    private ulong seen;

    /// <summary>Makes one. Nothing runs yet.</summary>
    /// <param name="instance">That of the handle.</param>
    /// <param name="method">The method that its errors name, such as <c>Draw</c>.</param>
    /// <param name="signal">What the application gives.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    public ExtensionComputed(
        ExtensionInstance instance, string method, Signal<T> signal, string file, int line)
    {
        // Else the node could not be made either, which was reported.
        if (!instance.IsMade)
        {
            return;
        }
        var ui = instance.Ui;
        method = instance.Named(method);
        if (signal is null)
        {
            ui.Wrong(method, "takes a signal, not null", file, line);
        }
        else if (!ReferenceEquals(signal.Ui, ui) && !signal.Ui.Ended && signal.Handle != 0)
        {
            ui.Wrong(method, "the signal belongs to another application", file, line);
        }
        else
        {
            this.signal = signal;
            computation = new Computation(ui, signal.Input, method, file, line);
        }
    }

    /// <summary>Whether there is a signal to compute from. Without one an error was
    /// reported.</summary>
    public bool IsUsable => signal is not null;

    /// <summary>Whether the signal has another value than when this was run last, or it never
    /// was.</summary>
    public bool IsOutdated => Present() is var present && present != 0 && present != seen;

    /// <summary>Runs a function with the present value.</summary>
    /// <param name="compute">The function.</param>
    /// <returns>Whether it has come to its end. It does not without a value, as the signal could
    /// not be computed, nor if it throws, which is reported.</returns>
    public bool Run(Action<T> compute)
    {
        seen = Present();
        if (seen == 0)
        {
            return false;
        }
        // Kept, as the function may do anything.
        var value = signal!.Cell.Value;
        return computation!.Run(() => compute(value));
    }

    /// <summary>Reports what is wrong with what the function does, at the line that has made
    /// this.</summary>
    /// <param name="reason">What is wrong.</param>
    public void Complain(string reason) => computation?.Wrong(reason);

    // The version of the present value plus 1, or 0 without one.
    private ulong Present()
    {
        if (signal is null)
        {
            return 0;
        }
        // One that depends on a state that has just been set is computed now.
        Signal.Refresh(signal.Input);
        return signal.Cell.Has ? signal.Cell.Version + 1 : 0;
    }

    private sealed class Computation : Computed
    {
        private Action? compute;
        private bool isDone;

        internal Computation(Ui ui, Input input, string method, string file, int line)
            : base(ui, [input], method, file, line) =>
            // No caller waits for what the first run throws.
            HasRun = true;

        internal bool Run(Action run)
        {
            (compute, isDone) = (run, false);
            Run();
            compute = null;
            return isDone;
        }

        protected override bool Compute()
        {
            compute!();
            isDone = true;
            return false;
        }
    }
}
