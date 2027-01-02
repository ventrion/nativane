using System;
using System.Diagnostics;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using Nativane;
using Nativane.AppKit;
using Nativane.Gtk;
using Nativane.Win32;
using static Scenarios;

// What comes from outside the binding: widgets of the platform, and work from another thread,
// as in `platform.rs` of the program in Rust.
internal static partial class Outside
{
    // A widget of the platform in a NativeHost, replaced, given the focus and taken out. The suite
    // does not ask for it without a screen. The program ends soon, so it keeps its references.
    internal static void Content(Ui ui)
    {
        var log = new Log(ui);
        var host = Put(ui.NativeHost().Id("host"), Drawing(ui));
        ui.Window().Id("main").Child(
            ui.Column().Children(
                host,
                Button(ui, log, "replace", () => Put(host, Field(ui))),
                Button(ui, log, "focus", () => host.Focus()),
                Button(ui, log, "remove", () => Remove(host)),
                log.Label()));
    }

    private static nint Drawing(Ui ui) =>
        OperatingSystem.IsWindows() ? ui.Control("Static", "", 0, 100, 20)
        : OperatingSystem.IsMacOS() ? ObjC.New("NSView")
        : gtk_drawing_area_new();

    private static nint Field(Ui ui)
    {
        const uint tabStop = 0x00010000;
        return OperatingSystem.IsWindows() ? ui.Control("Edit", "", tabStop, 100, 20)
            : OperatingSystem.IsMacOS() ? ObjC.New("NSTextField")
            : gtk_entry_new();
    }

    private static NativeHost Put(NativeHost host, nint widget) =>
        OperatingSystem.IsWindows() ? Win32Extensions.Content(host, widget)
        : OperatingSystem.IsMacOS() ? AppKitExtensions.Content(host, widget)
        : GtkExtensions.Content(host, widget);

    private static void Remove(NativeHost host)
    {
        if (OperatingSystem.IsWindows())
        {
            Win32Extensions.RemoveContent(host);
        }
        else if (OperatingSystem.IsMacOS())
        {
            AppKitExtensions.RemoveContent(host);
        }
        else
        {
            GtkExtensions.RemoveContent(host);
        }
    }

    [LibraryImport("libgtk-4.so.1")]
    private static partial nint gtk_drawing_area_new();

    [LibraryImport("libgtk-4.so.1")]
    private static partial nint gtk_entry_new();

    // Another thread hands two texts to that of the application, which appends each to the state
    // that `done` shows.
    internal static void Post(Ui ui)
    {
        var log = new Log(ui);
        var done = ui.State("");
        ui.Window().Id("main").Child(
            ui.Column().Children(
                Button(ui, log, "start", () => Task.Run(() =>
                {
                    foreach (var part in new[] { "one ", "two" })
                    {
                        ui.Post(() => done.Value += part);
                    }
                })),
                ui.Label().Id("done").Text(done),
                log.Label()));
    }

    // `some` posts 500 functions, each of which keeps the application busy for 100 microseconds
    // and adds one to the number that `done` shows. `start` has four threads post such functions
    // without a pause, and returns when 1,100 are waiting. The 1,000th that runs ends the
    // application.
    internal static void Flood(Ui ui)
    {
        var log = new Log(ui);
        var done = ui.State(0);
        var waiting = 0;
        // Only the thread of the application uses it.
        var ran = 0;
        ui.Window().Id("main").Child(
            ui.Column().Children(
                Button(ui, log, "some", () =>
                {
                    foreach (var _ in Enumerable.Range(0, 500))
                    {
                        ui.Post(() =>
                        {
                            Work();
                            done.Value++;
                        });
                    }
                }),
                Button(ui, log, "start", () =>
                {
                    foreach (var _ in Enumerable.Range(0, 4))
                    {
                        new Thread(PostWithoutEnd) { IsBackground = true }.Start();
                    }
                    while (Volatile.Read(ref waiting) < 1_100)
                    {
                        Thread.Yield();
                    }
                }),
                ui.Label().Id("done")
                    .Text(done.Map(number => number.ToString(CultureInfo.InvariantCulture))),
                log.Label()));

        void PostWithoutEnd()
        {
            do
            {
                // Only because of the memory: these are work for two seconds.
                while (Volatile.Read(ref waiting) >= 20_000)
                {
                    Thread.Yield();
                }
                Interlocked.Increment(ref waiting);
            }
            while (ui.Post(Piece));
        }

        void Piece()
        {
            Work();
            Interlocked.Decrement(ref waiting);
            if (++ran == 1_000)
            {
                ui.Quit();
            }
        }

        static void Work()
        {
            var watch = Stopwatch.StartNew();
            while (watch.Elapsed < TimeSpan.FromMicroseconds(100))
            {
            }
        }
    }
}
