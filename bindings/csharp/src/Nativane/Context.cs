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
        // After the end this is current where the rest runs, and only there: it runs one after the
        // other, and would wait for itself.
        if (ui.Ended ? ReferenceEquals(Current, this) : !ui.IsElsewhere)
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

    // Has this be the current one until the end of the scope, unless the program has one of its
    // own on this thread, as with Windows Forms and WPF. `Run` has set this already, but with
    // `App.Start` the loop is that of the program, and with GTK4 or AppKit there may be none.
    internal Scope Enter()
    {
        var before = Current;
        // That of another application is not for what this one awaits. And an `await` takes one
        // of the base class for none.
        var isFree = before is null or Nativane.Context
            || before.GetType() == typeof(SynchronizationContext);
        if (!isFree || ReferenceEquals(before, this))
        {
            return default;
        }
        SetSynchronizationContext(this);
        return new Scope(this, before);
    }

    internal readonly ref struct Scope
    {
        private readonly Context? own;
        private readonly SynchronizationContext? before;

        internal Scope(Context own, SynchronizationContext? before)
        {
            this.own = own;
            this.before = before;
        }

        public void Dispose()
        {
            // A handler may have set that of the program, as Windows Forms does with the first
            // control.
            if (own is not null && ReferenceEquals(Current, own))
            {
                SetSynchronizationContext(before);
            }
        }
    }
}
