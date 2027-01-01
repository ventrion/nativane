namespace Nativane;

/// <summary>An application that <see cref="App.Start(System.Action{Ui})"/> has started within a
/// program that has the loop.</summary>
/// <remarks>It goes on until <see cref="Quit"/>, or until its last Window has closed, as after the
/// end of the window around it. Nothing ends it because this is let go.</remarks>
public sealed class Running
{
    private readonly Ui ui;

    internal Running(Ui ui) => this.ui = ui;

    /// <summary>Whether the application has not ended. Every thread may ask.</summary>
    public bool IsRunning => !ui.Ended;

    /// <summary>Ends the application as <see cref="Ui.Quit"/> does, and at once: the <c>OnClosed</c>
    /// of its Windows have run when this returns. Call it before the program ends its loop, as no
    /// turn comes after that.</summary>
    /// <remarks>
    /// In a handler of the application, or another function that it runs, the end comes after that
    /// and this returns before. So it does on another thread than that of the application, where the
    /// loop ends it. Not for an event of a widget in one of its native hosts, which would go within
    /// its own event: call <see cref="Ui.Quit"/> there. Once the application has ended, it does
    /// nothing.
    /// <para>What then still follows an <c>await</c> in a handler runs on a thread of the pool, where
    /// it must not touch a widget of the platform, unless the program has set a
    /// <c>SynchronizationContext</c> for its loop before <see cref="App.Start(System.Action{Ui})"/>.
    /// </para>
    /// </remarks>
    public void Quit()
    {
        if (ui.Ended)
        {
            return;
        }
        if (ui.IsElsewhere)
        {
            ui.Quit();
            return;
        }
        _ = Native.nva_app_quit_now(ui.Handle);
    }
}
