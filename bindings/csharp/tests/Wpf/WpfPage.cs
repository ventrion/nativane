// A page of Nativane as an element of WPF.
using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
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
    private nint left;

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
        var around = System.Windows.Window.GetWindow(this)!;
        around.Closed += (_, _) => Dispose();
        // The field that has the focus when the user goes to another window gets it back, after WPF
        // has given it to the one that Tab led to first.
        around.Deactivated += (_, _) => left = IsChild(page, GetFocus()) != 0 ? GetFocus() : 0;
        around.Activated += (_, _) => Dispatcher.BeginInvoke(DispatcherPriority.Input, () =>
        {
            if (left != 0 && around.IsActive)
            {
                SetFocus(left);
            }
        });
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

    // WPF knows nothing of the fields in the page. Tab leads to the first of them, or with Shift to
    // the last.
    protected override bool TabIntoCore(TraversalRequest request)
    {
        var isLast = request.FocusNavigationDirection
            is FocusNavigationDirection.Last or FocusNavigationDirection.Previous;
        var first = GetNextDlgTabItem(page, 0, 0);
        // Before the first one comes the last.
        SetFocus(isLast ? GetNextDlgTabItem(page, first, 1) : first);
        return first != 0;
    }

    // Tab goes from field to field, and after the last one to the next element.
    protected override bool TranslateAcceleratorCore(ref MSG message, ModifierKeys modifiers)
    {
        const int keyDown = 0x0100, tab = 0x09;
        if (message.message != keyDown || message.wParam != tab
            || (modifiers & ~ModifierKeys.Shift) != 0)
        {
            return base.TranslateAcceleratorCore(ref message, modifiers);
        }
        var back = modifiers != 0;
        var (from, first) = (GetFocus(), GetNextDlgTabItem(page, 0, 0));
        var next = GetNextDlgTabItem(page, from, back ? 1 : 0);
        if (next == 0 || (back ? from : next) == first)
        {
            return ((IKeyboardInputSink)this).KeyboardInputSite.OnNoMoreTabStops(new(
                back ? FocusNavigationDirection.Previous : FocusNavigationDirection.Next));
        }
        SetFocus(next);
        return true;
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
    private static partial int IsChild(nint window, nint child);

    [LibraryImport("user32")]
    private static partial nint GetFocus();

    [LibraryImport("user32")]
    private static partial nint SetFocus(nint window);

    [LibraryImport("user32")]
    private static partial nint GetNextDlgTabItem(nint window, nint control, int isBackwards);

    [LibraryImport("user32")]
    private static partial int DestroyWindow(nint window);
}
