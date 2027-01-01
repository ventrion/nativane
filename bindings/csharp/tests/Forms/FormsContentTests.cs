// A control of Windows Forms in an interface of Nativane.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Nativane.Win32;
using static Nativane.Tests.Support;
using static Nativane.Tests.Win32Program;

namespace Nativane.Tests;

internal static class FormsContentTests
{
    private const int MessageOnly = -3;

    public static void A_control_is_shown_with_the_loop_of_Nativane()
    {
        RunApart(Shows);

        IEnumerable Shows(Ui ui)
        {
            using var box = new TextBox { Text = "first", Width = 120 };
            var (own, threads) = (Environment.CurrentManagedThreadId, new List<int>());
            var text = ui.State("first");
            // What Windows Forms calls is in the loop of Nativane, so this is its context.
            box.TextChanged += async (_, _) =>
            {
                text.Value = box.Text;
                await Task.Delay(1);
                threads.Add(Environment.CurrentManagedThreadId);
            };
            SetParent(box.Handle, MessageOnly);
            var host = ui.NativeHost().Content(box.Handle).Follow(text, value => box.Text = value);
            ui.Window().Child(ui.Column().Children(ui.Button().Text("Before"), host));
            yield return null;
            yield return Until(() => IsWindowVisible(box.Handle) != 0);
            Check.That(SynchronizationContext.Current is not WindowsFormsSynchronizationContext);
            Check.Equal(SizeOf(box.Handle).Width, box.Width);
            text.Value = "second";
            yield return Until(() => box.Text == "second" && threads.Count == 1);
            box.Text = "third";
            Check.Equal("third", text.Value);
            yield return Until(() => threads.Count == 2);
            Check.That(threads.TrueForAll(thread => thread == own));
            // What a control posts comes, too.
            var hasCome = false;
            box.BeginInvoke(() => hasCome = true);
            yield return Until(() => hasCome);
            host.Focus();
            yield return Until(() => box.Focused);
            host.RemoveContent();
            Check.Equal(0, IsWindowVisible(box.Handle));
            host.Content(box.Handle);
            Check.That(IsWindowVisible(box.Handle) != 0);
        }
    }

    public static void One_that_Windows_Forms_has_put_away_is_refused()
    {
        OnThread(
            () =>
            {
                using var box = new TextBox();
                var error = Wrong(
                    ui => ui.Window().Child(ui.NativeHost().Content(box.Handle)))[0];
                Check.Contains("it has a parent already", error.Message);
            },
            thread => thread.SetApartmentState(ApartmentState.STA));
    }

    public static void A_control_is_in_a_page_in_a_form()
    {
        using var inner = new System.Windows.Forms.Button { Text = "Inner" };
        var clicks = 0;
        inner.Click += (_, _) => clicks++;
        var errors = new List<NativaneException>();
        var place = new FormsPage(new App(Id).OnError(errors.Add), ui =>
        {
            SetParent(inner.Handle, MessageOnly);
            return ui.Window().Child(ui.NativeHost().Content(inner.Handle));
        })
        {
            Dock = DockStyle.Fill,
        };
        var form = new Form();
        form.Controls.Add(place);
        FormsTests.Run(form, async () =>
        {
            await Within.Until(() => IsWindowVisible(inner.Handle) != 0);
            inner.PerformClick();
            Check.Equal(1, clicks);
        });
        Check.Equal(0, errors.Count);
        // It belongs to the program.
        Check.That(IsWindow(inner.Handle) != 0);
    }
}
