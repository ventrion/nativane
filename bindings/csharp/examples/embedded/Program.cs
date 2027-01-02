// A page of an application that exists already: the window and what is around the page are
// the platform's own, and the page "Appearance" comes from Nativane. The program around it is in
// FormsProgram.cs for Windows, with Windows Forms, in AppKitProgram.cs for macOS and in
// GtkProgram.cs for Linux.
using System;

internal static class Program
{
    [STAThread]
    private static void Main()
    {
#if WINDOWS
        FormsProgram.Run();
#else
        if (OperatingSystem.IsMacOS())
        {
            AppKitProgram.Run();
        }
        else
        {
            GtkProgram.Run();
        }
#endif
    }
}
