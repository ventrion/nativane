// What the tests need of Windows, called directly: a program with a loop of its own.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Nativane.Win32;

namespace Nativane.Tests;

internal static unsafe partial class Win32Program
{
    private const uint Notify = 0x004E;
    private const string Name = "Around";

    // The widgets that have said that they need another size.
    internal static readonly List<nint> SizeChanges = [];

    internal static void Begin()
    {
        fixed (char* name = Name)
        {
            var kind = new WindowClass { Procedure = &Procedure, Name = name };
            Check.That(RegisterClassW(&kind) != 0);
        }
    }

    internal static void Pass()
    {
        // Of any kind of input, for 10 milliseconds.
        _ = MsgWaitForMultipleObjects(0, 0, 0, 10, 0x04FF);
        Message message;
        while (PeekMessageW(&message, 0, 0, 0, 1) != 0)
        {
            _ = TranslateMessage(&message);
            _ = DispatchMessageW(&message);
        }
    }

    // A timer of the thread, which the loop calls.
    internal static void Later(Action run)
    {
        later.Enqueue(run);
        Check.That(SetTimer(0, 0, 0, &Tick) != 0);
    }

    private static readonly Queue<Action> later = new();

    internal static nint Open()
    {
        // WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
        var window = CreateWindowExW(0, Name, Name, 0x02CF0000, 20, 20, 400, 300, 0, 0, 0, 0);
        Check.That(window != 0);
        _ = ShowWindow(window, 4);
        return window;
    }

    internal static void Put(nint window, nint widget)
    {
        Check.That(SetParent(widget, window) != 0);
        Check.That(MoveWindow(widget, 0, 0, 300, 200, 1) != 0);
        _ = ShowWindow(widget, 5);
    }

    internal static void Close(nint window) => Check.That(DestroyWindow(window) != 0);

    // A window of its own, which is no child of another one.
    internal static nint NewWindow() => CreateWindowExW(0, "Static", "", 0, 0, 0, 9, 9, 0, 0, 0, 0);

    internal static string TextOf(nint window)
    {
        var text = stackalloc char[256];
        return new string(text, 0, GetWindowTextW(window, text, 256));
    }

    // The windows of this thread that have a class, such as the dialogs of Windows.
    internal static List<nint> OfClass(string name)
    {
        var (found, of) = (new List<nint>(), 0u);
        for (nint window = 0; (window = FindWindowExW(0, window, name, null)) != 0;)
        {
            _ = GetWindowThreadProcessId(window, &of);
            if (of == Environment.ProcessId && IsWindowVisible(window) != 0)
            {
                found.Add(window);
            }
        }
        return found;
    }

    // The first window of a class in another one, at any depth, or 0.
    internal static nint Find(nint window, string name)
    {
        for (nint child = 0; (child = FindWindowExW(window, child, null, null)) != 0;)
        {
            var found = IsOf(child, name) ? child : Find(child, name);
            if (found != 0)
            {
                return found;
            }
        }
        return 0;
    }

    private static bool IsOf(nint window, string name) =>
        ClassOf(window).Equals(name, StringComparison.OrdinalIgnoreCase);

    internal static string ClassOf(nint window)
    {
        var text = stackalloc char[256];
        return new string(text, 0, GetClassNameW(window, text, 256));
    }

    // Presses Tab where the focus is, with Shift or without, for the loop of the thread to find.
    internal static void PressTab(bool isBackwards)
    {
        Shift(isBackwards);
        Check.That(PostMessageW(GetFocus(), 0x0100, 0x09, 0x000F0001) != 0);
    }

    // Holds Shift, as far as this thread is concerned, or lets it go.
    internal static void Shift(bool isHeld)
    {
        var keys = stackalloc byte[256];
        Check.That(GetKeyboardState(keys) != 0);
        // VK_SHIFT, and VK_LSHIFT, which is the one that WPF looks at.
        keys[0x10] = keys[0xA0] = (byte)(isHeld ? 0x80 : 0);
        Check.That(SetKeyboardState(keys) != 0);
    }

    // In physical pixels.
    internal static (int Width, int Height) SizeOf(nint window)
    {
        var place = stackalloc int[4];
        Check.That(GetWindowRect(window, place) != 0);
        return (place[2] - place[0], place[3] - place[1]);
    }

