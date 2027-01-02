using System;
using System.ComponentModel;
using System.Threading;
using System.Threading.Tasks;

namespace Nativane;

/// <summary>An application: its id, and what it does with errors.</summary>
/// <param name="id">A name such as <c>org.example.Notes</c>, by which the platform knows the
/// application. It has at least two parts with a <c>.</c> between them. Each consists of ASCII
/// letters, digits, <c>_</c> and <c>-</c>, and does not begin with a digit.</param>
public sealed unsafe class App(string id)
{
    private const string NotAsync =
        "the function that builds the interface cannot be async, as the interface is shown when "
        + "it returns: load in a handler or with Ui.Post, and set a state";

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

    /// <summary>Not for use: an <c>async</c> function cannot handle the errors.</summary>
    /// <param name="handler">The function.</param>
    /// <returns>Nothing.</returns>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(
        "the function that handles errors cannot be async, as nobody would handle its own: start "
        + "what takes time with Ui.Post", true)]
    public App OnError(Func<NativaneException, Task> handler) => throw new NotSupportedException();

    /// <summary>Builds the interface, shows it and returns when the last window has closed, or
    /// after <see cref="Ui.Quit"/>.</summary>
    /// <remarks>
    /// An exception of <paramref name="build"/> comes out as it is, unless there were wrong
    /// calls as well. Each call runs a new application. In a handler, or in another function
    /// that an application runs, it is an error. In one that the loop calls otherwise, it runs within
    /// the application around, except on macOS: there that one ends with the next event after it.
    /// <para>A handler may be <c>async</c>. What follows an <c>await</c> runs on the thread of the
    /// application, unless <c>ConfigureAwait(false)</c> says otherwise. So <c>Wait()</c> and
    /// <c>Result</c> of such a task wait for ever in a handler: use <c>await</c>. If the
    /// application has ended meanwhile, the rest runs on a thread of the pool, where calls do
    /// nothing and exceptions are printed. A process that ends does not wait for it: what has to be
    /// saved in <c>OnClosed</c> is saved without <c>await</c>.</para>
    /// <para>A handler that waits returns a <c>Task</c>. The exceptions of a <c>ValueTask</c> would
    /// be lost without a word, as C# takes the handler for one that returns nothing. So write
    /// <c>() => Save().AsTask()</c>, or <c>async () => await Save()</c>.</para>
    /// <para>It may be called on any thread, but on macOS only on the first one of the process.
    /// An <c>await</c> in <c>Main</c> leaves that: load in a handler, or wait with
    /// <c>GetAwaiter().GetResult()</c>.</para>
    /// <para>Ctrl-C does what <see cref="Ui.Quit"/> does, and sets the exit code 130 unless there
    /// is another one. A program that handles it itself, with <c>Console.CancelKeyPress</c> and
    /// <c>Cancel</c>, decides itself. A <c>PosixSignalRegistration</c> from before this call is
    /// called too, but does not keep the application from ending. The second Ctrl-C ends the
    /// process.</para>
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
        var ui = Make(isWithin: false);
        var before = SynchronizationContext.Current;
        try
        {
            SynchronizationContext.SetSynchronizationContext(ui.Context);
            Interrupts.Begin(ui);
            Build(ui, build);
            Check(Native.nva_app_run(ui.Handle), ui.Starter);
        }
        finally
        {
            ui.End();
            // Refused if it has run, as it is released then.
            _ = Native.nva_app_destroy(ui.Handle);
            Interrupts.End(ui);
            SynchronizationContext.SetSynchronizationContext(before);
        }
    }

    /// <summary>Not for use: an <c>async</c> function cannot build the interface.</summary>
    /// <param name="build">The function.</param>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(NotAsync, true)]
    public void Run(Func<Ui, Task> build) => throw new NotSupportedException();

    /// <summary>Builds the interface within a program that has windows and a loop of its own, and
    /// returns after the first turn. The program gets the widget of a Window from the namespace of
    /// its platform, such as <c>Nativane.Gtk</c>, and puts it where it likes.</summary>
    /// <remarks>
    /// The loop of the program runs the application, until its last Window has closed, as after the
    /// end of the window around it, or until <see cref="Running.Quit"/>. The errors are those of
    /// <see cref="Run(Action{Ui})"/>; those of later turns go to <see cref="OnError(Action{NativaneException})"/>.
    /// It may be called in a handler of another application.
    /// <para>Call it on the thread of that loop, to which the application belongs then. With AppKit
    /// that is the first one of the process.</para>
    /// <para>What follows an <c>await</c> in a handler goes where the program has it go, with its
    /// <c>SynchronizationContext</c>, as in Windows Forms and WPF. If there is none, it runs on the
    /// thread of the application, as with <see cref="Run(Action{Ui})"/>. That is for functions that
    /// Nativane calls: an <c>async</c> handler of a widget of the program is its own affair, and may
    /// use <see cref="Ui.Post(Func{System.Threading.Tasks.Task}, string, int)"/>.</para>
    /// <para>After the end, which the loop of the program may outlive, what follows an <c>await</c>
    /// in a handler runs on a thread of the pool, and must not touch a widget of GTK or AppKit. A
    /// program that sets a <c>SynchronizationContext</c> for its loop before it calls this gets it on
    /// its own thread then too.</para>
    /// <para>In a loop that a handler runs itself, as for a modal dialog, what follows an <c>await</c>
    /// goes on only after the handler has returned, if the program has no context. Open such a loop
    /// from an idle function of the program, such as <c>g_idle_add</c>, and not in the handler.</para>
    /// <para>In a project for WPF, <c>App</c> is also the class of the program: write
    /// <c>Nativane.App</c>.</para>
    /// <para>Ctrl-C is left to the program, and ends the process without <c>OnClosed</c> if that does
    /// nothing. To save something, set <c>Cancel</c> in <c>Console.CancelKeyPress</c> and have the loop
    /// end.</para>
    /// </remarks>
    /// <param name="build">Builds the interface.</param>
    /// <returns>The application that runs. It goes on if nobody keeps this.</returns>
    /// <exception cref="InterfaceException">Calls that build the interface were
    /// wrong.</exception>
    /// <exception cref="NativaneException">The application could not start.</exception>
    public Running Start(Action<Ui> build)
    {
        ArgumentNullException.ThrowIfNull(build);
        using var pool = new AppKit.AutoreleasePool();
        var ui = Make(isWithin: true);
        try
        {
            using var around = ui.Context.Enter();
            Build(ui, build);
            Check(Native.nva_app_start(ui.Handle), ui.Starter);
        }
        catch (Exception)
        {
            // Refused if the library has ended it.
            _ = Native.nva_app_destroy(ui.Handle);
            ui.End();
            throw;
        }
        return new Running(ui);
    }

    /// <summary>Not for use: an <c>async</c> function cannot build the interface.</summary>
    /// <param name="build">The function.</param>
    /// <returns>Nothing.</returns>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(NotAsync, true)]
    public Running Start(Func<Ui, Task> build) => throw new NotSupportedException();

    private Ui Make(bool isWithin)
    {
        var starter = isWithin ? "App.Start" : "App.Run";
        ulong app = 0;
        try
        {
            var name = Utf8.Encode(id);
            fixed (byte* text = name)
            {
                var length = (nuint)name.Length;
                app = isWithin
                    ? Native.nva_app_new_within(Native.AbiVersion, text, length)
                    : Native.nva_app_new(Native.AbiVersion, text, length);
            }
        }
        catch (Refused e)
        {
            throw new NativaneException(starter, $"the id {e.Message}");
        }
        catch (Exception e) when (Loading.HasFailed(e))
        {
            throw new NativaneException(starter, Loading.OfNativane(e), inner: e);
        }
        Check(app == 0 ? Native.nva_last_error() : 0, starter);
        var ui = new Ui(app, onError) { Starter = starter };
        _ = Native.nva_app_on_error(
            app, &Callbacks.Error, Callbacks.Keep(ui),
            isWithin ? &Callbacks.ReleaseStarted : &Callbacks.Release);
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

    private static void Check(int status, string starter)
    {
        if (status != 0)
        {
            throw new NativaneException(
                starter, Utf8.LastError().Replace("nva_window_new", "Ui.Window"));
        }
    }
}
