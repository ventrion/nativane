// What is said without the library of Nativane: in this program, started in a directory of its own.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;

namespace Nativane.Tests;

internal static class LoadingTests
{
    private const string Start = "App.Run: the library of Nativane cannot be loaded: ";

    public static void AMissingLibraryIsNamedWithThePlatform()
    {
        var said = Said(_ => { });
        Check.Contains(
            $"{Start}there is none beside the program, which runs on "
                + $"{RuntimeInformation.RuntimeIdentifier}. The package Nativane has it for ",
            said);
        Check.Equal(1, said.Split('\n').Length);
    }

    public static void ALibraryThatDoesNotLoadSaysWhyAndWhatItNeeds()
    {
        var said = Said(place => File.WriteAllText(Path.Combine(place, LibraryFile), "no library"));
        IsThere(said);
        if (OperatingSystem.IsLinux())
        {
            Check.Contains("It needs GTK 4.14 or later and glibc 2.39 or later", said);
        }
        else if (OperatingSystem.IsWindows())
        {
            Check.Contains("It is for programs on x64", said);
        }
    }

    // For this Linux says of a file which is there that there is none.
    [Only(Platform.Headless | Platform.Gtk)]
    public static void ALibraryForAnotherProcessorIsNotCalledMissing()
    {
        if (!OperatingSystem.IsLinux())
        {
            return;
        }
        IsThere(Said(place =>
        {
            var library = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, LibraryFile));
            // The machine in the header of ELF, here one that nobody has.
            (library[18], library[19]) = (0xee, 0xee);
            File.WriteAllBytes(Path.Combine(place, LibraryFile), library);
        }));
    }

    private static string LibraryFile =>
        OperatingSystem.IsWindows() ? "nativane_ffi.dll"
        : OperatingSystem.IsMacOS() ? "libnativane_ffi.dylib"
        : "libnativane_ffi.so";

    private static void IsThere(string said)
    {
        Check.Contains(Start, said);
        Check.Contains(LibraryFile, said);
        Check.That(!said.Contains("there is none"));
        Check.Equal(1, said.Split('\n').Length);
    }

    internal static bool Runs(string name)
    {
        if (name != "says what is missing")
        {
            return false;
        }
        try
        {
            new App("dev.nativane.Test").Run(ui => ui.Quit());
            Console.Write("it has run");
        }
        catch (NativaneException e)
        {
            Console.Write(e.Message);
        }
        return true;
    }

    private static string Said(Action<string> prepare)
    {
        var place = Directory.CreateTempSubdirectory("nativane").FullName;
        try
        {
            foreach (var file in Directory.GetFiles(AppContext.BaseDirectory)
                .Where(file => !Path.GetFileName(file).Contains("nativane_ffi")))
            {
                File.Copy(file, Path.Combine(place, Path.GetFileName(file)));
            }
            prepare(place);
            var program = Environment.ProcessPath!;
            var isHost = !program.Contains("Nativane.Tests");
            var start = new ProcessStartInfo(
                isHost ? program : Path.Combine(place, Path.GetFileName(program)))
            {
                RedirectStandardOutput = true,
            };
            if (isHost)
            {
                // `dotnet` runs the file of the program.
                start.ArgumentList.Add(Path.Combine(place, "Nativane.Tests.dll"));
            }
            start.ArgumentList.Add("says what is missing");
            using var process = Process.Start(start)!;
            using var limit = new Timer(_ => process.Kill(), null, 20_000, Timeout.Infinite);
            var said = process.StandardOutput.ReadToEnd();
            process.WaitForExit();
            return said;
        }
        finally
        {
            Directory.Delete(place, true);
        }
    }
}
