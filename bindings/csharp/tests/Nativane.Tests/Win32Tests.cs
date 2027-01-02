// Windows of Win32 in a NativeHost: who owns them, and the errors. And what else is of Windows
// alone: the sizes of an embedded Window, and the apartment of the thread.
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Threading;
using Nativane.Win32;
using static Nativane.Tests.Support;
using static Nativane.Tests.Win32Program;

namespace Nativane.Tests;

internal static class Win32Tests
{
    private const uint TabStop = 0x00010000;

    [Only(Platform.Win32)]
    public static void A_control_is_shown_and_can_be_used_again()
    {
        nint window = 0;
        Run(Shows);
        // It belongs to the application.
        Check.That(DestroyWindow(window) != 0);

        IEnumerable Shows(Ui ui)
        {
            var (first, second) = (ui.NativeHost(), ui.NativeHost());
            ui.Window().Child(ui.Column().Children(first, second));
            window = ui.Control("SysMonthCal32", "", TabStop, 230, 165);
            Check.That(ReferenceEquals(first, first.Content(window)));
            yield return null;
            yield return Until(() => IsWindowVisible(window) != 0);
            first.RemoveContent();
            first.RemoveContent();
            Check.Equal(0, IsWindowVisible(window));
            second.Content(window);
            Check.That(IsWindowVisible(window) != 0);
            second.Destroy();
            yield return null;
            Check.Equal(0, IsWindowVisible(window));
            first.Content(window);
        }
    }

    private static int changes;

    [Only(Platform.Win32)]
    public static unsafe void What_a_control_tells_reaches_the_application()
    {
        Run(Listens);

        static IEnumerable Listens(Ui ui)
        {
            var field = ui.Control("Edit", "Gr\u00fc\u00dfe", TabStop, 100, 20);
            Check.Equal("Gr\u00fc\u00dfe", TextOf(field));
            Listen(field);
            ui.Window().Child(ui.NativeHost().Content(field));
            yield return null;
            Check.Equal(0, changes);
            _ = SetWindowTextW(field, "typed");
            Check.Equal(1, changes);
            Check.That(DestroyWindow(field) != 0);
        }

        static void Listen(nint field) =>
            Check.That(SetWindowSubclass(field, &Told, 1, 0) != 0);
    }

    [UnmanagedCallersOnly]
    private static nint Told(
        nint window, uint message, nint wparam, nint lparam, nint id, nint data)
    {
        // OCM__BASE + WM_COMMAND, and EN_CHANGE in the upper half of the first parameter.
        if (message == 0x2000 + 0x0111 && wparam >> 16 == 0x0300)
        {
            changes++;
        }
        return DefSubclassProc(window, message, wparam, lparam);
    }

    [Only(Platform.Win32)]
    public static void What_is_no_free_window_is_refused()
    {
        var (first, own, used) = (0, NewWindow(), (nint)0);
        var errors = Wrong(ui =>
        {
            var (host, gone) = (ui.NativeHost(), ui.NativeHost());
            used = ui.Control("Static", "", 0, 10, 10);
            ui.Window().Child(host.Content(used));
            gone.Destroy();
            first = Line(1);
            host.Content(0);
            host.Content(3);
            host.Content(own);
            ui.NativeHost().Content(used);
            gone.Content(used);
            gone.RemoveContent();
            Check.Equal(0, ui.Control("NoSuchClass", "", 0, 10, 10));
            Check.Equal(0, ui.Control("Static", null!, 0, 10, 10));
            Check.Equal(0, ui.Control("Static", "", 0, double.NaN, 10));
        });
        string[] methods =
        [
            .. Enumerable.Repeat("NativeHost.Content", 5), "NativeHost.RemoveContent",
            .. Enumerable.Repeat("Ui.Control", 3),
        ];
        Check.Lines(methods.Select((method, at) => $"{method} {at}"), Places(errors, first));
        string[] reasons =
        [
            "the window is NULL", "cannot be hosted", "without the style WS_CHILD",
            "it has a parent already", "the node was destroyed", "the node was destroyed",
            "NoSuchClass", "takes a text, not null", "",
        ];
        foreach (var (reason, error) in reasons.Zip(errors))
        {
            Check.Contains(reason, error.Message);
        }
        Check.That(DestroyWindow(own) != 0 && DestroyWindow(used) != 0);
    }

    // Only Windows asks no window for its size.
    [Only(Platform.Win32)]
    public static void The_program_asks_for_the_size_of_a_page()
    {
        Surroundings.Begin();
        using var around = new Around();
        Button? button = null;
        nint widget = 0;
        var running = new App(Id).Start(ui =>
        {
            button = ui.Button().Text("Save");
            widget = ui.Window().Child(button).Widget();
            around.Put(widget);
        });
        var before = Sizes.Of(widget);
        Check.That(before.LeastWidth > 0 && before.LeastWidth <= before.NaturalWidth);
        Check.That(before.LeastHeight > 0 && before.LeastHeight <= before.NaturalHeight);
        SizeChanges.Clear();
        button!.Text("Save as a name that is much longer than before");
        StartTests.LoopUntil(() => SizeChanges.Contains(widget));
        var after = Sizes.Of(widget);
        Check.That(after.NaturalWidth > before.NaturalWidth);
        Check.Equal(after.LeastWidth, Sizes.Of(widget, 1000).LeastWidth);
        running.Quit();
        Check.Equal(default, Sizes.Of(widget));
        // What is left belongs to the program.
        Check.That(IsWindow(widget) != 0);
    }

    // `Main` without an attribute is in the other apartment than Windows Forms and WPF, whose
    // programs have `[STAThread]`.
    [Only(Platform.Win32)]
    [SupportedOSPlatform("windows")]
    public static void Dialogs_for_files_work_in_both_apartments()
    {
        var file = Path.GetTempFileName();
        foreach (var apartment in new[] { ApartmentState.STA, ApartmentState.MTA })
        {
            var told = new List<string>();
            OnThread(
                () =>
                {
                    Check.Equal(apartment, Thread.CurrentThread.GetApartmentState());
                    Run(Asks);
                },
                thread => thread.SetApartmentState(apartment));
            Check.Lines(["cancelled", file, "saved"], told);

            IEnumerable Asks(Ui ui)
            {
                var window = ui.Window().Child(ui.Label().Text("Around"));
                yield return null;
                ui.OpenDialog().OnCancel(() => told.Add("cancelled")).Open(window);
                // The user cancels it. It does nothing with that while it reads the folder.
                yield return Until(() =>
                {
                    OfClass("#32770").ForEach(dialog => PostMessageW(dialog, 0x0111, 2, 0));
                    return told.Count == 1;
                });
                // That it is gone is known to the application before Windows has destroyed it.
                yield return Until(() => OfClass("#32770").Count == 0);
                var open = ui.OpenDialog().OnConfirm(paths => told.Add(paths[0])).Open(window);
                yield return Until(() => OfClass("#32770").Count > 0);
                Library.Perform(open, $"type {file}");
                yield return Until(() => told.Count == 2);
                yield return Until(() => OfClass("#32770").Count == 0);
                var save = ui.SaveDialog().OnConfirm(async _ =>
                {
                    await System.Threading.Tasks.Task.Yield();
                    Check.Equal(apartment, Thread.CurrentThread.GetApartmentState());
                    told.Add("saved");
                }).Open(window);
                yield return Until(() => OfClass("#32770").Count > 0);
                Library.Perform(save, $"type {file}");
                yield return Until(() => told.Count == 3);
            }
        }
        File.Delete(file);
    }
}
