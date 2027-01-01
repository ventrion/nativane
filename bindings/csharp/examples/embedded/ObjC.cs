// The runtime of Objective-C, by which a program in C# reaches AppKit without a package. Those who
// have the libraries of .NET for macOS use the classes of these.
using System;
using System.Runtime.InteropServices;

internal static unsafe partial class ObjC
{
    private const string Library = "/usr/lib/libobjc.A.dylib";

    // What AppKit puts into it goes with it.
    internal readonly ref struct Pool : IDisposable
    {
        private readonly nint pool = objc_autoreleasePoolPush();

        public Pool()
        {
        }

        public void Dispose() => objc_autoreleasePoolPop(pool);
    }

    internal readonly record struct Rectangle(double X, double Y, double Width, double Height);

    // A new object, which the caller owns.
    internal static nint New(string name) => Send(Class(name), "new");

    internal static nint Text(string text)
    {
        var address = Marshal.StringToCoTaskMemUTF8(text);
        var made = Send(Class("NSString"), "stringWithUTF8String:", address);
        Marshal.FreeCoTaskMem(address);
        return made;
    }

    // Makes a class with methods that take one object.
    internal static nint NewClass(
        string name, params (string Selector, nint Function, string Types)[] methods)
    {
        var made = objc_allocateClassPair(Class("NSObject"), name, 0);
        foreach (var (selector, function, types) in methods)
        {
            _ = class_addMethod(made, Selector(selector), function, types);
        }
        objc_registerClassPair(made);
        return made;
    }

    // These call a method with exactly its types. A BOOL is passed like an int.
    internal static nint Send(nint to, string selector) => Send(to, Selector(selector));

    internal static nint Send(nint to, string selector, nint value) =>
        Send(to, Selector(selector), value);

    internal static nint Send(nint to, string selector, double value) =>
        Send(to, Selector(selector), value);

    internal static void Send(nint to, string selector, Rectangle value) =>
        Send(to, Selector(selector), value);

    internal static nint Send(nint to, string selector, nint first, nint second, nint third) =>
        Send(to, Selector(selector), first, second, third);

    // `initWithContentRect:styleMask:backing:defer:` of NSWindow.
    internal static nint NewWindow(Rectangle content, nuint style)
    {
        const nuint buffered = 2;
        var selector = Selector("initWithContentRect:styleMask:backing:defer:");
        var window = Send(Send(Class("NSWindow"), "alloc"), selector, content, style, buffered, 0);
        // It ends when it is released, and not when it is closed.
        _ = Send(window, "setReleasedWhenClosed:", 0);
        return window;
    }

    // `nextEventMatchingMask:untilDate:inMode:dequeue:` of NSApplication, for any event.
    internal static nint NextEvent(nint application, nint date) => Send(
        application, Selector("nextEventMatchingMask:untilDate:inMode:dequeue:"),
        ulong.MaxValue, date, Text("kCFRunLoopDefaultMode"), 1);

    [LibraryImport(Library, EntryPoint = "objc_getClass", StringMarshalling = StringMarshalling.Utf8)]
    internal static partial nint Class(string name);

    [LibraryImport(
        Library, EntryPoint = "sel_registerName", StringMarshalling = StringMarshalling.Utf8)]
    internal static partial nint Selector(string name);

    [LibraryImport(Library)]
    private static partial nint objc_autoreleasePoolPush();

    [LibraryImport(Library)]
    private static partial void objc_autoreleasePoolPop(nint pool);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint objc_allocateClassPair(nint parent, string name, nuint more);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    private static partial byte class_addMethod(
        nint of, nint selector, nint function, string types);

    [LibraryImport(Library)]
    private static partial void objc_registerClassPair(nint made);

    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(nint to, nint selector);

    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(nint to, nint selector, nint value);

    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(nint to, nint selector, double value);

    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial void Send(nint to, nint selector, Rectangle value);

    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(nint to, nint selector, nint first, nint second, nint third);

    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(
        nint to, nint selector, Rectangle frame, nuint style, nuint backing, int defers);

    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(
        nint to, nint selector, ulong mask, nint date, nint mode, int dequeues);
}
