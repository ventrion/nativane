// Views of AppKit in a NativeHost: who owns them, and the errors. And the one thread of AppKit.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using Nativane.AppKit;
using static Nativane.Tests.AppKitProgram;
using static Nativane.Tests.Support;
using static ObjC;

namespace Nativane.Tests;

internal static class AppKitTests
{
    [Only(Platform.AppKit)]
    public static void A_view_is_shown_and_can_be_used_again()
    {
        var view = New("NSView");
        Run(Shows);
        // Only this test has it still.
        Check.That(!HasParent(view));
        Check.Equal(1, References(view));
        Release(view);

        IEnumerable Shows(Ui ui)
        {
            var (first, second) = (ui.NativeHost(), ui.NativeHost());
            ui.Window().Child(ui.Column().Children(first, second));
            Check.That(ReferenceEquals(first, first.Content(view)));
            yield return null;
            yield return Until(() => IsShown(view));
            first.RemoveContent();
            first.RemoveContent();
            Check.That(!HasParent(view));
            second.Content(view);
            Check.That(IsShown(view));
            second.Destroy();
            yield return null;
            Check.That(!HasParent(view));
            first.Content(view);
        }
    }

    [Only(Platform.AppKit)]
    public static void What_is_no_free_view_is_refused()
    {
        var (other, view) = (New("NSObject"), New("NSView"));
        var first = 0;
        var errors = Wrong(ui =>
        {
            var (host, gone) = (ui.NativeHost(), ui.NativeHost());
            ui.Window().Child(host.Content(view));
            gone.Destroy();
            first = Line(1);
            host.Content(0);
            host.Content(other);
            ui.NativeHost().Content(view);
            gone.Content(view);
            gone.RemoveContent();
        });
        string[] methods = ["Content", "Content", "Content", "Content", "RemoveContent"];
        Check.Lines(
            methods.Select((method, at) => $"NativeHost.{method} {at}"), Places(errors, first));
        string[] reasons =
        [
            "the view is NULL", "the object is not an NSView", "it has a parent already",
            "the node was destroyed", "the node was destroyed",
        ];
        foreach (var (reason, error) in reasons.Zip(errors))
        {
            Check.Contains(reason, error.Message);
        }
        Check.That(!HasParent(view));
        Release(other);
        Release(view);
    }

    [Only(Platform.AppKit)]
    public static void Another_thread_than_the_first_is_refused()
    {
        var said = new List<string>();
        void Refused(Action start) =>
            said.Add(Check.Throws<NativaneException>(start).Message);
        OnThread(() =>
        {
            Refused(() => new App(Id).Run(ui => ui.Window()));
            Refused(() => new App(Id).Start(ui => ui.Window()));
        });
        const string why = "main thread of the process only";
        Check.Equal(2, said.Count);
        Check.Contains(why, said[0]);
        Check.Contains(why, said[1]);
        Check.That(said[0].StartsWith("App.Run: ") && said[1].StartsWith("App.Start: "));
        // Nothing of it is in the way of the first.
        Run(Shows);

        static IEnumerable Shows(Ui ui)
        {
            ui.Window();
            yield return null;
        }
    }

    [Only(Platform.AppKit)]
    public static void The_window_of_the_example_is_never_too_small_for_the_page()
    {
        Begin();
        var window = global::AppKitProgram.Open(0);
        var page = global::AppKitProgram.Pages[1];
        StartTests.LoopUntil(() => SizeOf(page, "frame") == (400, 320));
        using (new Pool())
        {
            Resize(window, 200, 50);
        }
        // Once AppKit has laid it out.
        Pass();
        var (size, least) = (SizeOf(page, "frame"), SizeOf(page, "fittingSize"));
        Check.That(least.Width > 100 && least.Height > 100, $"{least}");
        Check.That(size.Width >= least.Width && size.Height >= least.Height, $"{size}, {least}");
        global::AppKitProgram.Running!.Quit();
        Close(window);
    }
}
