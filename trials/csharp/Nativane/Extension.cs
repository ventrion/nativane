using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
namespace Nativane.Extensions;

/// <summary>What a generated handle of an extension is made of. Trial: three of the functions.</summary>
public abstract unsafe class Extension<TSelf> : Node, IItem where TSelf : Extension<TSelf>
{
    readonly nint instance;
    protected Extension(Ui ui, delegate*<nint> make, delegate*<nint, void> free, string file, int line) : base(ui, ui.Made(Native.nva_native_host_new(ui.App), typeof(TSelf).Name + ".new", file, line))
    {
        instance = make();
        // The release function of a callback of the node tells of its end.
        Native.nva_native_host_on_set_value(Handle, &ExtensionEnd.Ignored, Callbacks.Keep(new ExtensionEnd.End(() => free(instance))), &ExtensionEnd.Ended);
    }
    protected nint Instance => instance;

    protected TSelf Given(int status, string method, string file, int line) { if (status < 0) Ui.Report(new NativaneException($"{typeof(TSelf).Name}.{method}", $"refused ({status})", file, line)); return (TSelf)this; }
    protected TSelf Follow<T>(Signal<T> signal, Func<T, int> set, string method, string file, int line) { Given(set(signal.Value), method, file, line); return (TSelf)this; }
    protected void* Hold(Delegate handler, string method, string file, int line) => Callbacks.Hold(Ui, handler, $"{typeof(TSelf).Name}.{method}", file, line);
    protected static void Tell<T>(void* data, T value) { var held = (Held)GCHandle.FromIntPtr((nint)data).Target!; held.Ui.Post(() => { try { ((Action<T>)held.Function)(value); } catch (Exception e) { held.Failed(e); } }); }
    public TSelf Id(string value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) { Set(&Native.nva_native_host_set_id, value, $"{typeof(TSelf).Name}.Id", file, line); return (TSelf)this; }
    public TSelf Grow(double value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) { Set(&Native.nva_native_host_set_grow, value, $"{typeof(TSelf).Name}.Grow", file, line); return (TSelf)this; }
}

// A method that C calls cannot be in a generic type.
static unsafe class ExtensionEnd
{
    internal sealed class End(Action free) { internal void Run() => free(); }
    [UnmanagedCallersOnly] internal static void Ignored(void* d, ulong n, byte* v, nuint l) { }
    [UnmanagedCallersOnly] internal static void Ended(void* d) { var h = GCHandle.FromIntPtr((nint)d); ((End)h.Target!).Run(); h.Free(); Interlocked.Decrement(ref Callbacks.Alive); }

}
