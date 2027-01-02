// What the tests need of AppKit, called with the runtime of Objective-C: a program with a loop of its
// own, and views.
using System;
using System.Globalization;
using System.Runtime.InteropServices;
using static ObjC;

namespace Nativane.Tests;

internal static unsafe partial class AppKitProgram
{
    private const string LibSystem = "/usr/lib/libSystem.B.dylib";

    internal static void Begin()
    {
        using var pool = new Pool();
        var application = Application();
        // NSApplicationActivationPolicyAccessory: it leaves the screen to whoever works at the Mac.
        _ = Send(application, "setActivationPolicy:", 1);
        _ = Send(application, "finishLaunching");
    }

    internal static void Pass()
    {
        using var pool = new Pool();
        var date = Send(Class("NSDate"), "dateWithTimeIntervalSinceNow:", 0.01);
        var found = NextEvent(Application(), date);
        if (found != 0)
        {
            _ = Send(Application(), "sendEvent:", found);
        }
    }

    // The main queue, which the loop empties.
    internal static void Later(Action run) => dispatch_async_f(
        NativeLibrary.GetExport(NativeLibrary.Load(LibSystem), "_dispatch_main_q"),
        GCHandle.ToIntPtr(GCHandle.Alloc(run)), &Once);

    internal static nint Open()
    {
        using var pool = new Pool();
        // With a title.
        var window = NewWindow(new(0, 0, 300, 200), 1);
        _ = Send(window, "orderBack:", 0);
        return window;
    }

    internal static void Put(nint window, nint view)
    {
        using var pool = new Pool();
        Send(view, "setFrame:", new Rectangle(0, 0, 300, 200));
        _ = Send(Send(window, "contentView"), "addSubview:", view);
    }

    internal static void Close(nint window)
    {
        using var pool = new Pool();
        _ = Send(window, "close");
        _ = Send(window, "release");
    }

    internal static void Release(nint thing) => _ = Send(thing, "release");

    internal static nint References(nint thing) => Send(thing, "retainCount");

    internal static bool IsShown(nint view) => Send(view, "window") != 0;

    internal static bool HasParent(nint view) => Send(view, "superview") != 0;

    internal static void Resize(nint window, double width, double height) =>
        SendSize(window, Selector("setContentSize:"), new Size(width, height));

    internal static (double Width, double Height) SizeOf(nint view, string of)
    {
        using var pool = new Pool();
        // As a text, as what returns a structure is called in another way on each processor:
        // `NSRect: {{0, 0}, {560, 320}}`, or only the last part.
        var frame = Send(view, "valueForKey:", Text(of));
        var text = Marshal.PtrToStringUTF8(Send(Send(frame, "description"), "UTF8String"))!;
        var size = text[(text.LastIndexOf('{') + 1)..].TrimEnd('}').Split(',');
        return (double.Parse(size[0], CultureInfo.InvariantCulture),
            double.Parse(size[1], CultureInfo.InvariantCulture));
    }

    private readonly record struct Size(double Width, double Height);

    [LibraryImport("/usr/lib/libobjc.A.dylib", EntryPoint = "objc_msgSend")]
    private static partial void SendSize(nint to, nint selector, Size value);

    private static nint Application() => Send(Class("NSApplication"), "sharedApplication");

    [UnmanagedCallersOnly]
    private static void Once(nint data)
    {
        var handle = GCHandle.FromIntPtr(data);
        ((Action)handle.Target!)();
        handle.Free();
    }

    [LibraryImport(LibSystem)]
    private static partial void dispatch_async_f(
        nint queue, nint data, delegate* unmanaged<nint, void> function);
}
