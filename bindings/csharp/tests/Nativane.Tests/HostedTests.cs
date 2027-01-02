// The widgets of the platform in the skill for coding agents, as in ReferenceTests.cs. As an
// application does it: a file for each platform has the part that is of it.
using System.Collections;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class HostedTests
{
    [Only(Platform.Gtk)]
    public static void A_scale_of_GTK_and_a_state()
    {
        Run(Shows);

        static IEnumerable Shows(Ui ui)
        {
            var volume = ui.State(50.0);
            var host = HostedGtk.Volume(ui, volume);
            ui.Window().Child(host);
            yield return null;
            // The scale ends at 100, so this has gone into it and come back.
            volume.Value = 130;
            yield return Until(() => volume.Value == 100);
        }
    }

    [Only(Platform.Win32)]
    public static void A_calendar_of_Windows()
    {
        Run(ShowsCalendar);

        static IEnumerable ShowsCalendar(Ui ui)
        {
            ui.Window().Child(HostedWin32.Calendar(ui));
            yield return null;
        }
    }

    [Only(Platform.AppKit)]
    public static void A_date_picker_of_AppKit()
    {
        Run(ShowsPicker);

        static IEnumerable ShowsPicker(Ui ui)
        {
            ui.Window().Child(HostedAppKit.Date(ui));
            yield return null;
        }
    }

    public static void A_host_without_a_widget()
    {
        Run(Shows);

        static IEnumerable Shows(Ui ui)
        {
            ui.Window().Child(Video(ui));
            yield return null;
        }
    }

    private static NativeHost Video(Ui ui)
    {
        // snippet: NativeHost
        // A widget may ask for little space, so say what it gets. `Content` puts one in, see
        // "Widgets of the platform". Without one the host keeps its place, and is empty.
        var video = ui.NativeHost().Id("video").AccessibleLabel("Video").Width(320).Height(180);
        // end: NativeHost
        return video;
    }
}
