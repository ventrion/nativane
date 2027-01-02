using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;

namespace Nativane;

/// <summary>Makes the nodes and states of one application.</summary>
/// <remarks>
/// It belongs to the thread that has called <see cref="App.Run(Action{Ui})"/> or
/// <see cref="App.Start(Action{Ui})"/>, and so do the nodes and signals. On
/// another one only <see cref="Post(Action, string, int)"/> and <see cref="Quit"/> work, and
/// every other call is an error. Once the application has ended, calls do nothing and say
/// nothing.
/// </remarks>
public sealed unsafe partial class Ui
{
    private readonly int thread = Environment.CurrentManagedThreadId;
    private Action<NativaneException>? onError;

    // What was wrong while the interface was built; null after that.
    private List<Exception>? errors = [];

    // The errors that the handler gets in the next turn. It is the lock for `errors` and for
    // the end, too, as other threads add to both.
    private readonly Queue<NativaneException> waiting = new();
    private bool isTelling;

    // The lines whose signals have read what is no input of them. Each is told of once.
    private readonly HashSet<(string File, int Line)> told = [];

    // The signals that nobody has any more.
    private readonly ConcurrentQueue<ulong> released = new();
    private int isReleasePosted;

    internal volatile bool Ended;

    // The last one of those that run after the end, which each wait for the one before.
    private readonly TaskCompletionSource end = new();
    private Task last;

    // The functions that compute a signal and are running, the innermost on top.
    internal readonly Stack<Computed> Computations = new();

    // How many functions are running that compute something else, such as the parts of a widget
    // or a key of records, and how many that build a row of a List, in which the library refuses
    // changes itself.
    private int computing;
    private int building;

    internal Ui(ulong app, Action<NativaneException>? onError)
    {
        Handle = app;
        this.onError = onError;
        last = end.Task;
        Context = new Context(this);
    }

    internal Context Context { get; }

    // The method that has started the application, for errors that are the fault of no call.
    internal string Starter { get; init; } = "App.Run";

    /// <summary>The <c>nva_app</c> of the C ABI, for tools and tests. An application does not
    /// need it.</summary>
    public ulong Handle { get; }

    // Whether this thread must not look at anything of the application. After the end nothing
    // changes, so every thread may.
    internal bool IsElsewhere => !Ended && Environment.CurrentManagedThreadId != thread;

    // Whether a function is running that only computes.
    internal bool IsComputing => Computations.Count > 0 || computing > 0;

    internal bool IsBuilt => Volatile.Read(ref errors) is null;

    internal bool HasErrors => errors is { Count: > 0 };

