// What the reference shows of AppKit, for HostedTests.cs.
using System.Runtime.InteropServices;
using Nativane.AppKit;

namespace Nativane.Tests;

// snippet: appkit
internal static partial class HostedAppKit
{
    internal static NativeHost Date(Ui ui)
    {
        var picker = Send(Class("NSDatePicker"), Selector("new"));
        var host = ui.NativeHost().Id("date").Content(picker);
        // The host keeps it now.
        Send(picker, Selector("release"));
        return host;
    }

    private const string Library = "/usr/lib/libobjc.A.dylib";

    [LibraryImport(Library, EntryPoint = "objc_getClass", StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint Class(string name);

    [LibraryImport(
        Library, EntryPoint = "sel_registerName", StringMarshalling = StringMarshalling.Utf8)]
    private static partial nint Selector(string name);

    // For a method without arguments.
    [LibraryImport(Library, EntryPoint = "objc_msgSend")]
    private static partial nint Send(nint to, nint selector);
}
// end: appkit
