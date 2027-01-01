// A page of Nativane as an element of WPF.
using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using Nativane;
using Nativane.Win32;

// Shows the Window that `build` makes. The page begins when the element comes into a window, and
// ends with that window: WPF keeps it until `Dispose`, or until the dispatcher ends.
internal sealed partial class WpfPage : HwndHost
{
    private const int Notify = 0x004E;
    private readonly Nativane.App app;
    private readonly Func<Ui, Nativane.Window> build;
    private nint page;

    internal WpfPage(Nativane.App app, Func<Ui, Nativane.Window> build)
    {
        (this.app, this.build) = (app, build);
        // What WPF calls the source is the HWND around.
        PresentationSource.AddSourceChangedHandler(this, (_, change) =>
        {
            (change.OldSource as HwndSource)?.RemoveHook(Listen);
            (change.NewSource as HwndSource)?.AddHook(Listen);
        });
    }

    internal Running? Running { get; private set; }

    protected override HandleRef BuildWindowCore(HandleRef parent)
    {
        Running = app.Start(ui =>
        {
            page = build(ui).Widget();
            SetParent(page, parent.Handle);
        });
        System.Windows.Window.GetWindow(this)!.Closed += (_, _) => Dispose();
        return new HandleRef(this, page);
    }

    protected override void DestroyWindowCore(HandleRef window)
    {
        // Its OnClosed runs here.
        Running?.Quit();
        DestroyWindow(window.Handle);
    }

    protected override Size MeasureOverride(Size room)
    {
        var scale = VisualTreeHelper.GetDpi(this);
        var width = double.IsInfinity(room.Width) ? -1 : (int)(room.Width * scale.DpiScaleX);
        var sizes = Sizes.Of(page, width);
        return new Size(
            Math.Min(room.Width, sizes.NaturalWidth / scale.DpiScaleX),
            Math.Min(room.Height, sizes.NaturalHeight / scale.DpiScaleY));
    }

    // The window around is told when the content needs another size than before.
    private nint Listen(nint window, int message, nint wparam, nint lparam, ref bool isHandled)
    {
        if (message == Notify
            && Marshal.PtrToStructure<Header>(lparam) is { Code: Sizes.SizeChanged } header
            && header.Window == page)
        {
            InvalidateMeasure();
            isHandled = true;
        }
        return 0;
    }

    // The NMHDR with which a WM_NOTIFY begins.
    private readonly record struct Header(nint Window, nint Id, uint Code);

    [LibraryImport("user32")]
    private static partial nint SetParent(nint window, nint parent);

    [LibraryImport("user32")]
    private static partial int DestroyWindow(nint window);
}
