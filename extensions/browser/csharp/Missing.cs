// What to install where the system lacks the engine, written by hand on what is generated.
using System.Collections.Generic;

namespace Nativane.Browsing;

internal static unsafe partial class Native
{
    static Native()
    {
        const string install = "The browser view needs WebKitGTK 6.0: install libwebkitgtk-6.0-4 on "
            + "Debian and Ubuntu, or webkitgtk6.0 on Fedora";
        // The two libraries of WebKitGTK. The loader names the one that it misses first.
        library.Missing = new Dictionary<string, string>
        {
            ["libwebkitgtk-6.0"] = install,
            ["libjavascriptcoregtk-6.0"] = install,
        };
    }
}
