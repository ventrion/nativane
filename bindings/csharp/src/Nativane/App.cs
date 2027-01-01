using System;
using System.ComponentModel;
using System.Threading.Tasks;

namespace Nativane;

/// <summary>An application: its id, and what it does with errors.</summary>
/// <param name="id">A name such as <c>org.example.Notes</c>, by which the platform knows the
/// application. It has at least two parts with a <c>.</c> between them. Each consists of ASCII
/// letters, digits, <c>_</c> and <c>-</c>, and does not begin with a digit.</param>
public sealed unsafe class App(string id)
{
    private Action<NativaneException>? onError;

    /// <summary>Sets the function that gets each error after the interface is built: a wrong
    /// call, or an exception of a function of the application.</summary>
    /// <remarks>
    /// It runs on the thread of the application, and may set states and open a <c>Message</c>.
    /// An error that arises on another thread, or while a signal is computed, arrives in the
    /// next turn, or before the next error that arises otherwise. Without a handler errors are
    /// printed, and so are those that the handler itself makes and those that still wait when
    /// the application ends.
    /// </remarks>
    /// <param name="handler">The function.</param>
    /// <returns>The application.</returns>
    public App OnError(Action<NativaneException> handler)
    {
        ArgumentNullException.ThrowIfNull(handler);
        onError = handler;
        return this;
    }

    /// <summary>Builds the interface, shows it and returns when the last window has closed, or
    /// after <see cref="Ui.Quit"/>.</summary>
    /// <remarks>
    /// An exception of <paramref name="build"/> comes out as it is, unless there were wrong
    /// calls as well. Each call runs a new application. In a handler, or in another function
    /// that an application runs, it is an error.
    /// </remarks>
    /// <param name="build">Builds the interface.</param>
    /// <exception cref="InterfaceException">Calls that build the interface were
    /// wrong.</exception>
    /// <exception cref="NativaneException">The application could not start, or something went
    /// wrong later that is the fault of no call.</exception>
    public void Run(Action<Ui> build)
    {
        ArgumentNullException.ThrowIfNull(build);
        if (Callbacks.Running is not null)
        {
            // The library could neither run nor release it there.
            throw new NativaneException(
                "App.Run",
                "an application cannot run inside a handler or another function of one: call it "
                + "when that has returned");
        }
        var ui = Make();
        try
        {
            Build(ui, build);
            Check(Native.nva_app_run(ui.Handle));
        }
        finally
        {
            ui.End();
            // Refused if it has run, as it is released then.
            _ = Native.nva_app_destroy(ui.Handle);
        }
    }

    /// <summary>Not for use: an <c>async</c> function cannot build the interface.</summary>
    /// <param name="build">The function.</param>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(
        "the function that builds the interface cannot be async, as the interface is shown when "
        + "it returns: load in a handler or with Ui.Post, and set a state", true)]
    public void Run(Func<Ui, Task> build) => throw new NotSupportedException();

    private Ui Make()
    {
        ulong app = 0;
        try
        {
            var name = Utf8.Encode(id);
            fixed (byte* text = name)
            {
                app = Native.nva_app_new(Native.AbiVersion, text, (nuint)name.Length);
            }
        }
        catch (Refused e)
        {
            throw new NativaneException("App.Run", $"the id {e.Message}");
        }
        Check(app == 0 ? Native.nva_last_error() : 0);
        var ui = new Ui(app, onError);
        _ = Native.nva_app_on_error(app, &Callbacks.Error, Callbacks.Keep(ui), &Callbacks.Release);
        return ui;
    }

    private static void Build(Ui ui, Action<Ui> build)
    {
        try
        {
            build(ui);
        }
        catch (Exception e) when (ui.HasErrors)
        {
            throw new InterfaceException([.. ui.Built(), e]);
        }
        if (ui.Built() is { Count: > 0 } errors)
        {
            throw new InterfaceException(errors);
        }
    }

    private static void Check(int status)
    {
        if (status != 0)
        {
            throw new NativaneException(
                "App.Run", Utf8.LastError().Replace("nva_window_new", "Ui.Window"));
        }
    }
}
