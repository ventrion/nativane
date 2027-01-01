// What a NativeHost has on every platform: a function that follows a signal, and the parts of its
// widget. The contracts are in sections 10 and 6 of the architecture document.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using Nativane.AppKit;
using Nativane.Gtk;
using Nativane.Win32;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class HostTests
{
    public static void Follow_runs_once_the_interface_is_built_and_after_each_change()
    {
        var seen = new List<string>();
        Run(Follows);

        IEnumerable Follows(Ui ui)
        {
            var (level, other) = (ui.State(1), ui.State(10));
            var host = ui.NativeHost();
            ui.Window().Child(host);
            Check.That(ReferenceEquals(host, host.Follow(level, n => seen.Add($"{n}"))));
            // Nobody else has the signal. Reading is not following.
            host.Follow(level.Map(n => n > 5), isHigh => seen.Add($"{isHigh} {other.Value}"));
            level.Value = 2;
            Seen();
            yield return null;
            Seen("2", "False 10");
            level.Value = 3;
            level.Value = 4;
            Seen();
            Collect();
            yield return null;
            Seen("4");
            other.Value = 20;
            yield return null;
            Seen();
            level.Value = 6;
            yield return null;
            Seen("6", "True 20");
        }

        void Seen(params string[] expected)
        {
            Check.Lines(expected, seen);
            seen.Clear();
        }
    }

    public static void Follow_may_set_what_it_follows()
    {
        var seen = new List<string>();
        Run(Follows);
        Check.Lines(["0", "1", "2", "3"], seen);

        IEnumerable Follows(Ui ui)
        {
            var level = ui.State(0);
            ui.Window().Child(ui.NativeHost().Follow(level, n =>
            {
                seen.Add($"{n}");
                level.Value = Math.Min(n + 1, 3);
            }));
            yield return null;
        }
    }

    public static void Follow_ends_with_the_node()
    {
        var seen = new List<string>();
        Run(Follows);
        Check.Lines(["0", "1", "2", "last 3"], seen);

        IEnumerable Follows(Ui ui)
        {
            var (level, column) = (ui.State(0), ui.Column());
            ui.Window().Child(column);
            // In no window so far.
            var host = ui.NativeHost().Follow(level, n => seen.Add($"{n}"));
            yield return null;
            column.Child(host.Visible(false));
            level.Value = 1;
            yield return null;
            host.Detach();
            level.Value = 2;
            yield return null;
            level.Value = 3;
            host.Destroy();
            yield return null;
            var last = ui.NativeHost();
            last.Follow(level, n =>
            {
                last.Destroy();
                level.Value = 4;
                seen.Add($"last {n}");
            });
            yield return null;
            level.Value = 5;
            yield return null;
        }
    }

    public static void Follow_refuses_what_it_cannot_follow()
    {
        State<int>? ended = null;
        new App(Id).Run(ui =>
        {
            ended = ui.State(1);
            ui.Window();
            ui.Quit();
        });
        var (first, seen) = (0, 0);
        var errors = new List<Exception>();
        Run(Refuses, errors.Add);
        Check.Equal(0, seen);
        Check.Lines(
            [
                "NativeHost.Follow: the node was destroyed",
                "NativeHost.Follow: takes a signal, not null",
                "NativeHost.Follow: takes a function, not null",
                "NativeHost.Follow: this belongs to an application that has ended",
                "NativeHost.Follow: this is another thread than that of the application: "
                    + "use Ui.Post",
            ],
            errors.Select(Without));
        Check.Lines(
            Enumerable.Range(0, 5).Select(at => $"NativeHost.Follow {at}"), Places(errors, first));

        IEnumerable Refuses(Ui ui)
        {
            void Never(int value) => seen++;
            var level = ui.State(2);
            var (host, gone) = (ui.NativeHost(), ui.NativeHost());
            gone.Destroy();
            ui.Window().Child(host);
            yield return null;
            first = Line(1);
            gone.Follow(level, Never);
            host.Follow((State<int>)null!, Never);
            host.Follow(level, (Action<int>)null!);
            host.Follow(ended!, Never);
            OnThread(() => host.Follow(level, Never));
            yield return Until(() => errors.Count == 5);
        }
    }

    public static void Follow_takes_a_signal_that_could_not_be_made()
    {
        State<int>? ended = null;
        new App(Id).Run(ui =>
        {
            ended = ui.State(1);
            ui.Window();
            ui.Quit();
        });
        var seen = new List<string>();
        var errors = new List<Exception>();
        Run(Follows, errors.Add);
        Check.Lines(["sum 3"], seen);
        // Those of the signals alone.
        Check.Lines(["Signal.Combine", "Signal.Map"],
            errors.Select(error => ((NativaneException)error).Method));

        IEnumerable Follows(Ui ui)
        {
            var level = ui.State(2);
            var host = ui.NativeHost();
            ui.Window().Child(host);
            yield return null;
            // It never changes, but has a value.
            host.Follow(level.Combine(ended!, (a, b) => a + b), sum => seen.Add($"sum {sum}"));
            // This has none.
            host.Follow(level.Map((Func<int, int>)null!), _ => seen.Add("not made"));
            yield return null;
            level.Value = 3;
            yield return null;
        }
    }

    public static void A_node_that_could_not_be_made_is_one_error()
    {
        var errors = new List<Exception>();
        Run(Uses, errors.Add);
        Check.Lines(
            ["Ui.NativeHost", "Ui.Window"],
            errors.Select(error => ((NativaneException)error).Method));

        IEnumerable Uses(Ui ui)
        {
            NativeHost? host = null;
            Window? window = null;
            ui.Window();
            yield return null;
            OnThread(() => (host, window) = (ui.NativeHost(), ui.Window()));
            host!.Follow(ui.State(1), _ => { }).Follow(ui.State(1), (Action<int>)null!)
                .Parts(() => []).Parts(null!);
            GtkExtensions.Content(host, 0);
            GtkExtensions.RemoveContent(host);
            Check.Equal(0, GtkExtensions.Widget(window!));
            yield return Until(() => errors.Count >= 2);
        }
    }

    public static void Errors_of_a_follower_have_the_line_of_Follow()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Fails, errors.Add);
        Check.Lines(
            ["NativeHost.Follow 0", "NativeHost.Follow 1", "NativeHost.Follow 0",
                "NativeHost.Follow 1"],
            Places(errors, first));
        Check.That(errors.All(error => error.InnerException is TimeoutException));

        IEnumerable Fails(Ui ui)
        {
            var level = ui.State(0);
            var host = ui.NativeHost();
            ui.Window().Child(host);
            first = Line(1);
            host.Follow(level, _ => throw new TimeoutException());
            host.Follow(level, async _ => await Late());
            yield return null;
            yield return Until(() => errors.Count == 2);
            // It is called again all the same.
            level.Value = 1;
            yield return Until(() => errors.Count == 4);
        }

        static async Task Late()
        {
            await Task.Yield();
            throw new TimeoutException();
        }
    }

    // Who keeps a state keeps no function of an application that has ended.
    public static void Nothing_is_left_of_a_follower_after_the_node()
    {
        WeakReference? held = null;
        Run(Follows);

        IEnumerable Follows(Ui ui)
        {
            var level = ui.State(0);
            var host = ui.NativeHost();
            ui.Window().Child(host);
            held = Follow(host, level);
            yield return null;
            Collect();
            Check.That(held.IsAlive);
            host.Destroy();
            yield return UntilCollected(() => !held.IsAlive);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Follow(NativeHost host, State<int> level)
        {
            var seen = new List<int>();
            host.Follow(level, seen.Add);
            return new WeakReference(seen);
        }
    }

    public static void Parts_are_asked_for_when_somebody_looks()
    {
        Run(Looks);

        IEnumerable Looks(Ui ui)
        {
            var (clicked, wide, asked) = (new List<string>(), ui.State(20), 0);
            IEnumerable<Part> Tell()
            {
                asked++;
                yield return new("a", "W\u00f6rter", new(0, 0, wide.Value, 10));
                yield return new("b", "", new(X: 20.5, Y: 0, Width: 20, Height: 10));
            }
            var host = ui.NativeHost();
            ui.Window().Child(host);
            Check.Equal("nobody tells them", PartsOf(host));
            Check.That(ReferenceEquals(host, host.Parts(Tell).OnClickPart(clicked.Add)));
            yield return null;
            Check.Equal(0, asked);
            Check.Equal("a=W\u00f6rter 0,0,20,10; b= 20.5,0,20,10", PartsOf(host));
            wide.Value = 30;
            Check.Equal("a=W\u00f6rter 0,0,30,10; b= 20.5,0,20,10", PartsOf(host));
            Check.Equal(2, asked);
            Perform(host, "part b");
            yield return null;
            Check.Lines(["b"], clicked);
            host.Parts(() => []);
            Check.Equal("", PartsOf(host));
        }
    }

    public static void Parts_that_are_wrong_are_told_and_left_out()
    {
        var errors = new List<Exception>();
        var first = 0;
        Run(Tells, errors.Add);
        Check.Lines(
            [
                "NativeHost.Parts 0", "NativeHost.Parts 0", "NativeHost.Parts 0",
                "State.Set 5", "NativeHost.Parts 3", "NativeHost.Parts 10", "NativeHost.Parts 12",
                "NativeHost.Parts 14",
            ],
            Places(errors, first));
        Check.Equal("NativeHost.Parts: takes a text, not null", Without(errors[0]));
        Check.Contains("half of a surrogate pair", errors[1].Message);
        Check.Contains("nothing can be changed", errors[3].Message);
        Check.That(errors[4].InnerException is TimeoutException);
        Check.Contains("null in place of parts", errors[6].Message);
        Check.Contains("takes a function, not null", errors[7].Message);

        IEnumerable Tells(Ui ui)
        {
            var (state, here) = (ui.State(0), new Rect(0, 0, 1, 1));
            Part[] all = [new(null!, "", here), new("a", "\ud800", here), default, new("e", "", here)];
            var host = ui.NativeHost();
            ui.Window().Child(host);
            first = Line(1);
            host.Parts(() => all);
            yield return null;
            Check.Equal("e= 0,0,1,1", Looks());
            host.Parts(() =>
            {
                state.Set(1);
                throw new TimeoutException();
            });
            Check.Equal("", Looks());
            // Not even those from before it fails.
            host.Parts(Half);
            Check.Equal("", Looks());
            host.Parts(() => null!);
            Check.Equal("", Looks());
            host.Parts((Func<IEnumerable<Part>>)null!);
            yield return Until(() => errors.Count == 8);

            IEnumerable<Part> Half()
            {
                yield return new("half", "", here);
                throw new TimeoutException();
            }

            string Looks()
            {
                // Nobody is told while the library asks.
                var before = errors.Count;
                var parts = PartsOf(host);
                Check.Equal(before, errors.Count);
                return parts;
            }
        }
    }

    [Only(Platform.Headless)]
    public static void Without_a_screen_there_is_no_place_for_a_widget()
    {
        const string why = "the backend does not have the capability \"native_host\"";
        var first = 0;
        var errors = Wrong(ui =>
        {
            var host = ui.NativeHost();
            var window = ui.Window().Child(host);
            first = Line(1);
            GtkExtensions.Content(host, 5);
            GtkExtensions.RemoveContent(host);
            Check.Equal(0, GtkExtensions.Widget(window));
            Win32Extensions.Content(host, 5);
            Win32Extensions.RemoveContent(host);
            Check.Equal(0, Win32Extensions.Widget(window));
            Check.Equal(0, ui.Control("Edit", "", 0, 10, 10));
            AppKitExtensions.Content(host, 5);
            AppKitExtensions.RemoveContent(host);
            Check.Equal(0, AppKitExtensions.Widget(window));
        });
        string[] host = ["NativeHost.Content", "NativeHost.RemoveContent", "Window.Widget"];
        string[] methods = [.. host, .. host, "Ui.Control", .. host];
        Check.Lines(methods.Select((method, at) => $"{method} {at}"), Places(errors, first));
        Check.That(errors.All(error => ((NativaneException)error).Reason == why));
        Check.Equal(default, Sizes.Of(5));
    }
}