    /// <summary>Makes a state: a value that the application sets, and that properties can
    /// follow.</summary>
    /// <typeparam name="T">The type of the value.</typeparam>
    /// <param name="value">The first value.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The state.</returns>
    public State<T> State<T>(
        T value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        new(this, Made(Native.nva_source_new(Handle), "Ui.State", file, line), value);

    /// <summary>Runs a function in the next turn, on the thread of the application, after those
    /// posted before it. It may be called on any thread, which brings the result of that into
    /// the interface.</summary>
    /// <remarks>
    /// A thread that reports its progress does so no more often than the screen changes: what it
    /// posts faster than the application gets it done takes memory.
    /// <para>A function that waits returns a <c>Task</c>. The exceptions of a <c>ValueTask</c> would
    /// be lost without a word: turn it into a <c>Task</c> with <c>AsTask()</c>.</para>
    /// </remarks>
    /// <param name="task">The function.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>Whether it is on its way, which it is not once the application has ended. If
    /// that ends first, the function does not run.</returns>
    public bool Post(
        Action task, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        PostAny(task, file, line);

    /// <inheritdoc cref="Post(Action, string, int)"/>
    public bool Post(
        Func<Task> task, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        PostAny(task, file, line);

    /// <summary>Puts a text on the clipboard, in place of what is there, for a button such as
    /// "Copy link". Text fields copy by themselves.</summary>
    /// <remarks>It takes effect after the handler that is running, or when the application
    /// starts.</remarks>
    /// <param name="text">The text.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void CopyText(
        string text, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        const string method = "Ui.CopyText";
        if (!CanChange(method, file, line))
        {
            return;
        }
        try
        {
            Check(Utf8.Give(text, Handle, &Native.nva_app_copy_text), method, file, line);
        }
        catch (Refused e)
        {
            Wrong(method, e.Message, file, line);
        }
    }

    /// <summary>Reads the text on the clipboard and calls a function with it, in which each line
    /// break is <c>\n</c>. Text fields paste by themselves.</summary>
    /// <remarks>
    /// The function runs once and later, never inside this call: many platforms answer later,
    /// and may ask the user first. It gets an empty text if there is none, or if it is refused.
    /// If the application ends before the answer, it does not run.
    /// </remarks>
    /// <param name="handler">Gets the text.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void PasteText(
        Action<string> handler,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        PasteAny(handler, file, line);

    /// <inheritdoc cref="PasteText(Action{string}, string, int)"/>
    public void PasteText(
        Func<string, Task> handler,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        PasteAny(handler, file, line);

    private void PasteAny(Delegate handler, string file, int line)
    {
        const string method = "Ui.PasteText";
        if (!CanChange(method, file, line))
        {
            return;
        }
        if (handler is null)
        {
            Wrong(method, "takes a function, not null", file, line);
            return;
        }
        var held = Callbacks.Keep(new Held(this, handler, method, file, line));
        var status = Native.nva_app_paste_text(
            Handle, &Callbacks.Pasted, held, &Callbacks.Release);
        Check(status, method, file, line);
    }

    /// <summary>Ends the application, for a "Quit" in a menu: closes all windows without their
    /// <c>OnCloseRequested</c>, and runs their <c>OnClosed</c>.</summary>
    /// <remarks>
    /// It takes effect after the handler that is running, and after the handlers for what the
    /// user has done before. Posted functions that have not run do not run any more: post this
    /// one to end after them. It may be called on any thread.
    /// </remarks>
    public void Quit() => _ = Native.nva_app_quit(Handle);

    private bool PostAny(Delegate task, string file, int line)
    {
        if (task is null)
        {
            Wrong("Ui.Post", "takes a function, not null", file, line);
            return !Ended;
        }
        return Post(task, "Ui.Post", file, line);
    }

    // Whether the application has taken the task.
    internal bool Post(Delegate task, string method, string file, int line) =>
        !Ended && Native.nva_app_post(
            Handle, &Callbacks.Posted,
            Callbacks.Keep(new Held(this, task, method, file, line)), &Callbacks.Release) == 0;

    // Runs what follows an `await` in the next turn, or after the end.
    internal void Continue(Action function) =>
        _ = Native.nva_app_post(
            Handle, &Callbacks.Continued, Callbacks.Keep(new Rest(this, function)),
            &Callbacks.ReleaseRest);

    // It runs on a thread of the pool, one after the other as before the end.
    internal void RunAfterEnd(Rest rest)
    {
        lock (waiting)
        {
            last = last.ContinueWith(
                _ => rest.CallAfterEnd(), CancellationToken.None, TaskContinuationOptions.None,
                TaskScheduler.Default);
        }
    }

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
            Post(ReleaseNow, "Ui.Release", "", -1);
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

    // The handle of something that the library has just made, or 0 after its error.
    internal ulong Made(ulong handle, string method, string file, int line)
    {
        if (handle == 0)
        {
            Check(Native.nva_last_error(), method, file, line);
        }
        return handle;
    }

    // Whether the clipboard or a state can be changed here. The library knows of the functions
    // that it has called, but not of one that computes a signal which could not be made.
    internal bool CanChange(string method, string file, int line)
    {
        if (!Ended && !IsElsewhere && !IsComputing)
        {
            return true;
        }
        var reason = IsElsewhere ? NativaneException.Elsewhere : NativaneException.OnlyComputes;
        Wrong(method, reason, file, line);
        return false;
    }

    // Runs a function that only computes something, such as the parts of a widget or a key of
    // records.
    internal TResult Compute<TResult>(Func<TResult> run)
    {
        computing++;
        try
        {
            return run();
        }
        finally
        {
            computing--;
        }
    }

    // Runs what builds a row of a List. Its errors wait, as those of what computes: what the
    // handler made would go with the row.
    internal void BuildRow(Action run)
    {
        building++;
        try
        {
            run();
        }
        finally
        {
            building--;
        }
    }

    // Called when the application reads a signal. Another signal whose function does it would
    // not learn of a change, unless this one is its input.
    internal void Reads(ulong signal, string type)
    {
        // One that could not be made never changes.
        if (Ended || signal == 0 || !Computations.TryPeek(out var reader)
            || !reader.IsWrongInput(signal))
        {
            return;
        }
        if (reader.Line == 0 || told.Add((reader.File, reader.Line)))
        {
            reader.Wrong(type == "Records"
                ? "these records are read but are no input: name what Selected or Map makes of them "
                    + "with Combine"
                : $"this {type.ToLowerInvariant()} is read but is no input: name it with Combine");
        }
    }

    // Reports the status of a call that has just been made, if it is an error.
    internal void Check(int status, string method, string file, int line)
    {
        // On another thread, this application may have ended meanwhile.
        if (status != 0 && (status != NativeStatus.Ended || !IsElsewhere))
        {
            var reason = status switch
            {
                NativeStatus.Thread => NativaneException.Elsewhere,
                NativeStatus.Ended => "this belongs to an application that has ended",
                _ => Utf8.LastError(),
            };
            Wrong(method, reason, file, line);
        }
    }

    // With a line of 0 it is looked for in the stack.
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

    // A function of the application has thrown. After the end this is printed, as nobody else
    // would learn of it.
    internal void Failed(string method, Exception e, string file, int line) =>
        Report(new NativaneException(method, NativaneException.Said(e), file, line, e));

    // The library tells of this in the middle of its work. Of a callback that has failed the
    // binding has told itself. A List may have too many rows once their height is known.
    internal void TurnFailed(int status, string reason)
    {
        if (status != NativeStatus.Callback)
        {
            var method = status == NativeStatus.Limit ? "List.Records" : Starter;
            Report(new NativaneException(method, reason), isComputed: true);
        }
    }

    // The interface is built. Returns what was wrong; later errors go to the handler.
    internal List<Exception> Built()
    {
        lock (waiting)
        {
            var all = errors!;
            errors = null;
            return all;
        }
    }

    internal void End()
    {
        lock (waiting)
        {
            if (Ended)
            {
                return;
            }
            Ended = true;
        }
        foreach (var error in waiting)
        {
            error.Print();
        }
        // Who keeps a signal keeps this, and need not keep what the handler has.
        onError = null;
        end.SetResult();
    }

    // The one place where all errors arrive. It never throws, as it is called where C is on
    // the stack. While something is computed the handler could set no state, so it gets the
    // error later.
    private void Report(NativaneException error, bool isComputed = false)
    {
        lock (waiting)
        {
            if (!Ended && errors is not null)
            {
                errors.Add(error);
                return;
            }
            // What the handler itself computes is printed.
            var isLater = IsElsewhere
                || (!isTelling && (isComputed || IsComputing || building > 0));
            if (!Ended && onError is not null && isLater)
            {
                waiting.Enqueue(error);
                if (waiting.Count == 1)
                {
                    Post(TellWaiting, "App.OnError", "", -1);
                }
                return;
            }
        }
        if (!Ended && !IsElsewhere)
        {
            TellWaiting();
        }
        Tell(error);
    }

    private void TellWaiting()
    {
        while (!isTelling)
        {
            NativaneException? error;
            lock (waiting)
            {
                if (!waiting.TryDequeue(out error))
                {
                    return;
                }
            }
            Tell(error);
        }
    }

    private void Tell(NativaneException error)
    {
        // What the handler does wrong does not call it again.
        if (onError is null || Ended || IsElsewhere || isTelling)
        {
            error.Print();
            return;
        }
        isTelling = true;
        try
        {
            using var around = Context.Enter();
            onError(error);
        }
        catch (Exception e)
        {
            error.Print();
            new NativaneException("App.OnError", NativaneException.Said(e), inner: e).Print();
        }
        finally
        {
            isTelling = false;
        }
    }
}
