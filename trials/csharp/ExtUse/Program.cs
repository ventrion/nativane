using System.Runtime.InteropServices;
using Nativane;
using Nativane.ExtensionTest;
new App("org.example.Extension").OnError(e => Console.WriteLine(e.Message)).Run(ui =>
{
    var amount = ui.State(3.0);
    ui.Window().Child(ui.Column().Children(
        ui.Label(),
        new Stepper(ui).Id("stepper").Grow(1).Amount(amount).OnChange(v => { amount.Value = v; if (v > 4) throw new Exception("too much"); })));
    ui.Post(() => { User.step(1); User.step(1); ui.Post(() => ui.Post(() => { Console.WriteLine($"amount {amount.Value}, instances {User.count()}"); ui.Quit(); })); });
});
Console.WriteLine($"after the end: instances {User.count()}");
static class User
{
    [DllImport("nativane_extension_test", EntryPoint = "nativane_extension_test_test_step")] internal static extern void step(double by);
    [DllImport("nativane_extension_test", EntryPoint = "nativane_extension_test_test_count")] internal static extern int count();
}
