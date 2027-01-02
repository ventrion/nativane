using System;
using System.Runtime.CompilerServices;

namespace Nativane.Win32;

/// <summary>Windows and controls of Win32 inside an interface of Nativane, and a page of Nativane in
/// a program of Windows.</summary>
/// <remarks>
/// A window is its <c>HWND</c>, which is the <c>Handle</c> of a control of Windows Forms.
/// <para>Use one of the namespaces <c>Nativane.Gtk</c>, <c>Nativane.Win32</c> and
/// <c>Nativane.AppKit</c> in a file, with a file for each platform, as all have <c>Content</c> and
/// <c>Widget</c>. Or name the class: <c>Win32Extensions.Content(host, …)</c>.</para>
/// </remarks>
public static unsafe class Win32Extensions
{
    /// <summary>Makes a control of Windows for <see cref="Content"/>: a window of a class that is
    /// registered, such as <c>SysMonthCal32</c> or <c>Edit</c>.</summary>
    /// <remarks>
    /// The class is one of Windows or of comctl32, or one that the program has registered with its own
    /// module, <c>GetModuleHandle(NULL)</c>; a class that another DLL registers has to be
    /// <c>CS_GLOBALCLASS</c>.
    /// <para>It has the current look without a manifest of the application. What it tells its parent,
    /// such as <c>WM_NOTIFY</c> and <c>WM_COMMAND</c>, comes back to it with <c>OCM__BASE</c> added to
    /// the number of the message, for a procedure of <c>SetWindowSubclass</c>.</para>
    /// <para>The window belongs to the application, which destroys it with <c>DestroyWindow</c>. A host
    /// that lets it go leaves it as a child of <c>HWND_MESSAGE</c>.</para>
    /// </remarks>
    /// <param name="ui">The application.</param>
    /// <param name="className">The name of the class.</param>
    /// <param name="text">The text of the window.</param>
    /// <param name="style">The styles of the class. With <c>WS_TABSTOP</c>, Tab stops at it.</param>
    /// <param name="width">Its natural width in logical pixels, until <c>SetWindowPos</c> gives it
    /// another one.</param>
    /// <param name="height">Its natural height, in the same way.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>Its <c>HWND</c>, or 0 if Windows does not make it, which is an error like any
    /// other.</returns>
    public static nint Control(
        this Ui ui,
        string className,
        string text,
        uint style,
        double width,
        double height,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "Ui.Control";
        nint window = 0;
        try
        {
            var (name, title) = (Utf8.Encode(className), Utf8.Encode(text));
            Widgets.Try(ui, method, file, line, () =>
            {
                fixed (byte* ofName = name, ofTitle = title)
                {
                    window = Native.nva_win32_control(
                        ui.Handle, ofName, (nuint)name.Length, ofTitle, (nuint)title.Length, style,
                        width, height);
                }
                return window == 0 ? Native.nva_last_error() : 0;
            });
        }
        catch (Refused e)
        {
            ui.Wrong(method, e.Message, file, line);
        }
        return window;
    }

    /// <summary>Shows a window in the host, in place of the one that it has.</summary>
    /// <remarks>
    /// The window is one of <see cref="Control"/>, or any other child window (<c>WS_CHILD</c>) whose
    /// parent is <c>HWND_MESSAGE</c> and that the thread of the application has made. It belongs to the
    /// application, as do its messages, its focus and its looks. The host keeps it until it gets another
    /// one, until <see cref="RemoveContent"/>, or until the node is destroyed.
    /// <para>The host does not show it: it needs the style <c>WS_VISIBLE</c>.</para>
    /// <para>Windows Forms puts a control without a parent into a hidden window. Call
    /// <c>SetParent(control.Handle, HWND_MESSAGE)</c> before this, where <c>HWND_MESSAGE</c> is
    /// -3. An element of WPF goes into an <c>HwndSource</c> that has this as its
    /// <c>ParentWindow</c>, and the styles <c>WS_CHILD | WS_VISIBLE | WS_TABSTOP</c>, the last for
    /// Tab and <c>Focus</c>. It reads text and the arrows only if a hook of the <c>HwndSource</c>
    /// answers <c>WM_GETDLGCODE</c> with <c>DLGC_WANTCHARS | DLGC_WANTARROWS</c>.</para>
    /// <para>It is an error to give it a window that has another parent, belongs to another thread, or is
    /// no child window.</para>
    /// </remarks>
    /// <param name="host">The host.</param>
    /// <param name="window">The <c>HWND</c>.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The host.</returns>
    public static NativeHost Content(
        this NativeHost host,
        nint window,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        Widgets.Content(host, &Native.nva_win32_native_host_set_content, window, file, line);
        return host;
    }

