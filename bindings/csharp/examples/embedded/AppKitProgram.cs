// The program of AppKit around the page.
using System;
using System.Runtime.InteropServices;
using Nativane;
using Nativane.AppKit;
using static ObjC;

internal static unsafe class AppKitProgram
{
    private const int Side = 160;
    internal static readonly nint[] Pages = new nint[2];

    internal static Running? Running { get; private set; }

    internal static void Run()
    {
        // Loads AppKit, whose classes are found by their names.
        NativeLibrary.Load("/System/Library/Frameworks/AppKit.framework/AppKit");
        // The tests of the examples leave the screen to whoever works at the Mac.
        var isInBackground = Environment.GetEnvironmentVariable("NATIVANE_BACKGROUND") is not null;
        var application = Send(Class("NSApplication"), "sharedApplication");
        using (new Pool())
        {
            // NSApplicationActivationPolicyAccessory or that of a usual application.
            _ = Send(application, "setActivationPolicy:", isInBackground ? 1 : 0);
            var target = Send(NewClass(
                "Preferences",
                ("choose:", (nint)(delegate* unmanaged<nint, nint, nint, void>)&Choose, "v@:@"),
                ("applicationShouldTerminateAfterLastWindowClosed:",
                    (nint)(delegate* unmanaged<nint, nint, nint, byte>)&EndsWithWindow, "c@:@")), "new");
            _ = Send(application, "setDelegate:", target);
            var window = Open(target);
            _ = Send(window, "center");
            if (isInBackground)
            {
                _ = Send(window, "orderBack:", 0);
            }
            else
            {
                _ = Send(window, "makeKeyAndOrderFront:", 0);
                _ = Send(application, "activateIgnoringOtherApps:", 1);
            }
        }
        // Ends the process, and the page with it.
        _ = Send(application, "run");
    }

    // The window with its list and its pages.
    internal static nint Open(nint target)
    {
        // With a title, and the buttons to close, to minimize and to resize it.
        var window = NewWindow(new(0, 0, 560, 320), 1 | 2 | 4 | 8);
        _ = Send(window, "setTitle:", Text("Preferences"));
        var content = Send(window, "contentView");
        Pages[0] = Send(Class("NSTextField"), "labelWithString:", Text("A page of AppKit"));
        Place(content, Pages[0]);
        AddAppearance(content);
        AddList(content, target);
        return window;
    }

    // snippet: embedded-appkit
    // Adds the page that Nativane shows, to the right of the list.
    private static void AddAppearance(nint content) =>
        Running = new App("dev.nativane.Embedded").Start(ui =>
        {
            Pages[1] = Page.Appearance(ui).Widget();
            Place(content, Pages[1]);
        });

    private static void Place(nint content, nint page)
    {
        Send(page, "setFrame:", new Rectangle(Side, 0, 560 - Side, 320));
        // It gets wider and higher with the window, and AppKit makes that no smaller than the page
        // needs.
        _ = Send(page, "setAutoresizingMask:", 2 | 16);
        _ = Send(content, "addSubview:", page);
    }
    // end: embedded-appkit

    // A button for each page, of which the second one is chosen.
    private static void AddList(nint content, nint target)
    {
        string[] names = ["General", "Appearance"];
        for (var at = 0; at < names.Length; at++)
        {
            var button = Send(
                Class("NSButton"), "radioButtonWithTitle:target:action:", Text(names[at]), target,
                Selector("choose:"));
            Send(button, "setFrame:", new Rectangle(16, 280 - 28 * at, 130, 20));
            // It stays at the top.
            _ = Send(button, "setAutoresizingMask:", 8);
            _ = Send(button, "setTag:", at);
            _ = Send(button, "setState:", at);
            _ = Send(content, "addSubview:", button);
        }
        Show(1);
    }

    private static void Show(nint chosen)
    {
        for (var at = 0; at < Pages.Length; at++)
        {
            _ = Send(Pages[at], "setHidden:", at == chosen ? 0 : 1);
        }
    }

    [UnmanagedCallersOnly]
    private static void Choose(nint self, nint selector, nint button) => Show(Send(button, "tag"));

    [UnmanagedCallersOnly]
    private static byte EndsWithWindow(nint self, nint selector, nint application) => 1;
}
