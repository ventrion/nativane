using System;
using System.Runtime.CompilerServices;

namespace Nativane.Gtk;

/// <summary>Widgets of GTK4 inside an interface of Nativane, and a page of Nativane in a program of
/// GTK, on Linux.</summary>
/// <remarks>
/// A widget is the address of a <c>GtkWidget</c>, which every binding of GTK4 for .NET and every
/// library in C can give. It has to be right, as with a wrong one the program crashes.
/// <para>Use one of the namespaces <c>Nativane.Gtk</c>, <c>Nativane.Win32</c> and
/// <c>Nativane.AppKit</c> in a file, with a file for each platform, as all have <c>Content</c> and
/// <c>Widget</c>. Or name the class: <c>GtkExtensions.Content(host, …)</c>.</para>
/// </remarks>
public static unsafe class GtkExtensions
{
    /// <summary>Shows a widget in the host, in place of the one that it has.</summary>
    /// <remarks>
    /// The widget belongs to the application, as do its events, its focus and its looks. As with any
    /// container of GTK, a new widget needs no other owner: the host takes the floating reference.
    /// It keeps the widget until it gets another one, until <see cref="RemoveContent"/>, or until the
    /// node is destroyed.
    /// <para>It is an error to give it a widget that has a parent, a window, a popover, or a widget
    /// that the host is in.</para>
    /// <para>An address does not keep an object of .NET alive that stands for the widget and may own
    /// the only reference. If nothing else uses that afterwards, call <c>GC.KeepAlive</c> with it
    /// after this.</para>
    /// </remarks>
    /// <param name="host">The host.</param>
    /// <param name="widget">The address of a <c>GtkWidget</c>.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The host.</returns>
    public static NativeHost Content(
        this NativeHost host,
        nint widget,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        Widgets.Content(host, &Native.nva_gtk_native_host_set_content, widget, file, line);
        return host;
    }

    /// <summary>Takes the widget out of the host, so that it can be used elsewhere. Without effect
    /// if there is none.</summary>
    /// <remarks>Who wants to keep the widget needs a reference of its own. It loses its parent with
    /// the next iteration of the main loop, and another host can have it before that.</remarks>
    /// <param name="host">The host.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public static void RemoveContent(
        this NativeHost host,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Widgets.RemoveContent(host, &Native.nva_gtk_native_host_remove_content, file, line);

    /// <summary>The widget that shows the content of a Window, in place of a window that Nativane
    /// makes, for a program of GTK that has started the application with <see cref="App.Start(Action{Ui})"/>.
    /// Every call returns the same one. The program puts it where it likes, as any widget.</summary>
    /// <remarks>
    /// Call it while the interface is built, or in the handler that makes the Window: before the turn
    /// that would show it. It is an error later, and for a Window that has closed, and the result is
    /// 0 then.
    /// <para>The caller owns no reference: Nativane keeps the widget until it has a parent for the
    /// first time, and from then on its container does. So it ends with the window around it, and the
    /// Window closes. A program that takes a reference, as an object of .NET for the widget may, keeps
    /// the Window open.</para>
    /// </remarks>
    /// <param name="window">The Window.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The address of a <c>GtkWidget</c>.</returns>
    public static nint Widget(
        this Window window,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Widgets.Of(window, &Native.nva_gtk_window_widget, file, line);
}
