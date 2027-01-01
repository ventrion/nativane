using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

namespace Nativane;

// The functions that the library calls. The user data of each is a GCHandle of what it
// is for, which `Release` frees. No exception may leave one, as it would end the process.
internal static unsafe class Callbacks
{
    // The handle for the library, which runs the release function with it exactly once,
    // also if the call that gets it fails.
    internal static void* Keep(object target, GCHandleType type = GCHandleType.Normal) =>
        (void*)GCHandle.ToIntPtr(GCHandle.Alloc(target, type));

    private static object? Target(void* data) => GCHandle.FromIntPtr((nint)data).Target;

    [UnmanagedCallersOnly]
    internal static void Release(void* data) => GCHandle.FromIntPtr((nint)data).Free();

    [UnmanagedCallersOnly]
    internal static void Event(void* data, ulong node)
    {
        var held = (Held)Target(data)!;
        try
        {
            switch (held.Function)
            {
                case Action run:
                    run();
                    break;
                case Func<Task> start:
                    held.Watch(start());
                    break;
            }
        }
        catch (Exception e)
        {
            held.Failed(e);
        }
    }

    [UnmanagedCallersOnly]
    internal static void BoolEvent(void* data, ulong node, int value) =>
        Call((Held)Target(data)!, value != 0);

    [UnmanagedCallersOnly]
    internal static void NumberEvent(void* data, ulong node, double value) =>
        Call((Held)Target(data)!, value);

    [UnmanagedCallersOnly]
    internal static void TextEvent(void* data, ulong node, byte* value, nuint length)
    {
        var held = (Held)Target(data)!;
        try
        {
            Call(held, Utf8.Decode(value, length));
        }
        catch (Exception e)
        {
            held.Failed(e);
        }
    }

    [UnmanagedCallersOnly]
    internal static void TextsEvent(void* data, ulong node, byte** texts, nuint* lengths, nuint count)
    {
        var held = (Held)Target(data)!;
        try
        {
            var all = new string[checked((int)count)];
            for (var i = 0; i < all.Length; i++)
            {
                all[i] = Utf8.Decode(texts[i], lengths[i]);
            }
            Call<IReadOnlyList<string>>(held, all);
        }
        catch (Exception e)
        {
            held.Failed(e);
        }
    }

    private static void Call<T>(Held held, T value)
    {
        try
        {
            switch (held.Function)
            {
                case Action<T> run:
                    run(value);
                    break;
                case Func<T, Task> start:
                    held.Watch(start(value));
                    break;
            }
        }
        catch (Exception e)
        {
            held.Failed(e);
        }
    }

    [UnmanagedCallersOnly]
    internal static void Posted(void* data)
    {
        var held = (Held)Target(data)!;
        try
        {
            ((Action)held.Function)();
        }
        catch (Exception e)
        {
            held.Failed(e);
        }
    }

    [UnmanagedCallersOnly]
    internal static int Recompute(void* data)
    {
        // The handle is weak: nothing reads what has been collected.
        if (Target(data) is not Computed computed)
        {
            return 0;
        }
        try
        {
            return computed.Run() ? 1 : 0;
        }
        catch (Exception e)
        {
            computed.Failed(e);
            return 0;
        }
    }

    [UnmanagedCallersOnly]
    internal static void Value(void* data, ulong to)
    {
        var binding = (Binding)Target(data)!;
        try
        {
            binding.Give(to);
        }
        catch (Exception e)
        {
            binding.Failed(e);
        }
    }

    [UnmanagedCallersOnly]
    internal static void Error(void* data, int status, int isReturned)
    {
        // A returned one is reported by the method, which knows its line, and a callback
        // that has failed has reported itself.
        if (isReturned == 0 && status != NativeStatus.Callback)
        {
            ((Ui)Target(data)!).Wrong("App.Run", Utf8.LastError(), "", -1);
        }
    }

    // Tells the library that the running callback has failed.
    internal static void Fail()
    {
        var message = (byte)'!';
        Native.nva_callback_fail(&message, 1);
    }
}

// The statuses of the library that the binding tells apart.
internal static class NativeStatus
{
    internal const int Thread = -4;
    internal const int Turn = -15;
    internal const int Callback = -16;
}

// A function of the application that the library has, with what an error of it names.
internal sealed class Held(Ui ui, Delegate function, string method, string file, int line)
{
    internal Delegate Function => function;

    internal void Failed(Exception e)
    {
        ui.Failed(method, e, file, line);
        Callbacks.Fail();
    }

    // The exception of an `async` function, also that of a task that was cancelled.
    internal void Watch(Task task)
    {
        if (!task.IsCompletedSuccessfully)
        {
            _ = Await(task);
        }
    }

    private async Task Await(Task task)
    {
        try
        {
            await task.ConfigureAwait(false);
        }
        catch (Exception e)
        {
            // Back to the thread of the application, which may have ended.
            if (!ui.Post(() => ui.Failed(method, e, file, line), method, file, line))
            {
                Console.Error.WriteLine($"nativane: {method}: {e.Message}");
            }
        }
    }
}

// A property that follows a signal.
internal abstract class Binding(Ui ui, string method, string file, int line)
{
    internal abstract void Give(ulong to);

    internal void Failed(Exception e)
    {
        ui.Failed(method, e, file, line);
        Callbacks.Fail();
    }

    protected void Check(int status) => ui.Check(status, method, file, line);
}

// It holds the value and not the signal, whose finalizer has to run.
internal sealed unsafe class Binding<T>(
    Ui ui, Cell<T> cell, delegate*<ulong, T, int> pass, string method, string file, int line)
    : Binding(ui, method, file, line)
{
    private readonly delegate*<ulong, T, int> pass = pass;

    internal override void Give(ulong to)
    {
        if (cell.Has)
        {
            Check(pass(to, cell.Value));
        }
    }
}
