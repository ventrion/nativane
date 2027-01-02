// A page of Nativane in a program of Windows Forms.
using System;
using System.Drawing;
using System.Runtime.ExceptionServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Nativane.Win32;
using static Nativane.Tests.Win32Program;
using static Nativane.Tests.Within;

namespace Nativane.Tests;

internal static class FormsTests
{
    // Shows a form, and closes it after the steps, which are in a handler of it.
    internal static void Run(Form form, Func<Task> steps)
    {
        ExceptionDispatchInfo? failure = null;
        form.Shown += async (_, _) =>
        {
            try
            {
                await steps();
            }
            catch (Exception e)
            {
                failure = ExceptionDispatchInfo.Capture(e);
            }
            form.Close();
        };
        Application.Run(form);
        failure?.Throw();
    }

    private static (Form Form, FormsPage Place) Around(Page page)
    {
        var place = new FormsPage(page.App, page.Build) { Dock = DockStyle.Fill };
        var form = new Form { Text = "Around", ClientSize = new Size(300, 200) };
        form.Controls.Add(place);
        return (form, place);
    }

    public static void A_page_is_shown_and_has_the_size_of_its_place()
    {
        var page = new Page();
        var (form, place) = Around(page);
        Run(form, async () =>
        {
            await page.Click();
            var field = Find(place.Handle, "Edit");
            Check.That(IsWindowVisible(field) != 0);
            Check.Equal(300, SizeOf(field).Width);
            form.ClientSize = new Size(450, 200);
            await Until(() => SizeOf(field).Width == 450);

            // It is as high as it has to be, also where the form is not.
            var shown = GetParent(Find(place.Handle, "Button"));
            while (GetParent(shown) != place.Handle)
            {
                shown = GetParent(shown);
            }
            Check.Equal((450, 200), SizeOf(shown));
            page.Lines = 40;
            await Until(() => SizeOf(shown).Height > 200);
            Check.Equal(Sizes.Of(shown, 450).LeastHeight, SizeOf(shown).Height);
            page.Lines = 1;
            await Until(() => SizeOf(shown).Height == 200);
        });
        Check.Equal(0, page.Errors.Count);
    }

    public static void An_await_goes_on_with_the_thread_of_the_form()
    {
        var page = new Page();
        var (form, _) = Around(page);
        var own = Environment.CurrentManagedThreadId;
        Run(form, async () =>
        {
            Check.That(SynchronizationContext.Current is WindowsFormsSynchronizationContext);
            var (thread, context) = await page.Waits();
            Check.Equal(own, thread);
            Check.That(context is WindowsFormsSynchronizationContext);
            // And this has gone on here, as a handler of the form.
            Check.Equal(own, Environment.CurrentManagedThreadId);
            // So may what sets a state of the page, without `Post`.
            page.Lines = 2;
            Check.Equal(0, page.Errors.Count);
        });
        Check.Equal(0, page.Errors.Count);
    }

    public static void A_handler_of_the_page_may_open_a_dialog_of_the_program()
    {
        var page = new Page();
        var (form, _) = Around(page);
        var own = Environment.CurrentManagedThreadId;
        Run(form, async () =>
        {
            DialogResult? answer = null;
            await page.Click(() =>
            {
                using var dialog = new Form { Text = "Dialog" };
                dialog.Shown += async (_, _) =>
                {
                    await Task.Delay(1);
                    Check.Equal(own, Environment.CurrentManagedThreadId);
                    dialog.DialogResult = DialogResult.OK;
                };
                answer = dialog.ShowDialog(form);
                return Task.CompletedTask;
            });
            await Until(() => answer is not null);
            Check.Equal(DialogResult.OK, answer);
        });
        Check.Equal(0, page.Errors.Count);
    }

