// What the reference shows of Win32, for HostedTests.cs.
using Nativane.Win32;

namespace Nativane.Tests;

// snippet: win32
internal static class HostedWin32
{
    private const uint TabStop = 0x00010000;

    internal static NativeHost Calendar(Ui ui)
    {
        // The name of its class, its text, its styles, and its natural size.
        var calendar = ui.Control("SysMonthCal32", "", TabStop, 230, 165);
        return ui.NativeHost().Id("date").Content(calendar);
    }
}
// end: win32