    // How a window is scaled: 1 if as the system was when the user signed in, 2 if as its monitor.
    internal static int AwarenessOf(nint window) =>
        GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(window));

    [UnmanagedCallersOnly]
    private static nint Procedure(nint window, uint message, nint wparam, nint lparam)
    {
        if (message == Notify && ((Header*)lparam)->Code == Sizes.SizeChanged)
        {
            SizeChanges.Add(((Header*)lparam)->Window);
        }
        return DefWindowProcW(window, message, wparam, lparam);
    }

    [UnmanagedCallersOnly]
    private static void Tick(nint window, uint message, nint timer, uint time)
    {
        _ = KillTimer(0, timer);
        later.Dequeue()();
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct WindowClass
    {
        internal uint Style;
        internal delegate* unmanaged<nint, uint, nint, nint, nint> Procedure;
        internal int ClassExtra, WindowExtra;
        internal nint Instance, Icon, Cursor, Background;
        internal char* Menu, Name;
    }

    // The NMHDR with which a WM_NOTIFY begins.
    [StructLayout(LayoutKind.Sequential)]
    private struct Header
    {
        internal nint Window, Id;
        internal uint Code;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Message
    {
        internal nint Window;
        internal uint Number;
        internal nint Wparam, Lparam;
        internal uint Time;
        internal int X, Y;
        internal uint Private;
    }

    [LibraryImport("user32")]
    private static partial ushort RegisterClassW(WindowClass* kind);

    [LibraryImport("user32")]
    private static partial nint DefWindowProcW(nint window, uint message, nint wparam, nint lparam);

    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint CreateWindowExW(
        uint more, string kind, string text, uint style, int x, int y, int width, int height,
        nint parent, nint menu, nint instance, nint data);

    [LibraryImport("user32")]
    internal static partial int DestroyWindow(nint window);

    [LibraryImport("user32")]
    private static partial int ShowWindow(nint window, int how);

    [LibraryImport("user32")]
    internal static partial int IsWindow(nint window);

    [LibraryImport("user32")]
    internal static partial int IsWindowVisible(nint window);

    [LibraryImport("user32")]
    internal static partial nint SetParent(nint window, nint parent);

    [LibraryImport("user32")]
    private static partial int MoveWindow(
        nint window, int x, int y, int width, int height, int repaints);

    [LibraryImport("user32")]
    private static partial uint MsgWaitForMultipleObjects(
        uint count, nint handles, int all, uint milliseconds, uint kinds);

    [LibraryImport("user32")]
    private static partial int PeekMessageW(
        Message* message, nint window, uint first, uint last, uint remove);

    [LibraryImport("user32")]
    private static partial int TranslateMessage(Message* message);

    [LibraryImport("user32")]
    private static partial nint DispatchMessageW(Message* message);

    [LibraryImport("user32")]
    private static partial nint SetTimer(
        nint window, nint timer, uint milliseconds,
        delegate* unmanaged<nint, uint, nint, uint, void> function);

    [LibraryImport("user32")]
    private static partial int KillTimer(nint window, nint timer);

    [LibraryImport("user32")]
    private static partial int GetWindowTextW(nint window, char* text, int length);

    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)]
    internal static partial int SetWindowTextW(nint window, string text);

    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint FindWindowExW(nint parent, nint after, string? kind, string? text);

    [LibraryImport("user32")]
    private static partial uint GetWindowThreadProcessId(nint window, uint* process);

    [LibraryImport("user32")]
    internal static partial int PostMessageW(nint window, uint message, nint wparam, nint lparam);

    [LibraryImport("user32")]
    private static partial int GetClassNameW(nint window, char* text, int length);

    [LibraryImport("user32")]
    private static partial int GetWindowRect(nint window, int* place);

    [LibraryImport("user32")]
    private static partial nint GetWindowDpiAwarenessContext(nint window);

    [LibraryImport("user32")]
    private static partial int GetAwarenessFromDpiAwarenessContext(nint context);

    [LibraryImport("user32")]
    internal static partial uint GetDpiForWindow(nint window);

    [LibraryImport("user32")]
    private static partial int GetKeyboardState(byte* keys);

    [LibraryImport("user32")]
    private static partial int SetKeyboardState(byte* keys);

    [LibraryImport("user32")]
    internal static partial nint GetFocus();

    [LibraryImport("user32")]
    internal static partial nint SetFocus(nint window);

    [LibraryImport("user32")]
    internal static partial nint GetParent(nint window);

    [LibraryImport("comctl32")]
    internal static partial int SetWindowSubclass(
        nint window, delegate* unmanaged<nint, uint, nint, nint, nint, nint, nint> procedure,
        nint id, nint data);

    [LibraryImport("comctl32")]
    internal static partial nint DefSubclassProc(
        nint window, uint message, nint wparam, nint lparam);
}
