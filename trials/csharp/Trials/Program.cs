using System.Diagnostics;
using Nativane;

var failed = 0;
void Check(string what, bool ok, object? seen = null) { Console.WriteLine($"{(ok ? "ok  " : "FAIL")} {what}{(seen is null ? "" : $"  [{seen}]")}"); if (!ok) failed++; }
var only = args.FirstOrDefault();
void Trial(string name, Action f) { if (only is null || only == name) { Console.WriteLine($"-- {name}"); f(); } }
int id = 0; App New() => new($"org.example.Trial{++id}");
// Lets the application run until a condition holds: from a thread of its own, as a user would.
void After(Ui ui, Func<bool> done, Action then, int ms = 5000)
{
    var clock = Stopwatch.StartNew();
    void Look() { if (done() || clock.ElapsedMilliseconds > ms) then(); else Task.Delay(2).ContinueWith(_ => ui.Post(Look)); }
    ui.Post(Look);
}

void Shown(Ui ui, Action f) => ui.Post(() => ui.Post(f));
new Thread(() => { Thread.Sleep(60000); Console.WriteLine("FAIL too long"); Environment.Exit(3); }) { IsBackground = true }.Start();

Trial("counter", () =>
{
    New().Run(ui =>
    {
        var count = ui.State(0); Label label; Button add;
        ui.Window().Title("Counter").Width(280).Child(ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            label = ui.Label().Text(count.Map(n => $"Count: {n}")),
            add = ui.Button().Text("Add").OnClick(() => count.Value++)));
        Shown(ui, () => { add.Perform("click"); add.Perform("click"); After(ui, () => count.Value == 2, () => { ui.Post(() => { Check("two clicks, and the label follows", label.Property("text").Contains("Count: 2"), label.Property("text")); ui.Quit(); }); }); });
    });
});

Trial("form", () =>
{
    New().Run(ui =>
    {
        var name = ui.State(""); var ok = ui.State(false); TextInput input; Checkbox box; Button send;
        ui.Window().Child(ui.Column().Children(
            input = ui.TextInput().Value(name).OnChange(name.Set),
            box = ui.Checkbox().Checked(ok).OnChange(ok.Set),
            send = ui.Button().Enabled(name.Combine(ok, (n, o) => n != "" && o))));
        Shown(ui, () =>
        {
            input.Perform("type Zoë 🎉"); box.Perform("toggle");
            After(ui, () => ok.Value, () => ui.Post(() => { Check("text and truth arrive, OnChange(name.Set) compiles", name.Value == "Zoë 🎉" && ok.Value, name.Value); Check("the button follows both", send.Property("enabled").Contains("true"), send.Property("enabled")); ui.Quit(); }));
        });
    });
});

Trial("errors", () =>
{
    try
    {
        New().Run(ui => {
            ui.Window().Child(ui.Column().Gap(-1)          // line 52
                .Padding(-2).Children(ui.Label().Text("half \ud83d")));
        });
        Check("refused", false);
    }
    catch (InterfaceException e) { Check("all three with their lines", e.InnerExceptions.Count == 3, string.Join(" | ", e.InnerExceptions.Select(x => x.Message))); }
    try { New().Run(ui => { if (ui is not null) throw new FileNotFoundException("settings"); }); } catch (FileNotFoundException e) { Check("an exception of the building comes out of Run as it is", e.StackTrace!.Contains("Program.cs")); }
    var list = new List<Exception>();
    New().OnError(list.Add).Run(ui =>
    {
        var s = ui.State(1); Button b; Button c; var other = ui.State(5);
        var bad = s.Map(n => n == 2 ? throw new Exception("no two") : n + (n == 3 ? other.Value : 0));
        ui.Window().Child(ui.Row().Children(b = ui.Button().OnClick(() => throw new Exception("no luck")), c = ui.Button().OnClick(() => s.Value++), ui.Label().Text(bad.Map(x => x.ToString()))));
        Shown(ui, () => { b.Perform("click"); c.Perform("click"); ui.Post(() => { c.Perform("click"); ui.Post(() => ui.Post(ui.Quit)); }); });
    });
    Check("a handler and a computation that fail, and a signal that is no input", list.Count == 3, string.Join(" | ", list.Select(x => x.Message)));
});

