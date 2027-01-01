// A page of Nativane in a program of WPF, and a control of WPF in an interface of Nativane.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Runtime.ExceptionServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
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
        // It was started twice, as it was taken out of the window.
        Check.Equal(2, page.Closed);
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
        HwndSource? source = null;
        Support.Run(Shows);
        source!.Dispose();

        IEnumerable Shows(Ui ui)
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
            // A window for it, as a child of HWND_MESSAGE, with WS_CHILD and WS_TABSTOP.
            source = new HwndSource(new HwndSourceParameters("Inner", 120, 30)
            {
                ParentWindow = -3,
                WindowStyle = 0x40010000,
            })
            {
                RootVisual = button,
            };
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
}
