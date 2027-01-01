using System.Collections.Concurrent;
using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
[assembly: DisableRuntimeMarshalling]
namespace Nativane;

internal static unsafe partial class Native
{
    internal const string Lib = "nativane_ffi";
    [LibraryImport(Lib)] internal static partial ulong nva_app_new(uint v, byte* id, nuint len);
    [LibraryImport(Lib)] internal static partial ulong nva_app_new_within(uint v, byte* id, nuint len);
    [LibraryImport(Lib)] internal static partial int nva_app_run(ulong app);
    [LibraryImport(Lib)] internal static partial int nva_app_start(ulong app);
    [LibraryImport(Lib)] internal static partial int nva_app_quit(ulong app);
    [LibraryImport(Lib)] internal static partial int nva_app_quit_now(ulong app);
    [LibraryImport(Lib)] internal static partial int nva_app_destroy(ulong app);
    [LibraryImport(Lib)] internal static partial int nva_app_on_error(ulong app, delegate* unmanaged<void*, int, int, void> f, void* d, delegate* unmanaged<void*, void> r);
    [LibraryImport(Lib)] internal static partial int nva_app_post(ulong app, delegate* unmanaged<void*, void> f, void* d, delegate* unmanaged<void*, void> r);
    [LibraryImport(Lib)] internal static partial int nva_callback_fail(byte* m, nuint len);
    [LibraryImport(Lib)] internal static partial byte* nva_last_error_message();
    [LibraryImport(Lib)] internal static partial int nva_node_append(ulong p, ulong c);
    [LibraryImport(Lib)] internal static partial int nva_node_focus(ulong n);
    [LibraryImport(Lib)] internal static partial int nva_node_close(ulong n);
    [LibraryImport(Lib)] internal static partial int nva_node_detach(ulong n);
    [LibraryImport(Lib)] internal static partial ulong nva_source_new(ulong app);
    [LibraryImport(Lib)] internal static partial int nva_source_changed(ulong s);
    [LibraryImport(Lib)] internal static partial ulong nva_derived_new(ulong app, ulong* s, nuint n, delegate* unmanaged<void*, int> f, void* d, delegate* unmanaged<void*, void> r);
    [LibraryImport(Lib)] internal static partial int nva_signal_refresh(ulong s);
    [LibraryImport(Lib)] internal static partial int nva_signal_release(ulong s);
    [LibraryImport(Lib)] internal static partial int nva_value_set_bool(ulong o, int v);
    [LibraryImport(Lib)] internal static partial int nva_value_set_f64(ulong o, double v);
    [LibraryImport(Lib)] internal static partial int nva_value_set_length(ulong o, double v);
    [LibraryImport(Lib)] internal static partial int nva_value_set_enum(ulong o, int v);
    [LibraryImport(Lib)] internal static partial int nva_value_set_insets(ulong o, double a, double b, double c, double d);
    [LibraryImport(Lib)] internal static partial int nva_value_set_string(ulong o, byte* v, nuint n);
    [LibraryImport(Lib)] internal static partial int nva_value_set_bytes(ulong o, void* v, nuint n);
    [LibraryImport(Lib)] internal static partial int nva_value_set_strings(ulong o, byte** v, nuint* l, nuint n);
    // Only in a library with the feature test-support.
    [LibraryImport(Lib)] internal static partial int nva_test_perform(ulong n, byte* a);
    [LibraryImport(Lib)] internal static partial byte* nva_test_describe(ulong n);
    [LibraryImport(Lib)] internal static partial byte* nva_test_property(ulong n, byte* a);
}

/// <summary>A width or height: a number of pixels, or <see cref="Auto"/>.</summary>
public readonly record struct Length(double Pixels)
{
    public static readonly Length Auto = new(-1e300);
    public static implicit operator Length(double pixels) => new(pixels);
}

