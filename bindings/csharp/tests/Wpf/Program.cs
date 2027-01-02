using System;
using Nativane.Tests;

internal static class Program
{
    [STAThread]
    private static int Main(string[] words) => Runner.Run(words);
}
