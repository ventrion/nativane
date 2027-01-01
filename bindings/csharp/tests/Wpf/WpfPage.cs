// A page of Nativane as an element of WPF.
using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using Nativane;
using Nativane.Win32;

// Shows the Window that `build` makes. The page begins when the element comes into a window, and
// ends when it leaves that.
internal sealed partial class WpfPage(Nativane.App app, Func<Ui, Nativane.Window> build) : HwndHost
{
    private const int Notify = 0x004E;
    private nint page;
    private HwndSource? around;

    internal Running? Running { get; private set; }

    protected override HandleRef BuildWindowCore(HandleRef parent)
    {
        Running = app.Start(ui =>
        {
            page = build(ui).Widget();
            SetParent(page, parent.Handle);
        });
        around = HwndSource.FromHwnd(parent.Handle);
        around?.AddHook(Listen);
        return new HandleRef(this, page);
    }

    protected override void DestroyWindowCore(HandleRef window)
    {
        around?.RemoveHook(Listen);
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