public readonly record struct Insets(double Top = 0, double Right = 0, double Bottom = 0, double Left = 0)
{
    public static implicit operator Insets(double all) => new(all, all, all, all);
}

public sealed class NativaneException(string method, string reason, string file, int line, Exception? inner = null)
    : Exception($"{method}: {reason}" + (line > 0 ? $" ({Path.GetFileName(file.Replace('\\', '/'))}:{line})" : ""), inner)
{
    public string Method => method;
    public string File => file;
    public int Line => line;
}

public sealed class InterfaceException(IReadOnlyList<Exception> errors)
    : AggregateException("the interface could not be built", errors);

internal static unsafe class Text
{
    internal static readonly UTF8Encoding Strict = new(false, true);
    internal static string Read(byte* p) => Marshal.PtrToStringUTF8((nint)p) ?? "";
    internal static string LastError => Read(Native.nva_last_error_message());

    internal static int Give(string value, ulong to, delegate*<ulong, byte*, nuint, int> set)
    {
        // A text with half of a surrogate pair is an error here, and not another text.
        var bytes = Strict.GetMaxByteCount(value.Length) <= 512 ? stackalloc byte[512] : new byte[Strict.GetByteCount(value)];
        int n = Strict.GetBytes(value, bytes);
        fixed (byte* p = bytes) return set(to, p, (nuint)n);
    }

    internal static int Give(IReadOnlyList<string> values, ulong to, delegate*<ulong, byte**, nuint*, nuint, int> set)
    {
        var all = new List<byte>(); var lengths = new nuint[values.Count];
        for (int i = 0; i < values.Count; i++) { var b = Strict.GetBytes(values[i]); all.AddRange(b); lengths[i] = (nuint)b.Length; }
        all.Add(0);
        var starts = new byte*[values.Count];
        fixed (byte* p = CollectionsMarshal.AsSpan(all)) fixed (nuint* l = lengths) fixed (byte** s = starts)
        {
            byte* at = p;
            for (int i = 0; i < values.Count; i++) { s[i] = at; at += lengths[i]; }
            return set(to, s, l, (nuint)values.Count);
        }
    }
}

internal static unsafe class Pass
{
    internal static void Bool(ulong o, bool v) => Ok(Native.nva_value_set_bool(o, v ? 1 : 0));
    internal static void F64(ulong o, double v) => Ok(Native.nva_value_set_f64(o, v));
    internal static void Length(ulong o, Length v) => Ok(Native.nva_value_set_length(o, v.Pixels));
    internal static void Enum(ulong o, int v) => Ok(Native.nva_value_set_enum(o, v));
    internal static void Insets(ulong o, Insets v) => Ok(Native.nva_value_set_insets(o, v.Top, v.Right, v.Bottom, v.Left));
    internal static void String(ulong o, string v) => Ok(Text.Give(v, o, &Native.nva_value_set_string));
    internal static void Shortcut(ulong o, string v) => String(o, v);
    internal static void Strings(ulong o, IReadOnlyList<string> v) => Ok(Text.Give(v, o, &Native.nva_value_set_strings));
    internal static void Bytes(ulong o, ReadOnlyMemory<byte> v) { using var h = v.Pin(); Ok(Native.nva_value_set_bytes(o, h.Pointer, (nuint)v.Length)); }
    static void Ok(int status) { if (status != 0) throw new ArgumentException(Text.LastError); }
}

