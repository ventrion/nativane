// A page of Nativane in a program of WPF, and a control of WPF in an interface of Nativane.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.ExceptionServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Nativane.Win32;
using static Nativane.Tests.Win32Program;
using static Nativane.Tests.Within;

namespace Nativane.Tests;

internal static class WpfTests
{
    // Shows a window with an element, and closes it after the steps, which are in a handler of it.
    private static void Run(UIElement content, Func<System.Windows.Window, Task> steps)
    {
        ExceptionDispatchInfo? failure = null;
        var window = new System.Windows.Window { Title = "Around", Width = 320, Height = 240, Content = content };
        var loop = new DispatcherFrame();
        window.Loaded += async (_, _) =>
        {
            try
            {
                await steps(window);
            }
            catch (Exception e)
            {
                failure = ExceptionDispatchInfo.Capture(e);
            }
            window.Close();
        };
        window.Closed += (_, _) => loop.Continue = false;
        window.Show();
        Dispatcher.PushFrame(loop);
        failure?.Throw();
    }

    public static void A_page_is_shown_and_has_the_size_of_its_place()
    {
        var page = new Page();
        var place = new WpfPage(page.App, page.Build);
        Run(place, async window =>
        {
            await page.Click();
            var field = Find(place.Handle, "Edit");
            Check.That(IsWindowVisible(field) != 0);
            double Scaled(double length) => length * VisualTreeHelper.GetDpi(window).DpiScaleX;
            await Until(() => SizeOf(place.Handle).Width == (int)Math.Round(Scaled(place.ActualWidth)));
            Check.Equal(SizeOf(place.Handle).Width, SizeOf(field).Width);
            var before = SizeOf(field).Width;
            window.Width += 100;
            await Until(() => SizeOf(field).Width == before + (int)Math.Round(Scaled(100)));

            // Where there is room it has the size that it asks for.
            window.Content = null;
            var panel = new StackPanel();
            panel.Children.Add(place);
            window.Content = panel;
            await page.Click();
            var height = place.ActualHeight;
            Check.That(height > 0 && height < 200);
            page.Lines = 3;
            await Until(() => place.ActualHeight > height);
            Check.Equal(Sizes.Of(place.Handle, SizeOf(place.Handle).Width).NaturalHeight,
                SizeOf(place.Handle).Height);
        });
        Check.Equal(0, page.Errors.Count);
        // WPF keeps it while it is in no window.
        Check.Equal(1, page.Closed);
    }

    public static void An_await_goes_on_with_the_thread_of_the_window()
    {
        var page = new Page();
        var own = Environment.CurrentManagedThreadId;
        Run(new WpfPage(page.App, page.Build), async _ =>
        {
            Check.That(SynchronizationContext.Current is DispatcherSynchronizationContext);
            var (thread, context) = await page.Waits();
            Check.Equal(own, thread);
            Check.That(context is DispatcherSynchronizationContext);
            // And this has gone on here, as a handler of the window.
            Check.Equal(own, Environment.CurrentManagedThreadId);
            page.Lines = 2;
        });
        Check.Equal(0, page.Errors.Count);
    }

    public static void It_ends_with_the_window_or_before()
    {
        var page = new Page();
        var place = new WpfPage(page.App, page.Build);
        Run(place, async _ =>
        {
            await page.Click();
            Check.That(place.Running!.IsRunning);
        });
        Check.Equal(1, page.Closed);
        Check.That(!place.Running!.IsRunning);

        var other = new Page();
        place = new WpfPage(other.App, other.Build);
        Run(place, async window =>
        {
            await other.Click();
            place.Running!.Quit();
            Check.Equal(1, other.Closed);
            Check.That(window.IsVisible);
        });
        Check.Equal(1, other.Closed);
        Check.Equal(0, page.Errors.Count + other.Errors.Count);
    }

    public static void Tab_goes_through_the_page_and_out_again_both_ways()
    {
        var page = new Page();
        var panel = new StackPanel();
        var (before, after) = (new TextBox { Name = "Before" }, new TextBox { Name = "After" });
        panel.Children.Add(before);
        panel.Children.Add(new WpfPage(page.App, page.Build));
        panel.Children.Add(after);
        Run(panel, async window =>
        {
            await page.Click();
            window.Activate();
            before.Focus();
            await Comes("Before", Where);
            await Tab(false, "Edit", Where);
            await Tab(false, "Button", Where);
            await Tab(false, "After", Where);
            await Tab(true, "Button", Where);
            await Tab(true, "Edit", Where);
            await Tab(true, "Before", Where);

            // And it is there again when the user comes back.
            await Tab(false, "Edit", Where);
            await Tab(false, "Button", Where);
            var other = new System.Windows.Window { Content = new TextBox { Name = "Other" } };
            other.Show();
            other.Activate();
            ((TextBox)other.Content).Focus();
            await Comes("Other", Where);
            other.Close();
            window.Activate();
            await Comes("Button", Where);
        });
    }

    // Where a List has the focus, and what is in its row, the library decides with every Tab.
    public static void Tab_finds_the_ends_of_a_page_with_a_list() =>
        AroundList(ui => ui.Column().Align(Align.Stretch).Children(
            ui.TextInput().AccessibleLabel("Name"), ListOf(ui)), ["Edit", "Nativane.List", "Button"]);

    public static void Tab_finds_the_ends_of_a_page_that_is_a_list() =>
        AroundList(ui => ui.Column().Align(Align.Stretch).Children(ListOf(ui)),
            ["Nativane.List", "Button"]);

