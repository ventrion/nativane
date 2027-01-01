// `using Nativane;` beside WPF and Windows Forms: no type is named here, but for the application.
using System.Runtime.InteropServices;
using System.Windows.Interop;
using Nativane;
using Forms = System.Windows.Forms;

static partial class Program
{
    [DllImport("nativane_ffi")] static extern nint nva_win32_window_widget(ulong node);
    [DllImport("user32")] static extern nint SetParent(nint child, nint parent);
    [DllImport("user32")] static extern bool MoveWindow(nint w, int x, int y, int cx, int cy, bool paint);
    [DllImport("user32")] static extern bool ShowWindow(nint w, int how);
    [DllImport("user32")] static extern nint GetThreadDpiAwarenessContext();
    [DllImport("user32")] static extern nint GetWindowDpiAwarenessContext(nint w);
    [DllImport("user32")] static extern int GetAwarenessFromDpiAwarenessContext(nint c);

    static void Main(string[] args)
    {
        new Thread(() => { Thread.Sleep(30000); Console.WriteLine("FAIL too long"); Environment.Exit(3); }) { IsBackground = true }.Start();
        var what = args[0];
        var thread = new Thread(() => { try { Go(what); } catch (Exception e) { Console.WriteLine($"FAIL {what}: {e.GetType().Name}: {e.Message}"); } });
        thread.SetApartmentState(what == "mta" ? ApartmentState.MTA : ApartmentState.STA);
        thread.Start(); thread.Join();
    }

    static string Scale(nint c) => GetAwarenessFromDpiAwarenessContext(c) switch { 0 => "unaware", 1 => "system", 2 => "per monitor", var x => x.ToString() };

    static (nint, Running) Page(Action done)
    {
        nint widget = 0;
        var running = new Nativane.App("org.example.Page").OnError(e => Console.WriteLine("error " + e.Message)).Start(ui =>
        {
            var count = ui.State(0); Nativane.Label label; Nativane.Button load;
            var window = ui.Window().Child(ui.Column().Padding(8).Children(
                label = ui.Label().Text(count.Map(n => $"Count: {n}")),
                load = ui.Button().Text("Load").OnClick(async () =>
                {
                    int here = Environment.CurrentManagedThreadId;
                    await Task.Delay(20);
                    Console.WriteLine($"ok   after an await, {SynchronizationContext.Current?.GetType().Name}, same thread: {here == Environment.CurrentManagedThreadId}");
                    count.Value = 42;
                })));
            widget = nva_win32_window_widget(Handle(window));
            void Wait() { if (label.Property("text").Contains("42")) { Console.WriteLine("ok   " + label.Property("text")); done(); } else Task.Delay(5).ContinueWith(_ => ui.Post(Wait)); }
            Task.Delay(500).ContinueWith(_ => ui.Post(() => { load.Perform("click"); Wait(); }));
        });
        return (widget, running);
    }
    static ulong Handle(Nativane.Window w) => w.NodeHandle;

    static void Go(string what)
    {
        Console.WriteLine($"-- {what}, {Thread.CurrentThread.GetApartmentState()}");
        switch (what)
        {
            case "sta" or "mta":
                new Nativane.App("org.example.Own").Run(ui =>
                {
                    Nativane.Label l; ui.Window().Title("Own").Child(l = ui.Label().Text("x"));
                    ui.Post(() => ui.Post(async () => { Console.WriteLine($"ok   shown, thread {Scale(GetThreadDpiAwarenessContext())}, {l.Property("text")}"); await Task.Delay(50); ui.Quit(); }));
                });
                Console.WriteLine($"ok   ended, thread {Scale(GetThreadDpiAwarenessContext())}");
                break;
            case "forms" or "forms2":
                Forms.Application.SetHighDpiMode(what == "forms" ? Forms.HighDpiMode.SystemAware : Forms.HighDpiMode.PerMonitorV2);
                Forms.Application.EnableVisualStyles();
                var form = new Forms.Form { Text = "Forms", ClientSize = new(300, 200) }; Running? run = null;
                form.Load += (_, _) =>
                {
                    (var w, run) = Page(() => form.Close());
                    Console.WriteLine($"{(SetParent(w, form.Handle) != 0 ? "ok  " : "FAIL")} SetParent: form {Scale(GetWindowDpiAwarenessContext(form.Handle))}, page {Scale(GetWindowDpiAwarenessContext(w))}");
                    MoveWindow(w, 0, 0, 300, 200, true); ShowWindow(w, 5);
                };
                Forms.Application.Run(form); run?.Quit();
                Console.WriteLine("ok   ended"); break;
            case "wpf":
                var app = new System.Windows.Application(); var host = new Host();
                var window = new System.Windows.Window { Title = "WPF", Width = 320, Height = 240, Content = host };
                host.Done = () => window.Close();
                app.DispatcherUnhandledException += (_, e) => { Console.WriteLine("FAIL " + e.Exception.Message); e.Handled = true; window.Close(); };
                app.Run(window); Console.WriteLine("ok   ended"); break;
        }
    }

    sealed class Host : HwndHost
    {
        internal Action Done = () => { }; Running? run;
        protected override HandleRef BuildWindowCore(HandleRef parent)
        {
            (var w, run) = Page(() => Dispatcher.BeginInvoke(Done));
            Console.WriteLine($"{(SetParent(w, parent.Handle) != 0 ? "ok  " : "FAIL")} SetParent: window {Scale(GetWindowDpiAwarenessContext(parent.Handle))}, page {Scale(GetWindowDpiAwarenessContext(w))}");
            return new(this, w);
        }
        protected override void DestroyWindowCore(HandleRef hwnd) => run?.Quit();
    }
}
