// The example in a session with a scale of 150 %.
using System;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using static Nativane.Tests.Win32Program;
using static Nativane.Tests.Within;

namespace Nativane.Tests;

internal static partial class ScaleTests
{
    public static void The_example_grows_with_the_scale()
    {
        // It changes the screen, so it is not for a computer that somebody works at. With one scale
        // for all monitors Windows enlarges the picture, and the program has nothing to do.
        if (Environment.GetEnvironmentVariable("CI") is null || Awareness == 1)
        {
            return;
        }
        try
        {
            // Windows offers this scale only on a screen that is large enough.
            Resize(1920, 1080);
            Scale(2);
            // Windows tells it a process at the start.
            using var process = Process.Start(new ProcessStartInfo(Environment.ProcessPath!, "scaled")
            {
                RedirectStandardError = true,
            })!;
            var errors = process.StandardError.ReadToEnd();
            process.WaitForExit();
            Check.Equal("", errors);
            Check.Equal(0, process.ExitCode);
        }
        finally
        {
            Scale(0);
            // That of before.
            _ = ChangeDisplaySettingsW(0, 0);
        }
    }

    // What the process does that begins with this scale.
    internal static int Scaled()
    {
        var form = new FormsProgram();
        FormsTests.Run(form, async () =>
        {
            await Until(() => Find(form.Handle, "Edit") != 0);
            Check.Equal(144u, GetDpiForSystem());
            Check.Equal(144u, GetDpiForWindow(form.Handle));
            var list = form.Controls.OfType<ListBox>().Single();
            Check.That(Math.Abs(list.Width - 240) <= 3, $"the list is {list.Width} wide");
            Check.That(Math.Abs(form.Width - 840) <= 20, $"{form.Width} wide");
            Check.That(Math.Abs(form.Height - 480) <= 30, $"{form.Height} high");
        });
        return 0;
    }

    private static unsafe void Resize(uint width, uint height)
    {
        // A DEVMODEW, with dmSize, dmFields, dmPelsWidth and dmPelsHeight.
        var mode = stackalloc byte[220];
        new Span<byte>(mode, 220).Clear();
        *(ushort*)(mode + 68) = 220;
        *(uint*)(mode + 72) = 0x00180000;
        *(uint*)(mode + 172) = width;
        *(uint*)(mode + 176) = height;
        Check.Equal(0, ChangeDisplaySettingsW((nint)mode, 0));
    }

    // In steps from the scale that Windows recommends, as the settings of Windows do it, with
    // SPI_SETLOGICALDPIOVERRIDE, which has no documentation.
    private static void Scale(int steps) =>
        Check.That(SystemParametersInfoW(0x009F, steps, 0, 1) != 0);

    [LibraryImport("user32")]
    private static partial uint GetDpiForSystem();

    [LibraryImport("user32")]
    private static partial int ChangeDisplaySettingsW(nint mode, uint flags);

    [LibraryImport("user32")]
    private static partial int SystemParametersInfoW(uint what, int value, nint data, uint flags);
}