    private static List ListOf(Ui ui) =>
        ui.List().AccessibleLabel("Tasks").RowHeight(30).Height(90)
            .Records(ui.Records(new[] { "Write" }, task => task), task => ui.Checkbox().Text(task));

    private static void AroundList(Func<Ui, Column> build, string[] stops)
    {
        var panel = new StackPanel();
        var (before, after) = (new TextBox { Name = "Before" }, new TextBox { Name = "After" });
        var place = new WpfPage(
            new App("org.example.Lists"), ui => ui.Window().Child(build(ui)));
        panel.Children.Add(before);
        panel.Children.Add(place);
        panel.Children.Add(after);
        Run(panel, async window =>
        {
            await Until(() => Find(place.Handle, "Button") != 0);
            window.Activate();
            before.Focus();
            await Comes("Before", Where);
            foreach (var stop in stops)
            {
                await Tab(false, stop, Where);
            }
            await Tab(false, "After", Where);
            foreach (var stop in stops.Reverse())
            {
                await Tab(true, stop, Where);
            }
            await Tab(true, "Before", Where);
        });
    }

    // The name of an element with the focus, or the class of another window.
    private static string Where() =>
        HwndSource.FromHwnd(GetFocus()) is null
            ? ClassOf(GetFocus())
            : (Keyboard.FocusedElement as FrameworkElement)?.Name ?? "";

    public static void Both_have_the_same_scale()
    {
        var page = new Page();
        var place = new WpfPage(page.App, page.Build);
        Run(place, async window =>
        {
            await page.Click();
            var field = Find(place.Handle, "Edit");
            var around = new WindowInteropHelper(window).Handle;
            Check.Equal(Awareness, AwarenessOf(around));
            Check.Equal(Awareness, AwarenessOf(field));
            Check.Equal(GetDpiForWindow(around), GetDpiForWindow(field));
            Check.Equal(
                VisualTreeHelper.GetDpi(window).PixelsPerInchX, (double)GetDpiForWindow(field));
        });
    }

    public static void A_control_of_WPF_is_shown_with_the_loop_of_Nativane()
    {
        Support.RunApart(Shows);

        static IEnumerable Shows(Ui ui)
        {
            var (own, threads) = (Environment.CurrentManagedThreadId, new List<int>());
            var clicks = ui.State(0);
            var button = new System.Windows.Controls.Button { Content = "Inner" };
            button.Click += async (_, _) =>
            {
                clicks.Value++;
                await Task.Delay(1);
                threads.Add(Environment.CurrentManagedThreadId);
            };
            using var source = Within(button);
            var label = ui.Label().Text(clicks.Map(n => $"{n}"));
            var host = ui.NativeHost().Content(source.Handle).Follow(
                clicks, n => button.Content = $"Clicked {n} times");
            ui.Window().Child(ui.Column().Children(host, label));
            yield return null;
            yield return Support.Until(() => IsWindowVisible(source.Handle) != 0);
            yield return Support.Until(() => button.IsVisible && button.ActualWidth > 0);
            Check.Equal(120, button.ActualWidth);
            button.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
            yield return Support.Until(() => $"{button.Content}" == "Clicked 1 times");
            Check.Equal("String(\"1\")", Library.Property(label, "text"));
            yield return Support.Until(() => threads.Count == 1);
            Check.Equal(own, threads[0]);
            host.RemoveContent();
            Check.Equal(0, IsWindowVisible(source.Handle));
        }
    }

    public static void One_reads_keys_with_the_loop_of_Nativane()
    {
        Support.RunApart(Types);

        static IEnumerable Types(Ui ui)
        {
            var text = ui.State("");
            var box = new TextBox();
            box.TextChanged += (_, _) => text.Value = box.Text;
            using var source = Within(box);
            var host = ui.NativeHost().Content(source.Handle);
            ui.Window().Child(host);
            yield return null;
            yield return Support.Until(() => box.IsVisible);
            host.Focus();
            yield return Support.Until(() => GetFocus() == source.Handle);
            Check.That(box.Focus());
            // WM_KEYDOWN and WM_KEYUP of the key A.
            Check.That(PostMessageW(source.Handle, 0x0100, 0x41, 0x001E0001) != 0);
            Check.That(PostMessageW(source.Handle, 0x0101, 0x41, unchecked((int)0xC01E0001)) != 0);
            yield return Support.Until(() => text.Value.Length > 0);
            Check.Equal("a", text.Value);
        }
    }

    // A window for an element, as a child of HWND_MESSAGE, with WS_CHILD, WS_VISIBLE and
    // WS_TABSTOP.
    private static HwndSource Within(Visual element)
    {
        var source = new HwndSource(new HwndSourceParameters("Inner", 120, 30)
        {
            ParentWindow = -3,
            WindowStyle = 0x50010000,
        })
        {
            RootVisual = element,
        };
        source.AddHook(SaysWhatItReads);
        return source;
    }

    // The loop of Nativane asks with WM_GETDLGCODE, as `IsDialogMessage` does. WPF gives no answer,
    // and then gets no text.
    private static nint SaysWhatItReads(
        nint window, int message, nint wparam, nint lparam, ref bool isHandled)
    {
        const int arrows = 0x0001, chars = 0x0080;
        if (message != 0x0087)
        {
            return 0;
        }
        isHandled = true;
        return arrows | chars;
    }
}