Trial("async", () =>
{
    var ui0 = (Ui?)null; var list = new List<string>(); int main = Environment.CurrentManagedThreadId;
    New().OnError(e => list.Add(e.Message)).Run(ui =>
    {
        ui0 = ui; var s = ui.State(0); int done = 0; var log = new List<string>();
        Button a, b, c, d, e, f, g;
        async void Old() { await Task.Delay(1); done++; throw new Exception("async void"); }
        ui.Window().Child(ui.Row().Children(
            a = ui.Button().OnClick(async () => { await Task.Delay(5); log.Add($"a {Environment.CurrentManagedThreadId == main}"); s.Value = 1; done++; }),
            b = ui.Button().OnClick(async () => { await Task.Delay(5).ConfigureAwait(false); log.Add($"b {Environment.CurrentManagedThreadId == main}"); s.Value = 2; Interlocked.Increment(ref done); }),
            c = ui.Button().OnClick(async () => { await Task.Delay(1); done++; throw new Exception("after await"); }),
            d = ui.Button().OnClick(Old),
            e = ui.Button().OnClick(async () => { done++; await Task.Delay(1, new CancellationToken(true)); }),
            f = ui.Button().OnClick(async () => { await Task.Run(async () => { await Task.Delay(1); }); await Task.Yield(); log.Add($"f {Environment.CurrentManagedThreadId == main}"); done++; }),
            g = ui.Button().OnClick(async () => { await Library(); log.Add($"g {Environment.CurrentManagedThreadId == main}"); done++; })));
        static async Task Library() => await Task.Delay(1).ConfigureAwait(false);
        Shown(ui, () => { foreach (var x in new[] { a, b, c, d, e, f, g }) x.Perform("click"); });
        After(ui, () => Volatile.Read(ref done) == 7 && list.Count >= 4, () => { Check("who is back on the thread of the application", log.Order().SequenceEqual(["a True", "b False", "f True", "g True"]), string.Join(", ", log.Order())); Check("the state that was set from another thread is unchanged", s.Value != 2, s.Value); ui.Quit(); }, 3000);
    });
    Check("four errors: another thread, after an await, async void, cancelled", list.Count == 4, string.Join(" | ", list));
    Check("the context of before is back", SynchronizationContext.Current is null);
});

Trial("end", () =>
{
    var gate = new TaskCompletionSource(); var ran = new ManualResetEventSlim(); var second = false; State<int>? s = null;
    New().Run(ui =>
    {
        s = ui.State(0); Button b;
        ui.Window().Child(b = ui.Button().OnClick(async () => { try { await gate.Task; second = true; s.Value = 9; } finally { ran.Set(); } }));
        Shown(ui, () => { b.Perform("click"); ui.Post(ui.Quit); });
    });
    var dropped = true; var told = false;
    New().OnError(_ => told = true).Run(ui => { Button b; ui.Window().Child(b = ui.Button().OnClick(async () => { ui.Quit(); ui.Post(() => dropped = false); await gate.Task; throw new Exception("after the end"); })); Shown(ui, () => b.Perform("click")); });
    gate.SetResult(); Thread.Sleep(200);
    Check("a function that was posted before the end is dropped, and a later error is printed", dropped && !told);
    Check("what follows an await runs after the end too, with its finally, and changes nothing", ran.Wait(2000) && second && s!.Value == 0);
});

Trial("garbage", () =>
{
    foreach (var strong in new[] { true, false })
    {
        Ui.Strong = strong;
        New().Run(ui =>
        {
            var s = ui.State(0); Button b; int made = 0;
            ui.Window().Child(b = ui.Button());
            void Make(int n) { for (int i = 0; i < n; i++) { Signal<int>? kept = null; Action use = () => GC.KeepAlive(kept); int f = i; kept = s.Map(x => x * f); made++; } }
            var clock = Stopwatch.StartNew();
            Make(20000); var t = clock.ElapsedMilliseconds;
            int alive = Node.HandlesAlive;
            async Task Wait() { for (int i = 0; i < 20 && ui.Collected < 20000; i++) { GC.Collect(); GC.WaitForPendingFinalizers(); await Task.Delay(10); } }
            b.OnClick(async () => { await Wait(); Check(strong ? "with a strong reference nothing is released" : "with a weak one 20,000 signals are released by finalizers", strong ? ui.Collected < 100 : ui.Collected >= 19990, $"{ui.Collected} released, handles {alive} -> {Node.HandlesAlive}, made in {t} ms"); s.Value = 1; ui.Quit(); });
            Shown(ui, () => b.Perform("click"));
        });
        Check("after the end the library holds nothing", Node.HandlesAlive == 0, Node.HandlesAlive);
    }
    Ui.Strong = false;
});

