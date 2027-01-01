// Widgets of GTK4 in a NativeHost: who owns them, and the errors.
using System;
using System.Collections;
using System.Collections.Generic;
using Nativane.Gtk;
using static Nativane.Tests.GtkProgram;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class GtkTests
{
    [Only(Platform.Gtk)]
    public static void The_host_owns_a_widget_that_nobody_else_does()
    {
        DrawingArea? second = null, kept = null;
        Run(Shows);
        // The end gives the references back.
        Check.That(!second!.IsAlive);
        Check.That(kept!.IsAlive);
        kept.Disown();
        Check.That(!kept.IsAlive);

        IEnumerable Shows(Ui ui)
        {
            var first = new DrawingArea();
            (second, kept) = (new(), new());
            var (host, other) = (ui.NativeHost(), ui.NativeHost());
            ui.Window().Child(ui.Column().Children(host, other));
            Check.That(ReferenceEquals(host, host.Content(first.Address)));
            host.Content(second.Address);
            Check.That(!first.IsAlive && second.IsAlive);
            kept.Own();
            other.Content(kept.Address);
            other.RemoveContent();
            other.RemoveContent();
            yield return null;
            // It can be used elsewhere, also at once.
            other.Content(kept.Address);
            other.RemoveContent();
            host.Content(kept.Address);
            yield return Until(() => HasParent(kept.Address) && !second.IsAlive);
            host.Destroy();
            yield return Until(() => !HasParent(kept.Address));
            second = new();
            other.Content(second.Address);
        }
    }

    [Only(Platform.Gtk)]
    public static void A_widget_that_is_refused_stays_as_it_is()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Refuses, errors.Add);
        string[] methods = ["Content", "Content", "Content", "Content", "Content", "RemoveContent"];
        Check.Lines(
            System.Linq.Enumerable.Select(methods, (method, at) => $"NativeHost.{method} {at}"),
            Places(errors, first));
        string[] reasons =
        [
            "the node was destroyed", "the widget is NULL", "the object is not a GtkWidget",
            "cannot be hosted", "parent", "the node was destroyed",
        ];
        for (var i = 0; i < reasons.Length; i++)
        {
            Check.Contains(reasons[i], errors[i].Message);
        }

        IEnumerable Refuses(Ui ui)
        {
            var (shown, refused) = (new DrawingArea(), new DrawingArea());
            var (host, gone) = (ui.NativeHost().Content(shown.Address), ui.NativeHost());
            gone.Destroy();
            ui.Window().Child(host);
            yield return Until(() => HasParent(shown.Address));
            yield return Until(() => HasParent(shown.Address));
            first = Line(1);
            gone.Content(refused.Address);
            host.Content(0);
            host.Content(NewBuilder());
            host.Content(NewWindow());
            ui.NativeHost().Content(shown.Address);
            gone.RemoveContent();
            Check.That(refused.IsFloating);
            refused.Own();
            refused.Disown();
            Check.That(!refused.IsAlive);
            Check.That(shown.IsAlive);
        }
    }

    [Only(Platform.Gtk)]
    public static void A_widget_follows_a_state_that_it_changes()
    {
        Run(Follows);

        static IEnumerable Follows(Ui ui)
        {
            var level = ui.State(3.0);
            var scale = NewScale();
            // The event is one of GTK, so Nativane does not call this.
            OnValueChanged(scale, () => level.Value = ValueOf(scale));
            var label = ui.Label().Text(level.Map(value => $"{value}"));
            ui.Window().Child(ui.Column().Children(
                label,
                ui.NativeHost().Content(scale).Follow(level, value => SetValue(scale, value))));
            yield return null;
            Check.Equal(3, ValueOf(scale));
            level.Value = 7;
            yield return null;
            Check.Equal(7, ValueOf(scale));
            SetValue(scale, 5);
            Check.Equal(5, level.Value);
            yield return null;
            yield return null;
            Check.Equal("String(\"5\")", Property(label, "text"));
            Check.Equal(5, ValueOf(scale));
        }
    }

    // Not in a handler, but in a function that GLib calls.
    [Only(Platform.Gtk)]
    public static void An_application_runs_in_the_loop_of_another()
    {
        var order = new List<string>();
        new App(Id).Run(outer =>
        {
            outer.Window().OnClosed(() => order.Add("outer"));
            Later(() =>
            {
                new App("dev.nativane.Inner").Run(inner =>
                {
                    inner.Window().OnClosed(() => order.Add("inner"));
                    inner.Post(inner.Quit);
                });
                outer.Quit();
            });
        });
        Check.Lines(["inner", "outer"], order);
    }
}
