using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;

namespace Nativane;

/// <summary>A place in the widget of a <see cref="NativeHost"/>, in logical pixels from its
/// corner at the top left.</summary>
/// <param name="X">How far it is from the left.</param>
/// <param name="Y">How far it is from the top.</param>
/// <param name="Width">Its width.</param>
/// <param name="Height">Its height.</param>
public readonly record struct Rect(double X, double Y, double Width, double Height);

/// <summary>A place in the widget of a <see cref="NativeHost"/> that has a name, such as a bar of
/// a chart.</summary>
/// <param name="Name">By this it is clicked. No other part of the host has it.</param>
/// <param name="Text">What it shows or means, for people, such as "Jan: 40".</param>
/// <param name="Frame">Where it is in the host.</param>
public readonly record struct Part(string Name, string Text, Rect Frame);

// Content, which takes a widget, is in the namespace of each platform.
public sealed unsafe partial class NativeHost
{
    /// <summary>Has the widget in it follow a state or a signal: the function gets the value and
    /// shows it in the widget, whose properties Nativane does not know.</summary>
    /// <remarks>
    /// It never runs inside this call: first after the function or handler that makes it, in the
    /// turn that shows the interface or the change. Then it runs after each handler that has
    /// changed the signal, once, with the value of that moment.
    /// <para>The function may do whatever a handler may. Nothing but the signal is followed, so
    /// <c>Combine</c> several, or call this for each: a second call adds a function and replaces
    /// none.</para>
    /// <para>It ends with the node. Until then it also runs while the host is hidden, is in no
    /// window or has no widget. So who takes the widget out, or puts another one in, with GTK or on
    /// macOS keeps a reference to the one that the function uses.</para>
    /// </remarks>
    /// <typeparam name="T">The type of the value.</typeparam>
    /// <param name="signal">The state or signal.</param>
    /// <param name="show">Shows its value.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The host.</returns>
    public NativeHost Follow<T>(
        Signal<T> signal,
        Action<T> show,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        FollowAny(signal, show, file, line);

    /// <inheritdoc cref="Follow{T}(Signal{T}, Action{T}, string, int)"/>
    public NativeHost Follow<T>(
        Signal<T> signal,
        Func<T, Task> show,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        FollowAny(signal, show, file, line);

    /// <summary>Has a function tell the parts of the widget in it, such as the bars of a chart, for
    /// an agent that looks at the application.</summary>
    /// <remarks>
    /// It is asked whenever somebody looks, and only then, so it tells what is there now and nothing
    /// has to be said when that changes. It may read states but not set any. A second call replaces
    /// it.
    /// </remarks>
    /// <param name="parts">Returns the parts.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The host.</returns>
    public NativeHost Parts(
        Func<IEnumerable<Part>> parts,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "NativeHost.Parts";
        if (Handle == 0)
        {
            return this;
        }
        if (parts is null)
        {
            Ui.Wrong(method, "takes a function, not null", file, line);
            return this;
        }
        var status = Native.nva_native_host_set_parts(
            Handle, &Callbacks.Parts, Callbacks.Keep(new PartTeller(Ui, parts, method, file, line)),
            &Callbacks.Release);
        Ui.Check(status, method, file, line);
        return this;
    }

    private NativeHost FollowAny<T>(Signal<T> signal, Delegate show, string file, int line)
    {
        const string method = "NativeHost.Follow";
        if (Handle == 0)
        {
            return this;
        }
        if (signal is null || show is null)
        {
            var what = signal is null ? "signal" : "function";
            Ui.Wrong(method, $"takes a {what}, not null", file, line);
            return this;
        }
        // One that could not be made never changes.
        var input = signal.Handle;
        var follower = new Follower<T>(Ui, signal.Cell, show, method, file, line);
        var effect = Native.nva_effect_new(
            Handle, &input, input == 0 ? 0u : 1u, &Callbacks.Posted, Callbacks.Keep(follower),
            &Callbacks.Release);
        Ui.Made(effect, method, file, line);
        return this;
    }
}

// Shows the value of a signal. It holds the value and not the signal, whose finalizer has to run.
internal sealed class Follower<T>(
    Ui ui, Cell<T> cell, Delegate show, string method, string file, int line)
    : Held(ui, show, method, file, line)
{
    internal override void Call()
    {
        if (cell.Has)
        {
            Call(cell.Value);
        }
    }
}

// Tells the parts of a widget.
internal sealed unsafe class PartTeller(
    Ui ui, Func<IEnumerable<Part>> parts, string method, string file, int line)
    : Given(ui, method, file, line)
{
    // Its errors wait, as the handler for them could set no state here.
    internal void Tell(ulong to) => Ui.Compute(() =>
    {
        try
        {
            // If the function fails there are none, so it has to come to its end first.
            var all = parts() ?? throw new Refused("the function has returned null in place of parts");
            foreach (var part in all.ToArray())
            {
                Add(to, part);
            }
        }
        catch (Exception e)
        {
            Failed(e);
        }
        return 0;
    });

    // One that is wrong is left out, and reported.
    private void Add(ulong to, Part part)
    {
        try
        {
            var (name, text) = (Utf8.Encode(part.Name), Utf8.Encode(part.Text));
            var frame = part.Frame;
            fixed (byte* ofName = name, ofText = text)
            {
                Check(Native.nva_value_add_part(
                    to, ofName, (nuint)name.Length, ofText, (nuint)text.Length, frame.X, frame.Y,
                    frame.Width, frame.Height));
            }
        }
        catch (Refused e)
        {
            Failed(e);
        }
    }
}

// What the functions for the widgets of the platforms share. Each library has those of its own
// platform alone, and .NET looks for a function when it is called.
internal static unsafe class Widgets
{
    private const string None = "the backend does not have the capability \"native_host\"";

    internal static void Content(
        NativeHost host, delegate*<ulong, nint, int> set, nint widget, string file, int line) =>
        Try(host, "NativeHost.Content", file, line, () => set(host.Handle, widget));

    internal static void RemoveContent(
        NativeHost host, delegate*<ulong, int> remove, string file, int line) =>
        Try(host, "NativeHost.RemoveContent", file, line, () => remove(host.Handle));

    // That of a Window, or 0 after its error.
    internal static nint Of(Window window, delegate*<ulong, nint> ask, string file, int line)
    {
        nint widget = 0;
        Try(window, "Window.Widget", file, line, () =>
        {
            widget = ask(window.Handle);
            return widget == 0 ? Native.nva_last_error() : 0;
        });
        return widget;
    }

    // Calls a function of the library that returns a status, if it has that.
    internal static void Try(Ui ui, string method, string file, int line, Func<int> call)
    {
        int status;
        try
        {
            status = call();
        }
        catch (EntryPointNotFoundException)
        {
            ui.Wrong(method, None, file, line);
            return;
        }
        ui.Check(status, method, file, line);
    }

    private static void Try(Node node, string method, string file, int line, Func<int> call)
    {
        // The error of one that could not be made was reported.
        if (node.Handle != 0)
        {
            Try(node.Ui, method, file, line, call);
        }
    }
}
