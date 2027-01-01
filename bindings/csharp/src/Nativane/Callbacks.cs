using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;

namespace Nativane;

// The functions that the library calls. The user data of each is a GCHandle of what it
// is for, which `Release` frees. No exception may leave one, as it would end the process.
internal static unsafe partial class Callbacks
{
    // The innermost function of the application that is called on this thread.
    [ThreadStatic]
    internal static Given? Running;

    // The handle for the library, which runs the release function with it exactly once,
    // also if the call that gets it fails.
    internal static void* Keep(object target, GCHandleType type = GCHandleType.Normal) =>
        (void*)GCHandle.ToIntPtr(GCHandle.Alloc(target, type));

    private static object? Target(void* data) => GCHandle.FromIntPtr((nint)data).Target;

    private static void Run<T>(void* data, Action<T> call)
        where T : Given =>
        Run((T)Target(data)!, call);

    internal static void Run<T>(T given, Action<T> call)
        where T : Given
    {
        var before = Running;
        Running = given;
        try
        {
            using var around = given.Ui.Context.Enter();
            call(given);
        }
        catch (Exception e)
        {
            given.Failed(e);
        }
        finally
        {
            Running = before;
        }
    }

    [UnmanagedCallersOnly]
    internal static void Release(void* data) => GCHandle.FromIntPtr((nint)data).Free();

    // That of the handler for errors of `App.Start`, the last one that the library releases. So
    // this is the end.
    [UnmanagedCallersOnly]
    internal static void ReleaseStarted(void* data)
    {
        var ui = (Ui)Target(data)!;
        GCHandle.FromIntPtr((nint)data).Free();
        ui.End();
    }

    [UnmanagedCallersOnly]
    internal static void Event(void* data, ulong node) => Run<Held>(data, held => held.Call());

    [UnmanagedCallersOnly]
    internal static void BoolEvent(void* data, ulong node, int value) =>
        Run<Held>(data, held => held.Call(value != 0));

    [UnmanagedCallersOnly]
    internal static void NumberEvent(void* data, ulong node, double value) =>
        Run<Held>(data, held => held.Call(value));

    [UnmanagedCallersOnly]
    internal static void TextEvent(void* data, ulong node, byte* value, nuint length) =>
        Run<Held>(data, held => held.Call(Utf8.Decode(value, length)));

    [UnmanagedCallersOnly]
    internal static void TextsEvent(void* data, ulong node, byte** texts, nuint* lengths, nuint count) =>
        Run<Held>(data, held =>
        {
            var all = new string[checked((int)count)];
            for (var i = 0; i < all.Length; i++)
            {
                all[i] = Utf8.Decode(texts[i], lengths[i]);
            }
            held.Call<IReadOnlyList<string>>(all);
        });

    [UnmanagedCallersOnly]
    internal static void Pasted(void* data, byte* value, nuint length) =>
        Run<Held>(data, held => held.Call(Utf8.Decode(value, length)));

    [UnmanagedCallersOnly]
    internal static void Posted(void* data) => Run<Held>(data, held => held.Call());

    [UnmanagedCallersOnly]
    internal static void Continued(void* data) => Run<Rest>(data, rest => rest.Call());

    [UnmanagedCallersOnly]
    internal static void ReleaseRest(void* data)
    {
        var rest = (Rest)Target(data)!;
        GCHandle.FromIntPtr((nint)data).Free();
        rest.Released();
    }

    [UnmanagedCallersOnly]
    internal static void Value(void* data, ulong to) =>
        Run<Binding>(data, binding => binding.Give(to));

    [UnmanagedCallersOnly]
    internal static void Parts(void* data, ulong to) =>
        Run<PartTeller>(data, teller => teller.Tell(to));

    // The handle is weak: nothing reads what has been collected.
    [UnmanagedCallersOnly]
    internal static int Recompute(void* data)
    {
        if (Target(data) is not Computed computed)
        {
            return 0;
        }
        using var around = computed.Ui.Context.Enter();
        return computed.Run() ? 1 : 0;
    }

    [UnmanagedCallersOnly]
    internal static void Error(void* data, int status, int isReturned)
    {
        // A returned one is reported by the method, which knows its line.
        if (isReturned == 0)
        {
            ((Ui)Target(data)!).TurnFailed(status, Utf8.LastError());
        }
    }
}

// Something of the application that the library has, and the call that was given it, for
// its errors.
internal abstract class Given
{
    private readonly Ui ui;
    private readonly string method;

    protected Given(Ui ui, string method, string file, int line)
    {
        this.ui = ui;
        this.method = method;
        // Later the stack is another one.
        (File, Line) = line == 0 ? NativaneException.Caller() : (file, line);
    }

    internal string File { get; }

    internal int Line { get; }

    internal Ui Ui => ui;

    internal void Failed(Exception e)
    {
        if (e is Refused)
        {
            ui.Wrong(method, e.Message, File, Line);
        }
        else
        {
            ui.Failed(method, e, File, Line);
        }
    }

    protected void Check(int status) => ui.Check(status, method, File, Line);
}

// A handler or a posted function.
internal class Held(Ui ui, Delegate function, string method, string file, int line)
    : Given(ui, method, file, line)
{
    internal virtual void Call()
    {
        if (function is Func<Task> start)
        {
            _ = Watch(start());
        }
        else
        {
            ((Action)function)();
        }
    }

    internal void Call<T>(T value)
    {
        if (function is Func<T, Task> start)
        {
            _ = Watch(start(value));
        }
        else
        {
            ((Action<T>)function)(value);
        }
    }

    // Tells of the exception of an `async` function, also that of a task that was cancelled: a
    // download whose time is over is. It goes on where the handlers run.
    private async Task Watch(Task? task)
    {
        try
        {
            await (task
                ?? throw new Refused("the function has returned null in place of a Task"));
        }
        catch (Exception e)
        {
            Failed(e);
        }
    }
}

// What follows an `await`. Unlike a posted function it also runs if the application ends first,
// as it may have a file to close. .NET does not say whose it is, and only the exception of an
// `async void` method arrives here.
internal sealed class Rest(Ui ui, Action function) : Given(ui, ui.Starter, "", -1)
{
    private readonly Ui ui = ui;
    private bool hasBegun;

    internal void Call()
    {
        hasBegun = true;
        function();
    }

    // The library is done with it.
    internal void Released()
    {
        if (!hasBegun)
        {
            ui.RunAfterEnd(this);
        }
    }

    internal void CallAfterEnd()
    {
        // What it awaits comes back to the others. The pool forgets this by itself.
        SynchronizationContext.SetSynchronizationContext(ui.Context);
        try
        {
            Call();
        }
        catch (Exception e)
        {
            Failed(e);
        }
    }
}

// A property that follows a signal.
internal abstract class Binding(Ui ui, string method, string file, int line)
    : Given(ui, method, file, line)
{
    internal abstract void Give(ulong to);
}

// It holds the value and not the signal, whose finalizer has to run.
internal sealed unsafe class Binding<T>(
    Ui ui, Cell<T> cell, delegate*<ulong, T, int> pass, string method, string file, int line)
    : Binding(ui, method, file, line)
{
    private readonly delegate*<ulong, T, int> pass = pass;

    // Without a value the property stays as it is.
    internal override void Give(ulong to)
    {
        if (cell.Has)
        {
            Check(pass(to, cell.Value));
        }
    }
}