    public static void It_ends_with_the_form_or_before()
    {
        var page = new Page();
        var (form, place) = Around(page);
        Run(form, async () =>
        {
            await page.Click();
            Check.That(place.Running!.IsRunning);
        });
        Check.Equal(1, page.Closed);
        Check.That(!place.Running!.IsRunning);

        var other = new Page();
        (form, place) = Around(other);
        var rest = new TaskCompletionSource<int>();
        Run(form, async () =>
        {
            // What follows an `await` comes to the form after the end, too.
            var gate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            await other.Click(async () =>
            {
                await gate.Task;
                rest.SetResult(Environment.CurrentManagedThreadId);
            });
            place.Running!.Quit();
            Check.Equal(1, other.Closed);
            gate.SetResult();
            Check.Equal(Environment.CurrentManagedThreadId, await rest.Task);
            Check.That(form.Visible);
        });
        Check.Equal(1, other.Closed);
        Check.Equal(0, page.Errors.Count + other.Errors.Count);
    }

    public static void Tab_goes_through_the_page_and_out_again_both_ways()
    {
        var page = new Page();
        var (form, _) = BetweenButtons(page);
        Run(form, async () =>
        {
            await page.Click();
            form.Activate();
            await Comes("Before", Where);
            await Tab(false, "Edit", Where);
            await Tab(false, "Button", Where);
            await Tab(false, "After", Where);
            await Tab(true, "Button", Where);
            await Tab(true, "Edit", Where);
            await Tab(true, "Before", Where);
        });
    }

    // The user clicks into the page, which Windows Forms does not notice.
    public static void Tab_leads_on_from_a_field_that_was_clicked()
    {
        var page = new Page();
        var (form, place) = BetweenButtons(page);
        Run(form, async () =>
        {
            await page.Click();
            form.Activate();
            await Comes("Before", Where);
            SetFocus(Find(place.Handle, "Edit"));
            await Tab(false, "Button", Where);
            await Tab(false, "After", Where);
            SetFocus(Find(place.Handle, "Button"));
            await Tab(true, "Edit", Where);
            await Tab(true, "Before", Where);
        });
    }

    public static void A_field_has_the_focus_again_when_the_user_comes_back()
    {
        var page = new Page();
        var (form, place) = BetweenButtons(page);
        Run(form, async () =>
        {
            await page.Click();
            form.Activate();
            await Comes("Before", Where);
            // Clicked, and then with Tab.
            SetFocus(Find(place.Handle, "Button"));
            await AwayAndBack();
            Check.Equal("Button", Where());
            await Tab(true, "Edit", Where);
            await Tab(false, "Button", Where);
            await AwayAndBack();
            await Comes("Button", Where);
            // But a control of the program keeps it.
            await Tab(false, "After", Where);
            await AwayAndBack();
            await Comes("After", Where);
        });

        async Task AwayAndBack()
        {
            using var other = new Form();
            other.Controls.Add(new System.Windows.Forms.Button { Text = "Other" });
            other.Show();
            other.Activate();
            await Comes("Other", Where);
            form.Activate();
            await Until(() => Form.ActiveForm == form && Where() != "Other");
        }
    }

    // The text of a control of Windows Forms with the focus, or the class of another window.
    private static string Where()
    {
        var focus = GetFocus();
        return Control.FromHandle(focus) is { } control ? control.Text : ClassOf(focus);
    }

    private static (Form Form, FormsPage Place) BetweenButtons(Page page)
    {
        var (form, place) = Around(page);
        var before = new System.Windows.Forms.Button { Text = "Before", Dock = DockStyle.Top };
        var after = new System.Windows.Forms.Button { Text = "After", Dock = DockStyle.Bottom };
        form.Controls.AddRange([before, after]);
        (before.TabIndex, place.TabIndex, after.TabIndex) = (0, 1, 2);
        return (form, place);
    }

    public static void Both_have_the_same_scale()
    {
        var page = new Page();
        var (form, place) = Around(page);
        Run(form, async () =>
        {
            await page.Click();
            var field = Find(place.Handle, "Edit");
            Check.Equal(Awareness, AwarenessOf(form.Handle));
            Check.Equal(Awareness, AwarenessOf(field));
            Check.Equal((uint)form.DeviceDpi, GetDpiForWindow(field));
        });
    }
}
