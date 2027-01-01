using System;
using System.Diagnostics;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using Nativane;
using Nativane.Gtk;
using static Scenarios;

// What comes from outside the binding: widgets of the platform, and work from another thread,
// as in `platform.rs` of the program in Rust.
internal static partial class Outside
{
    // A widget of GTK in a NativeHost, replaced, given the focus and taken out. The suite does
    // not ask for it without a screen.
    internal static void Content(Ui ui)
    {
        var log = new Log(ui);
        var host = ui.NativeHost().Id("host").Content(gtk_drawing_area_new());
        ui.Window().Id("main").Child(
            ui.Column().Children(
                host,
                Button(ui, log, "replace", () => host.Content(gtk_entry_new())),
                Button(ui, log, "focus", () => host.Focus()),
                Button(ui, log, "remove", () => host.RemoveContent()),
                log.Label()));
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