Trial("kept", () =>
{
    New().Run(ui =>
    {
        var s = ui.State(0); Label l;
        // Nobody holds the two signals in between but the property.
        ui.Window().Child(l = ui.Label().Text(s.Map(n => n + 1).Map(n => $"{n}")));
        Shown(ui, () => { GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect(); ui.Post(() => { s.Value = 41; ui.Post(() => { Check("a bound property keeps its signals through collections", l.Property("text").Contains("42"), l.Property("text")); ui.Quit(); }); }); });
    });
});

Trial("stress", () =>
{
    // The collector moves and collects all the time while callbacks come.
    foreach (var given in new[] { -1, 1, 0 })   // without the collector, with a pause of 1 ms, without one
    {
    var pause = given; var stop = false; int n = 0, collected = 0; var clock = Stopwatch.StartNew(); int enough = pause == 0 ? 300 : 2000;
    var t = new Thread(() => { while (!Volatile.Read(ref stop)) { if (pause >= 0) { GC.Collect(); collected++; } if (pause != 0) Thread.Sleep(1); else if (clock.ElapsedMilliseconds > 25000) { Console.WriteLine($"     after 25 s: {n} clicks, {collected} collections"); pause = 1; } } }); t.Start();
    New().Run(ui =>
    {
        var s = ui.State(0); Button b; Label l;
        ui.Window().Child(ui.Row().Children(b = ui.Button().OnClick(() => s.Value++), l = ui.Label().Text(s.Map(x => $"{x}"))));
        void Go() { if (++n > enough) { Check($"{enough} clicks, pause of the collector {given} ms", s.Value == enough, $"{s.Value} in {clock.ElapsedMilliseconds} ms, {collected} collections"); ui.Quit(); } else { b.Perform("click"); ui.Post(Go); } }
        Shown(ui, Go);
    });
    Volatile.Write(ref stop, true); t.Join();
    }
});

Trial("threads", () =>
{
    Exception? e = null; int got = 0;
    var t = new Thread(() => { try { New().Run(ui => { ui.Window(); var s = ui.State(0); for (int i = 0; i < 4; i++) new Thread(() => { for (int k = 0; k < 1000; k++) ui.Post(() => got++); }).Start(); After(ui, () => got == 4000, ui.Quit); }); } catch (Exception x) { e = x; } });
    t.Start(); t.Join();
    Check("another thread than the first, and 4000 tasks of four threads", e is null && got == 4000, e?.Message ?? $"{got}");
});

Trial("deadlock", () =>
{
    New().Run(ui =>
    {
        Button b; ui.Window().Child(b = ui.Button().OnClick(() => { async Task<int> Load() { await Task.Delay(1); return 1; } var t = Load(); Check("waiting for a task in a handler does not end, as in WPF", !t.Wait(300)); ui.Quit(); }));
        Shown(ui, () => b.Perform("click"));
    });
});

Trial("cost", () =>
{
    New().Run(ui =>
    {
        var w = ui.Window(); var c = ui.Column(); w.Child(c);
        for (int r = 0; r < 3; r++)
        {
            var clock = Stopwatch.StartNew(); for (int i = 0; i < 20000; i++) ui.Label().Text("x").Gone(); var a = clock.Elapsed.TotalMicroseconds / 20000;
            clock.Restart(); for (int i = 0; i < 2000; i++) new StackTrace(1, false); var b = clock.Elapsed.TotalMicroseconds / 2000;
            clock.Restart(); for (int i = 0; i < 2000; i++) new StackFrame(1, true).GetFileLineNumber(); var d = clock.Elapsed.TotalMicroseconds / 2000;
            if (r == 2) Check($"a Label with its text {a:F2} us; a stack trace {b:F1} us, with lines {d:F1} us", true);
        }
        ui.Post(ui.Quit);
    });
});
if (only == "asyncmain")
{
    int first = Environment.CurrentManagedThreadId;
    await Task.Delay(5);
    Console.WriteLine($"-- asyncmain: after an await in Main on another thread: {first != Environment.CurrentManagedThreadId}, {Thread.CurrentThread.GetApartmentState()}");
    try { New().Run(ui => { ui.Window(); Shown(ui, ui.Quit); }); Console.WriteLine("ok   ran"); } catch (Exception e) { Console.WriteLine($"refused: {e.Message}"); }
}
Console.WriteLine(failed == 0 ? "all ok" : $"{failed} failed");
return failed;

static class More { public static void Gone(this Label l) { } }