    /// <summary>Takes the window out of the host, so that it can be used elsewhere. Without effect if
    /// there is none.</summary>
    /// <param name="host">The host.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public static void RemoveContent(
        this NativeHost host,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Widgets.RemoveContent(host, &Native.nva_win32_native_host_remove_content, file, line);

    /// <summary>The window that shows the content of a Window, in place of one that Nativane makes,
    /// for a program of Windows that has started the application with <see cref="App.Start(Action{Ui})"/>. Every
    /// call returns the same one.</summary>
    /// <remarks>
    /// It is a child window whose parent is <c>HWND_MESSAGE</c>: the program puts it into one of its own
    /// with <c>SetParent</c>, and gives it its place in <c>WM_SIZE</c>. It ends with that window, or with
    /// <c>DestroyWindow</c>, and then the Window closes. When the Window goes first, or the application,
    /// this window stays, empty, and the program destroys it.
    /// <para>It has the awareness of the scale that the thread has when the application starts, and the
    /// window around has to have the same.</para>
    /// <para>Call it while the interface is built, or in the handler that makes the Window: before the
    /// turn that would show it. It is an error later, and for a Window that has closed, and the result is
    /// 0 then.</para>
    /// </remarks>
    /// <param name="window">The Window.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>Its <c>HWND</c>.</returns>
    public static nint Widget(
        this Window window,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Widgets.Of(window, &Native.nva_win32_window_widget, file, line);
}

/// <summary>What size the content of an embedded Window needs, in physical pixels. In less than the
/// least one the content is cut off.</summary>
/// <param name="LeastWidth">The least width.</param>
/// <param name="LeastHeight">The least height.</param>
/// <param name="NaturalWidth">What the content takes if there is room, or the <c>Width</c> of the
/// Window.</param>
/// <param name="NaturalHeight">The same for the height.</param>
public readonly record struct Sizes(
    int LeastWidth, int LeastHeight, int NaturalWidth, int NaturalHeight)
{
    /// <summary>The code of the <c>WM_NOTIFY</c> that the window around the
    /// <see cref="Win32Extensions.Widget"/> of a Window gets when that needs another size.</summary>
    // `NVA_WIN32_SIZE_CHANGED` of nativane_win32.h.
    public const uint SizeChanged = 0x4e41;

    /// <summary>Asks for the sizes of an embedded Window.</summary>
    /// <remarks>All are 0 once the Window has closed, while it is not visible, and for any other window.
    /// After a change of the content the window around gets a <c>WM_NOTIFY</c> with the code
    /// <see cref="SizeChanged"/>, from which it may ask again. For the thread of the window.</remarks>
    /// <param name="widget">The <c>HWND</c> of <see cref="Win32Extensions.Widget"/>.</param>
    /// <param name="width">The heights are for one that is so many physical pixels wide, or for the
    /// natural width if this is negative.</param>
    /// <returns>The sizes.</returns>
    public static unsafe Sizes Of(nint widget, int width = -1)
    {
        int leastWidth = 0, leastHeight = 0, naturalWidth = 0, naturalHeight = 0;
        try
        {
            _ = Native.nva_win32_sizes(
                widget, width, &leastWidth, &leastHeight, &naturalWidth, &naturalHeight);
        }
        catch (EntryPointNotFoundException)
        {
        }
        return new(leastWidth, leastHeight, naturalWidth, naturalHeight);
    }
}
