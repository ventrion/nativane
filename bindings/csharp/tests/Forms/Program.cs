using System;
using System.Windows.Forms;
using Nativane.Tests;

internal static class Program
{
    [STAThread]
    private static int Main(string[] words)
    {
        if (words is ["alone"])
        {
            return ConsoleTests.Alone();
        }
#if PER_MONITOR
        Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
#else
        Application.SetHighDpiMode(HighDpiMode.SystemAware);
#endif
        Application.EnableVisualStyles();
        return Runner.Run(words);
    }
}
