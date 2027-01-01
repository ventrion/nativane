using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Threading;

namespace Nativane;

/// <summary>Makes the nodes and states of one application.</summary>
public sealed unsafe partial class Ui
{
    private readonly int thread = Environment.CurrentManagedThreadId;
    private readonly Action<Exception>? onError;
    private readonly ConcurrentQueue<ulong> released = new();
    private int isReleasePosted;
    private bool isReporting;

    internal Ui(Action<Exception>? onError) => this.onError = onError;

    // The application of the library.
    internal ulong App;

    // What was wrong while the interface was built; null after that.
    internal List<Exception>? Errors = [];

    internal volatile bool Ended;

    internal bool IsElsewhere => Environment.CurrentManagedThreadId != thread;

    /// <summary>A state: a value that the application sets.</summary>
    /// <typeparam name="T">The type of the value.</typeparam>
    /// <param name="value">The first value.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The state.</returns>
    public State<T> State<T>(T value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        var handle = Native.nva_source_new(App);
        if (handle == 0)
        {
            Check(Native.nva_last_error(), "Ui.State", file, line);
        }
        return new State<T>(this, handle, value);
    }

    /// <summary>Runs a function in a later turn, on the thread of the application. It may be
    /// called on any thread.</summary>
    /// <param name="task">The function.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void Post(Action task, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Post(task, "Ui.Post", file, line);

    /// <summary>Ends the application.</summary>
    public void Quit() => _ = Native.nva_app_quit(App);

    // Whether the application has taken the task.
    internal bool Post(Action task, string method, string file, int line) =>
        !Ended && Native.nva_app_post(
            App, &Callbacks.Posted,
            Callbacks.Keep(new Held(this, task, method, file, line)), &Callbacks.Release) == 0;

    // Called by the finalizers of signals, on their thread: one task releases all.
    internal void ReleaseLater(ulong signal)
    {
        if (Ended)
        {
            return;
        }
        released.Enqueue(signal);
        if (Interlocked.Exchange(ref isReleasePosted, 1) == 0)
        {
            Post(ReleaseNow, "Ui.Release", "", 0);
        }
    }

    private void ReleaseNow()
    {
        Volatile.Write(ref isReleasePosted, 0);
        while (released.TryDequeue(out var signal))
        {
            _ = Native.nva_signal_release(signal);
        }
    }

    // Reports the status of a call that has just been made, if it is an error.
    internal void Check(int status, string method, string file, int line)
    {
        // A callback that has failed has reported itself.
        if (status == 0 || status == NativeStatus.Callback || Ended)
        {
            return;
        }
        var reason = status == NativeStatus.Thread
            ? "this is another thread than that of the application: use Ui.Post"
            : Utf8.LastError();
        Wrong(method, reason, file, line);
    }

    // With a line of 0 it is looked for in the stack, with a negative one there is none.
    internal void Wrong(string method, string reason, string file, int line)
    {
        if (Ended)
        {
            return;
        }
        if (line == 0)
        {
            (file, line) = NativaneException.Caller();
        }
        Report(new NativaneException(method, reason, file, line));
    }

    // A function of the application has thrown.
    internal void Failed(string method, Exception e, string file, int line) =>
        Report(new NativaneException(method, $"{e.GetType().Name}: {e.Message}", file, line, e));

    // Never throws: it is called where C is on the stack.
    private void Report(NativaneException error)
    {
        if (IsElsewhere || Ended)
        {
            Console.Error.WriteLine($"nativane: {error.Message}");
        }
        else if (Errors is { } errors)
        {
            errors.Add(error);
        }
        else if (onError is null || isReporting)
        {
            // Also what the handler of errors does wrong, so that it does not call itself.
            Console.Error.WriteLine($"nativane: {error.Message}");
        }
        else
        {
            isReporting = true;
            try
            {
                onError(error);
            }
            catch (Exception e)
            {
                Console.Error.WriteLine($"nativane: {error.Message}\nnativane: App.OnError: {e.Message}");
            }
            finally
            {
                isReporting = false;
            }
        }
    }
}
