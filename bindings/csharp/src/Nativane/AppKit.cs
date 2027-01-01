using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Nativane.AppKit;

/// <summary>Views of AppKit inside an interface of Nativane, and a page of Nativane in a program of
/// AppKit, on macOS.</summary>
/// <remarks>
/// A view is the address of an <c>NSView</c>, which in the libraries of .NET for macOS is the
/// <c>Handle</c> of the object. It has to be right, as with a wrong one the program crashes.
/// <para>Use one of the namespaces <c>Nativane.Gtk</c>, <c>Nativane.Win32</c> and
/// <c>Nativane.AppKit</c> in a file, with a file for each platform, as all have <c>Content</c> and
/// <c>Widget</c>. Or name the class: <c>AppKitExtensions.Content(host, …)</c>.</para>
/// </remarks>
public static unsafe class AppKitExtensions
{
    /// <summary>Shows a view in the host, in place of the one that it has.</summary>
    /// <remarks>
    /// The view belongs to the application, as do its events, its focus and its looks. The host
    /// retains it until it gets another one, until <see cref="RemoveContent"/>, or until the node is
    /// destroyed. Its natural size is that of its constraints or its <c>intrinsicContentSize</c>, or
    /// else the size that it has now.
    /// <para>It is an error to give it a view that is in another one, or an object that is no
    /// view.</para>
    /// <para>An address does not keep an object of .NET alive that stands for the view and releases
    /// it. If nothing else uses that afterwards, call <c>GC.KeepAlive</c> with it after this.</para>
    /// </remarks>
    /// <param name="host">The host.</param>
    /// <param name="view">The address of an <c>NSView</c>.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The host.</returns>
    public static NativeHost Content(
        this NativeHost host,
        nint view,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        Widgets.Content(host, &Native.nva_appkit_native_host_set_content, view, file, line);
        return host;
    }

    /// <summary>Takes the view out of the host, so that it can be used elsewhere. Without effect if
    /// there is none. Who wants to keep the view needs a reference of its own.</summary>
    /// <param name="host">The host.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public static void RemoveContent(
        this NativeHost host,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Widgets.RemoveContent(host, &Native.nva_appkit_native_host_remove_content, file, line);

    /// <summary>The view that shows the content of a Window, in place of a window that Nativane
    /// makes, for a program of AppKit that has started the application with <see cref="App.Start(Action{Ui})"/>.
    /// Every call returns the same one. The program puts it into a view of its own, with a frame or
    /// with constraints.</summary>
    /// <remarks>
    /// Call it while the interface is built, or in the handler that makes the Window: before the turn
    /// that would show it. It is an error later, and for a Window that has closed, and the result is
    /// 0 then.
    /// <para>The caller owns no reference: Nativane keeps the view until it is in another one for the
    /// first time, and from then on its superview does. So it ends with the window around it, and the
    /// Window closes. An object of .NET for the view may keep the Window open. A view that is only in a
    /// tab of an <c>NSTabView</c> that was never selected has no superview yet.</para>
    /// <para>Put it into its place in an autorelease pool, if the program has none that is emptied
    /// before its end. The function given to <see cref="App.Start(Action{Ui})"/> has one.</para>
    /// </remarks>
    /// <param name="window">The Window.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The address of an <c>NSView</c>.</returns>
    public static nint Widget(
        this Window window,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        using var pool = new AutoreleasePool();
        return Widgets.Of(window, &Native.nva_appkit_window_widget, file, line);
    }
}

// On macOS, a pool of its own, so that what is put into one meanwhile goes at its end. That of the
// program may last as long as the process, and a view would last with it. Elsewhere it does nothing.
internal readonly unsafe ref partial struct AutoreleasePool
{
    private const string Library = "/usr/lib/libobjc.A.dylib";

    private readonly void* pool;

    public AutoreleasePool() => pool = OperatingSystem.IsMacOS() ? objc_autoreleasePoolPush() : null;

    public void Dispose()
    {
        if (OperatingSystem.IsMacOS())
        {
            objc_autoreleasePoolPop(pool);
        }
    }

    [LibraryImport(Library)]
    private static partial void* objc_autoreleasePoolPush();

    [LibraryImport(Library)]
    private static partial void objc_autoreleasePoolPop(void* pool);
}
