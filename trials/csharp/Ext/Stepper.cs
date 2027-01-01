using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Nativane;
using Nativane.Extensions;
[assembly: DisableRuntimeMarshalling]
namespace Nativane.ExtensionTest;

static unsafe partial class Library
{
    const string Name = "nativane_extension_test";
    [LibraryImport(Name)] internal static partial nint nativane_extension_test_stepper_new();
    [LibraryImport(Name)] internal static partial void nativane_extension_test_stepper_free(nint s);
    [LibraryImport(Name)] internal static partial int nativane_extension_test_stepper_set_amount(nint s, double v);
    [LibraryImport(Name)] internal static partial int nativane_extension_test_stepper_reset(nint s);
    [LibraryImport(Name)] internal static partial int nativane_extension_test_stepper_on_change(nint s, delegate* unmanaged<void*, double, void> f, void* d);
}

public sealed unsafe class Stepper(Ui ui, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    : Extension<Stepper>(ui, &Library.nativane_extension_test_stepper_new, &Library.nativane_extension_test_stepper_free, file, line)
{
    public Stepper Amount(double value, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) => Given(Library.nativane_extension_test_stepper_set_amount(Instance, value), "Amount", file, line);
    public Stepper Amount(Signal<double> signal, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) => Follow(signal, v => Library.nativane_extension_test_stepper_set_amount(Instance, v), "Amount", file, line);
    public Stepper OnChange(Action<double> handler, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) => Given(Library.nativane_extension_test_stepper_on_change(Instance, &Change, Hold(handler, "OnChange", file, line)), "OnChange", file, line);
    public Stepper Reset([CallerFilePath] string file = "", [CallerLineNumber] int line = 0) => Given(Library.nativane_extension_test_stepper_reset(Instance), "Reset", file, line);
    [UnmanagedCallersOnly] static void Change(void* data, double value) => Tell(data, value);
}