/// <summary>What the library has for a function of the application.</summary>
internal sealed class Held(Ui ui, Delegate function, string method, string file, int line)
{
    internal readonly Ui Ui = ui; internal readonly Delegate Function = function;
    internal void Failed(Exception e) => Ui.Report(new NativaneException(method, $"{e.GetType().Name}: {e.Message}", file, line, e));
    internal void Watch(Task task)
    {
        if (task.IsCompletedSuccessfully) return;
        task.ContinueWith(t => Ui.PostOrRun(() =>
        {
            try { t.GetAwaiter().GetResult(); } catch (Exception e) { Failed(e); }
        }), CancellationToken.None, TaskContinuationOptions.NotOnRanToCompletion | TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
    }
}

internal static unsafe class Callbacks
{
    internal static int Alive;   // for the trial: handles that the library holds
    internal static void* Keep(object o, GCHandleType type = GCHandleType.Normal) { Interlocked.Increment(ref Alive); return (void*)GCHandle.ToIntPtr(GCHandle.Alloc(o, type)); }
    internal static void* Hold(Ui ui, Delegate f, string method, string file, int line) => Keep(new Held(ui, f, method, file, line));
    static T To<T>(void* d) where T : class => (T)GCHandle.FromIntPtr((nint)d).Target!;

    static void Call<T>(void* d, T value)
    {
        var held = To<Held>(d);
        try
        {
            switch (held.Function) { case Action<T> f: f(value); break; case Func<T, Task> f: held.Watch(f(value)); break; }
        }
        catch (Exception e) { Fail(held, e); }
    }
    static void Fail(Held held, Exception e) { held.Failed(e); Fail(); }
    internal static void Fail() { byte b = (byte)'x'; Native.nva_callback_fail(&b, 1); }

    [UnmanagedCallersOnly] internal static void Release(void* d) { Interlocked.Decrement(ref Alive); GCHandle.FromIntPtr((nint)d).Free(); }
    [UnmanagedCallersOnly] internal static void Event(void* d, ulong n)
    {
        var held = To<Held>(d);
        try
        {
            switch (held.Function) { case Action f: f(); break; case Func<Task> f: held.Watch(f()); break; }
        }
        catch (Exception e) { Fail(held, e); }
    }
    [UnmanagedCallersOnly] internal static void Bool(void* d, ulong n, int v) => Call(d, v != 0);
    [UnmanagedCallersOnly] internal static void F64(void* d, ulong n, double v) => Call(d, v);
    [UnmanagedCallersOnly] internal static void String(void* d, ulong n, byte* v, nuint l) => Call(d, Encoding.UTF8.GetString(v, (int)l));
    [UnmanagedCallersOnly] internal static void Strings(void* d, ulong n, byte** v, nuint* l, nuint c)
    {
        var all = new string[(int)c];
        for (int i = 0; i < all.Length; i++) all[i] = Encoding.UTF8.GetString(v[i], (int)l[i]);
        Call<IReadOnlyList<string>>(d, all);
    }
    [UnmanagedCallersOnly] internal static void Task(void* d)
    {
        var t = To<Posted>(d);
        try { t.Run(); } catch (Exception e) { t.Ui.Report(e); Fail(); }
    }
    [UnmanagedCallersOnly] internal static void PostedReleased(void* d)
    {
        Interlocked.Decrement(ref Alive);
        var h = GCHandle.FromIntPtr((nint)d); var t = (Posted)h.Target!; h.Free();
        t.Dropped();
    }
    [UnmanagedCallersOnly] internal static void Error(void* d, int status, int returned)
    {
        // A returned one is reported by the method, which knows its line; a failed callback has reported itself.
        if (returned == 0 && status != -16) To<Ui>(d).Report(new NativaneException("App.Run", Text.LastError, "", 0));
    }
    [UnmanagedCallersOnly] internal static int Recompute(void* d) => GCHandle.FromIntPtr((nint)d).Target is Computed c && c.Run() ? 1 : 0;
    [UnmanagedCallersOnly] internal static void Value(void* d, ulong o)
    {
        var b = To<Binding>(d);
        try { b.Give(o); } catch (Exception e) { b.Ui.Report(new NativaneException(b.Method, e.Message, b.File, b.Line)); Fail(); }
    }
}

internal sealed class Posted(Ui ui, SendOrPostCallback f, object? state, bool isRest)
{
    internal Ui Ui = ui; int ran;
    internal void Run() { if (Interlocked.Exchange(ref ran, 1) == 0) f(state); }
    internal void Dropped() { if (isRest && Volatile.Read(ref ran) == 0) Ui.AfterEnd(f, state); }
}

internal abstract class Binding { internal Ui Ui = null!; internal string Method = "", File = ""; internal int Line; internal abstract void Give(ulong o); }
internal sealed class Binding<T>(Cell<T> cell, Action<ulong, T> pass) : Binding { internal override void Give(ulong o) { if (cell.Has) pass(o, cell.Value); } }

internal abstract class Cell { internal Computed? Source; }
internal sealed class Cell<T> : Cell { internal T Value = default!; internal bool Has; }

internal abstract class Computed { internal abstract bool Run(); }
internal sealed class Computed<U>(Ui ui, Func<U> f, Cell<U> cell, ulong[] inputs, string method, string file, int line) : Computed
{
    internal Exception? First; bool first = true;
    // The cell is held weakly by nothing: it holds this, and this holds it, which the collector sees.
    internal override bool Run()
    {
        var before = ui.Inputs; ui.Inputs = (inputs, method, file, line);
        try
        {
            var v = f(); first = false;
            if (cell.Has && Same.Is(cell.Value, v)) return false;
            cell.Value = v; cell.Has = true; return true;
        }
        catch (Exception e)
        {
            if (first) First = e; else ui.Report(new NativaneException(method, $"{e.GetType().Name}: {e.Message}", file, line, e));
            Callbacks.Fail(); return false;
        }
        finally { ui.Inputs = before; }
    }
}

internal static class Same
{
    // The same object may have been changed in place, so it counts as a change.
    internal static bool Is<T>(T a, T b) =>
        (typeof(T).IsValueType || a is null || a is string || !ReferenceEquals(a, b)) && EqualityComparer<T>.Default.Equals(a, b);
}

/// <summary>A value that changes over time.</summary>
public unsafe class Signal<T>
{
    internal readonly Ui Ui; internal readonly ulong Handle; internal readonly Cell<T> Cell;
    internal Signal(Ui ui, ulong handle, Cell<T> cell) { Ui = ui; Handle = handle; Cell = cell; if (handle == 0) GC.SuppressFinalize(this); }
    ~Signal() => Ui.ReleaseLater(Handle);

