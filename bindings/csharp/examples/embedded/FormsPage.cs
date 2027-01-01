// A page of Nativane as a control of Windows Forms.
using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using Nativane;
using Nativane.Win32;

// snippet: control
// Shows the Window that `build` makes. The page begins with the handle of the control, and ends with
// it.
internal sealed partial class FormsPage(Nativane.App app, Func<Ui, Window> build) : Control
{
    private const int Notify = 0x004E;
    private nint page;

    internal Running? Running { get; private set; }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Running = app.Start(ui =>
        {
            page = build(ui).Widget();
            SetParent(page, Handle);
        });
        Arrange();
    }

    protected override void OnHandleDestroyed(EventArgs e)
    {
        // Its OnClosed runs here. What is left of the page goes with the control.
        Running?.Quit();
        base.OnHandleDestroyed(e);
    }

    protected override void OnClientSizeChanged(EventArgs e)
    {
        base.OnClientSizeChanged(e);
        Arrange();
    }

    protected override void WndProc(ref System.Windows.Forms.Message m)
    {
        base.WndProc(ref m);
        // The content needs another size than before.
        if (m.Msg == Notify && Marshal.PtrToStructure<Header>(m.LParam).Code == Sizes.SizeChanged)
        {
            Arrange();
        }
    }

    // Tab leads here, and on into the page.
    protected override void OnGotFocus(EventArgs e)
    {
        base.OnGotFocus(e);
        SetFocus(GetNextDlgTabItem(page, 0, 0));
    }

    private void Arrange()
    {
        // What does not fit is cut off, so the page is never lower than it has to be.
        var (width, height) = (ClientSize.Width, ClientSize.Height);
        MoveWindow(page, 0, 0, width, Math.Max(height, Sizes.Of(page, width).LeastHeight), 1);
    }

    // The NMHDR with which a WM_NOTIFY begins.
    private readonly record struct Header(nint Window, nint Id, uint Code);

    [LibraryImport("user32")]
    private static partial nint SetParent(nint window, nint parent);

    [LibraryImport("user32")]
    private static partial int MoveWindow(
        nint window, int x, int y, int width, int height, int repaints);

    [LibraryImport("user32")]
    private static partial nint SetFocus(nint window);

    [LibraryImport("user32")]
    private static partial nint GetNextDlgTabItem(nint window, nint control, int isBackwards);
}
// end: control
