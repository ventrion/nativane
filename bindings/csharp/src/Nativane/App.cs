using System;
using System.Runtime.CompilerServices;

namespace Nativane;

/// <summary>An application.</summary>
/// <param name="id">A name such as <c>org.example.Notes</c>, by which the platform knows
/// the application.</param>
public sealed unsafe class App(string id)
{
    private Action<Exception>? onError;

    /// <summary>Sets the function that is told of errors after the interface is built.
    /// Without one they are printed.</summary>
    /// <param name="handler">The function.</param>
    /// <returns>The application.</returns>
    public App OnError(Action<Exception> handler)
    {
        onError = handler;
        return this;
    }

    /// <summary>Builds the interface, shows it and runs until the last window has
    /// closed.</summary>
    /// <param name="build">Builds the interface.</param>
    /// <exception cref="InterfaceException">Calls that build the interface were
    /// wrong.</exception>
    /// <exception cref="NativaneException">The application could not run.</exception>
    public void Run(Action<Ui> build)
    {
        ArgumentNullException.ThrowIfNull(build);
        var ui = new Ui(onError);
        var name = Utf8.Encode(id);
        fixed (byte* text = name)
        {
            ui.App = Native.nva_app_new(Native.AbiVersion, text, (nuint)name.Length);
        }
        if (ui.App == 0)
        {
            throw new NativaneException("App.Run", Utf8.LastError(), "", 0);
        }
        _ = Native.nva_app_on_error(ui.App, &Callbacks.Error, Callbacks.Keep(ui), &Callbacks.Release);
        var isRunning = false;
        try
        {
            build(ui);
            if (ui.Errors is { Count: > 0 } errors)
            {
                throw new InterfaceException(errors);
            }
            ui.Errors = null;
            isRunning = true;
            var status = Native.nva_app_run(ui.App);
            // Failed turns were told to the handler of errors.
            if (status != 0 && status != NativeStatus.Turn)
            {
                throw new NativaneException("App.Run", Utf8.LastError(), "", 0);
            }
        }
        finally
        {
            ui.Ended = true;
            if (!isRunning)
            {
                _ = Native.nva_app_destroy(ui.App);
            }
        }
    }
}
