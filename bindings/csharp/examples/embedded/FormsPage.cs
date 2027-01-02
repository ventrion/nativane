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
    private nint left;
    private bool isBackwards;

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
        if (FindForm() is { } form)
        {
            form.Deactivate += KeepFocus;
            form.Activated += ReturnFocus;
        }
    }

    protected override void OnHandleDestroyed(EventArgs e)
    {
        if (FindForm() is { } form)
        {
            form.Deactivate -= KeepFocus;
            form.Activated -= ReturnFocus;
        }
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

    // Windows Forms knows nothing of the fields in the page. Tab leads here, and on to the first of
    // them, or with Shift to the last.
    protected override void Select(bool directed, bool forward)
    {
        isBackwards = directed && !forward;
        base.Select(directed, forward);
    }

    protected override void OnGotFocus(EventArgs e)
    {
        base.OnGotFocus(e);
        var first = GetNextDlgTabItem(page, 0, 0);
        // Before the first one comes the last.
        SetFocus(isBackwards ? GetNextDlgTabItem(page, first, 1) : first);
        isBackwards = false;
    }

    // Tab goes from field to field, and after the last one to the next control.
    protected override bool ProcessDialogKey(Keys key)
    {
        if ((key & ~Keys.Shift) != Keys.Tab)
        {
            return base.ProcessDialogKey(key);
        }
        var back = key != Keys.Tab;
        var (from, first) = (GetFocus(), GetNextDlgTabItem(page, 0, 0));
        var next = GetNextDlgTabItem(page, from, back ? 1 : 0);
        if (next == 0 || (back ? from : next) == first)
        {
            return TopLevelControl!.SelectNextControl(this, !back, true, true, true);
        }
        SetFocus(next);
        return true;
    }

    // The field that has the focus when the user goes to another window gets it back.
    private void KeepFocus(object? sender, EventArgs e) =>
        left = IsChild(page, GetFocus()) != 0 ? GetFocus() : 0;

    private void ReturnFocus(object? sender, EventArgs e)
    {
        if (left != 0)
        {
            SetFocus(left);
        }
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
    private static partial int IsChild(nint window, nint child);

    [LibraryImport("user32")]
    private static partial nint GetFocus();

    [LibraryImport("user32")]
    private static partial nint SetFocus(nint window);

    [LibraryImport("user32")]
    private static partial nint GetNextDlgTabItem(nint window, nint control, int isBackwards);
}
// end: control