    public T Value { get { Ui.Reads(Handle); if (!Ui.Elsewhere) Native.nva_signal_refresh(Handle); return Cell.Value; } }
    public Signal<U> Map<U>(Func<T, U> compute, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    { var a = Cell; return Ui.Derive(() => compute(a.Value), [Handle], [a], "Signal.Map", file, line); }
    public Signal<U> Combine<B, U>(Signal<B> other, Func<T, B, U> compute, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    { var a = Cell; var b = other.Cell; return Ui.Derive(() => compute(a.Value, b.Value), [Handle, other.Handle], [a, b], "Signal.Combine", file, line); }
    [Obsolete("a function that computes a signal cannot be async: load in a handler, and set a state", true)]
    public Signal<U> Map<U>(Func<T, Task<U>> compute) => throw new NotSupportedException();
    [Obsolete("a function that computes a signal cannot be async: load in a handler, and set a state", true)]
    public Signal<Task> Map(Func<T, Task> compute) => throw new NotSupportedException();
    [Obsolete("a function that computes a signal cannot be async: load in a handler, and set a state", true)]
    public Signal<U> Combine<B, U>(Signal<B> other, Func<T, B, Task<U>> compute) => throw new NotSupportedException();
    [Obsolete("a function that computes a signal cannot be async: load in a handler, and set a state", true)]
    public Signal<Task> Combine<B>(Signal<B> other, Func<T, B, Task> compute) => throw new NotSupportedException();
    public override string ToString() => $"<{GetType().Name.Split('`')[0]} {Cell.Value}>";
}

public sealed unsafe class State<T> : Signal<T>
{
    internal State(Ui ui, ulong handle, T value) : base(ui, handle, new Cell<T> { Value = value, Has = true }) { }
    public new T Value { get => base.Value; set { var at = Ui.Elsewhere ? Ui.Caller() : ("", 0); Set(value, at.Item1, at.Item2); } }
    [OverloadResolutionPriority(1)]
    public void Set(T value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        if (Ui.Ended) return;
        if (Ui.Elsewhere) { Ui.Report(new NativaneException("State.Set", "this is another thread than that of the application: use Ui.Post", file, line)); return; }
        if (Same.Is(Cell.Value, value)) return;
        var status = Native.nva_source_changed(Handle);
        if (status == 0) Cell.Value = value; else Ui.Check(status, "State.Set", file, line);
    }
    // For `OnChange(name.Set)`: a method with optional parameters is no Action<T>.
    public void Set(T value)
    {
        if (Same.Is(Cell.Value, value) && !Ui.Elsewhere) return; var at = Ui.Elsewhere ? Ui.Caller() : ("", 0); Set(value, at.Item1, at.Item2);
    }
    public void Update(Func<T, T> change, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) => Set(change(Cell.Value), file, line);
}

public abstract unsafe class Node
{
    internal readonly Ui Ui; internal readonly ulong Handle;
    private protected Node(Ui ui, ulong handle) { Ui = ui; Handle = handle; }
    internal void Check(int status, string method, string file, int line) => Ui.Check(status, method, file, line);
    private protected void Append(Node child, string method, string file, int line) => Check(Native.nva_node_append(Handle, child.Handle), method, file, line);
    private protected void Set(delegate*<ulong, int, int> f, int v, string m, string file, int line) => Check(f(Handle, v), m, file, line);
    private protected void Set(delegate*<ulong, int, int> f, bool v, string m, string file, int line) => Check(f(Handle, v ? 1 : 0), m, file, line);
    private protected void Set(delegate*<ulong, double, int> f, double v, string m, string file, int line) => Check(f(Handle, v), m, file, line);
    private protected void Set(delegate*<ulong, double, int> f, Length v, string m, string file, int line) => Check(f(Handle, v.Pixels), m, file, line);
    private protected void Set(delegate*<ulong, double, double, double, double, int> f, Insets v, string m, string file, int line) => Check(f(Handle, v.Top, v.Right, v.Bottom, v.Left), m, file, line);
    private protected void Set(delegate*<ulong, byte*, nuint, int> f, string v, string m, string file, int line)
    {
        if (v is null) { Ui.Report(new NativaneException(m, "takes a text, not null", file, line)); return; }
        try { Check(Text.Give(v, Handle, f), m, file, line); }
        catch (EncoderFallbackException) { Ui.Report(new NativaneException(m, "the text has half of a surrogate pair", file, line)); }
    }
    private protected void Set(delegate*<ulong, byte**, nuint*, nuint, int> f, IReadOnlyList<string> v, string m, string file, int line) => Check(Text.Give(v, Handle, f), m, file, line);
    private protected void Set(delegate*<ulong, void*, nuint, int> f, ReadOnlyMemory<byte> v, string m, string file, int line) { using var h = v.Pin(); Check(f(Handle, h.Pointer, (nuint)v.Length), m, file, line); }
    private protected void Bind<T>(delegate*<ulong, ulong*, nuint, delegate* unmanaged<void*, ulong, void>, void*, delegate* unmanaged<void*, void>, int> f, Signal<T> s, Action<ulong, T> pass, string m, string file, int line)
    {
        ulong h = s.Handle;
        Check(f(Handle, &h, 1, &Callbacks.Value, Callbacks.Keep(new Binding<T>(s.Cell, pass) { Ui = Ui, Method = m, File = file, Line = line }), &Callbacks.Release), m, file, line);
    }
    public ulong NodeHandle => Handle;
    public string Describe() => Text.Read(Native.nva_test_describe(Handle));
    public string Property(string name) { fixed (byte* p = Encoding.UTF8.GetBytes(name + "\0")) return Text.Read(Native.nva_test_property(Handle, p)); }
    public void Perform(string action) { fixed (byte* p = Encoding.UTF8.GetBytes(action + "\0")) if (Native.nva_test_perform(Handle, p) != 0) throw new Exception(action + ": " + Text.LastError); }
    public static int HandlesAlive => Callbacks.Alive;
}

public sealed class Context(Ui ui) : SynchronizationContext
{
    public override void Post(SendOrPostCallback d, object? state) => ui.Post(d, state, true);
    public override void Send(SendOrPostCallback d, object? state)
    {
        if (!ui.Elsewhere) { d(state); return; }
        using var done = new ManualResetEventSlim(); Exception? failed = null;
        ui.Post(s => { try { d(s); } catch (Exception e) { failed = e; } done.Set(); }, state);
        done.Wait();
        if (failed is not null) throw new System.Reflection.TargetInvocationException(failed);
    }
    public override SynchronizationContext CreateCopy() => this;
}

public sealed unsafe partial class Ui
{
    internal ulong App; readonly int thread = Environment.CurrentManagedThreadId;
    internal readonly List<Exception> Errors = []; internal bool Built; internal volatile bool Ended;
    internal Action<Exception>? OnError; internal (ulong[], string, string, int)? Inputs;
    readonly ConcurrentQueue<ulong> garbage = new(); int collecting;
    internal static readonly string[] NoFrames = [];
    public SynchronizationContext Context { get; }
    internal Ui() => Context = new Context(this);
    internal bool Elsewhere => Environment.CurrentManagedThreadId != thread;

    public State<T> State<T>(T value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) => new(this, Made(Native.nva_source_new(App), "Ui.State", file, line), value);
    public void Quit() => Native.nva_app_quit(App);
    public bool Post(Func<Task> f) => Post(static s => { var h = (Held)s!; h.Watch(((Func<Task>)h.Function)()); }, new Held(this, f, "Ui.Post", "", 0));
    public bool Post(Action f) => Post(static s => ((Action)s!)(), f);
    internal bool Post(SendOrPostCallback f, object? state, bool isRest = false) => Native.nva_app_post(App, &Callbacks.Task, Callbacks.Keep(new Posted(this, f, state, isRest)), &Callbacks.PostedReleased) == 0;
    internal void PostOrRun(Action f) { if (!Elsewhere || Ended || !Post(f)) f(); }

    // What an `await` goes on with after the end runs in the pool, one after the other, so that `finally` runs.
    static readonly TaskScheduler late = new ConcurrentExclusiveSchedulerPair().ExclusiveScheduler;
    internal static int Late;
    internal void AfterEnd(SendOrPostCallback f, object? state) { Interlocked.Increment(ref Late); new Task(() => { try { f(state); } catch { } }).Start(late); }

    internal void ReleaseLater(ulong handle)
    {
        if (Ended) return;
        garbage.Enqueue(handle);
        if (Interlocked.Exchange(ref collecting, 1) == 0)
            Post(static s => { var ui = (Ui)s!; Volatile.Write(ref ui.collecting, 0); while (ui.garbage.TryDequeue(out var h)) { Native.nva_signal_release(h); ui.Collected++; } }, this);
    }
    public int Collected;

    internal void Reads(ulong handle)
    {
        if (Inputs is { } i && !i.Item1.Contains(handle)) Report(new NativaneException(i.Item2, "this signal is read but is no input: name it with Combine", i.Item3, i.Item4));
    }

    internal Signal<U> Derive<U>(Func<U> f, ulong[] inputs, Cell[] keep, string method, string file, int line)
    {
        var cell = new Cell<U>(); var c = new Computed<U>(this, f, cell, inputs, method, file, line);
        cell.Source = c;
        // Weak: functions that are made in one place share their variables in C#, so the function may hold the signal.
        fixed (ulong* p = inputs)
        {
            var h = Native.nva_derived_new(App, p, (nuint)inputs.Length, &Callbacks.Recompute, Callbacks.Keep(c, Strong ? GCHandleType.Normal : GCHandleType.Weak), &Callbacks.Release);
            if (c.First is { } e) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(e);
            return new Signal<U>(this, Made(h, method, file, line), cell);
        }
    }
    public static bool Strong;

    internal void Report(Exception e)
    {
        if (!Built) { Errors.Add(e); return; }
        if (Ended) Console.Error.WriteLine($"nativane: {e.Message}");
        else if (OnError is { } f && !Elsewhere) f(e);
        else if (OnError is not null && Post(() => OnError(e))) { }
        else Console.Error.WriteLine($"nativane: {e.Message}");
    }
    internal void Check(int status, string method, string file, int line)
    {
        if (status == 0 || Ended) return;
        var (f, l) = line > 0 ? (file, line) : Caller();
        Report(new NativaneException(method, status == -4 ? "this is another thread than that of the application: use Ui.Post" : Text.LastError, f, l));
    }
    internal ulong Made(ulong handle, string method, string file, int line) { if (handle == 0) Check(-1, method, file, line); return handle; }

    /// The line of the application, for calls that have none: F#, `params`, and a method that is given as a handler.
    internal static (string, int) Caller()
    {
        foreach (var f in new StackTrace(1, true).GetFrames())
            if (f.GetFileLineNumber() is > 0 and var l && f.GetFileName() is { } name && !name.Contains("Nativane/Core.cs") && !name.Contains("Nativane/Generated.cs") && !name.Contains("Nativane\\")) return (name, l);
        return ("", 0);
    }
}

public sealed unsafe class App(string id)
{
    Action<Exception>? onError;
    public App OnError(Action<Exception> handler) { onError = handler; return this; }

    Ui Build(Action<Ui> build, bool within)
    {
        var ui = new Ui { OnError = onError };
        fixed (byte* p = Encoding.UTF8.GetBytes(id + "\0"))
            ui.App = within ? Native.nva_app_new_within(8, p, (nuint)id.Length) : Native.nva_app_new(8, p, (nuint)id.Length);
        if (ui.App == 0) throw new InvalidOperationException(Text.LastError);
        Native.nva_app_on_error(ui.App, &Callbacks.Error, Callbacks.Keep(ui), &Callbacks.Release);
        try { build(ui); } catch { ui.Ended = true; Native.nva_app_destroy(ui.App); throw; }
        ui.Built = true;
        if (ui.Errors.Count > 0) { ui.Ended = true; Native.nva_app_destroy(ui.App); throw new InterfaceException(ui.Errors); }
        return ui;
    }

    public void Run(Action<Ui> build)
    {
        var before = SynchronizationContext.Current; Ui? ui = null;
        try
        {
            ui = Build(u => { SynchronizationContext.SetSynchronizationContext(u.Context); build(u); }, false);
            var status = Native.nva_app_run(ui.App); ui.Ended = true;
            if (status != 0) throw new InvalidOperationException(Text.LastError);
        }
        finally { SynchronizationContext.SetSynchronizationContext(before); }
    }
    [Obsolete("the function that builds the interface cannot be async: load in a handler, or before Run", true)]
    public void Run(Func<Ui, Task> build) => throw new NotSupportedException();

    public Running Start(Action<Ui> build)
    {
        var ui = Build(build, true);
        if (Native.nva_app_start(ui.App) != 0) { ui.Ended = true; throw new InvalidOperationException(Text.LastError); }
        return new Running(ui);
    }
}

public sealed class Running(Ui ui) { public Ui Ui => ui; public void Quit() => Native.nva_app_quit_now(ui.App); }
