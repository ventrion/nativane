using System;
using System.Runtime.ExceptionServices;
using System.Threading;

namespace Nativane;

// Where an `await` in a function of the application goes on: in a turn, on its thread.
internal sealed class Context(Ui ui) : SynchronizationContext
{
    public override void Post(SendOrPostCallback d, object? state) => ui.Continue(() => d(state));

    public override void Send(SendOrPostCallback d, object? state)
    {
        if (!ui.IsElsewhere)
        {
            d(state);
            return;
        }
        ExceptionDispatchInfo? failure = null;
        var done = new ManualResetEventSlim();
        ui.Continue(() =>
        {
            try
            {
                d(state);
            }
            catch (Exception e)
            {
                failure = ExceptionDispatchInfo.Capture(e);
            }
            done.Set();
        });
        done.Wait();
        failure?.Throw();
    }

    public override SynchronizationContext CreateCopy() => this;
}
