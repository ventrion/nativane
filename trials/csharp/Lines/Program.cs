using System.Runtime.InteropServices;
using Nativane;
if (args.Contains("wait"))
{
    bool closed = false;
    new App("org.example.Wait").Run(ui =>
    {
        ui.Window().OnClosed(() => closed = true);
        PosixSignalRegistration.Create(PosixSignal.SIGINT, c => { c.Cancel = true; ui.Quit(); });
        Console.WriteLine("up");
    });
    Console.WriteLine($"closed {closed}"); return 130;
}
try
{
    new App("org.example.Lines").Run(ui =>
    {
        var label = ui.Label();
        Small(ui, label);
        ui.Window().Child(ui.Column()
            .Children(label)          // 21: has a parent already
            .Children([label], "given", 7));
        ui.Select().Options("a", "a"); // 23: twice
    });
}
catch (InterfaceException e) { foreach (var x in e.InnerExceptions) Console.WriteLine(x.Message); }
return 0;
static void Small(Ui ui, Label label) => ui.Column().Children(label).Children(ui.Column(), label); // 28
