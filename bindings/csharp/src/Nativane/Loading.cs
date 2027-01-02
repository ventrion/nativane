using System;
using System.IO;
using System.Runtime.InteropServices;

namespace Nativane;

// What is said when a shared library does not load. .NET names each place where it has looked,
// and what the system has said there, in one long text.
internal static class Loading
{
    internal static bool HasFailed(Exception e) =>
        e is DllNotFoundException or EntryPointNotFoundException or BadImageFormatException;

    // For the library of Nativane. NuGet cannot say what a package needs of the system.
    internal static string OfNativane(Exception e)
    {
        const string start = "the library of Nativane cannot be loaded: ";
        if (e is EntryPointNotFoundException)
        {
            return $"{Native.Library} is not the library of this version of Nativane: {Said(e)}";
        }
        if (Reason(e, Native.Library) is not { } reason)
        {
            return $"{start}{Missing()}. The package Nativane has it for Linux with glibc, on x64 and "
                + "ARM64, for macOS, and for Windows on x64. Windows on ARM64 runs what is built for "
                + "win-x64";
        }
        return $"{start}{reason}" + (
            OperatingSystem.IsLinux()
                ? ". It needs GTK 4.14 or later and glibc 2.39 or later, not musl, which the system has to "
                    + "provide"
            : !OperatingSystem.IsWindows() ? ""
            : e is BadImageFormatException ? ". It is for programs on x64"
            : ". It needs the runtime of Visual C++ (vcruntime140.dll), which most computers have and "
                + "the \"Visual C++ Redistributable\" brings");
    }

    // For that of an extension, which is loaded after that of Nativane.
    internal static string OfExtension(Exception e, string library) =>
        $"the library {library} cannot be loaded: "
        + (Reason(e, library) ?? Missing());

    // Where .NET has the files of the program: beside it, and for one that is for all platforms or
    // in one file in directories that it names.
    private static string? Find(string library)
    {
        var file = OperatingSystem.IsWindows() ? $"{library}.dll"
            : OperatingSystem.IsMacOS() ? $"lib{library}.dylib"
            : $"lib{library}.so";
        var named = AppContext.GetData("NATIVE_DLL_SEARCH_DIRECTORIES") as string ?? "";
        foreach (var place in (string[])[AppContext.BaseDirectory, .. named.Split(Path.PathSeparator)])
        {
            if (place != "" && File.Exists(Path.Combine(place, file)))
            {
                return Path.Combine(place, file);
            }
        }
        return null;
    }

    private static string Missing() =>
        $"there is none beside the program, which runs on {RuntimeInformation.RuntimeIdentifier}";

    private static string Said(Exception e) => e.Message.Trim().TrimEnd('.');

    // What keeps the file from being loaded, or null if there is none.
    private static string? Reason(Exception e, string library)
    {
        if (e is not DllNotFoundException)
        {
            // Windows does not say which file has the wrong format.
            return Find(library) is { } file ? $"{file}: {Said(e)}" : Said(e);
        }
        // The first line is of .NET, and on Windows the only one.
        foreach (var each in e.Message.Split('\n')[1..])
        {
            var line = each.Trim();
            if (line != "" && !IsMissing(line, library))
            {
                return line.TrimEnd('.');
            }
        }
        // Windows does not say whether the file is missing or what it needs.
        return Find(library) is not { } path ? null
            : OperatingSystem.IsWindows() ? $"{path}: {Said(e).Split("dependencies: ")[^1]}"
            : $"{path} is there, but the system does not take it";
    }

    // Whether a line says that the library is not at one of the places. What it says is in the
    // language of the user, so the place is looked at.
    private static bool IsMissing(string line, string library)
    {
        const string apple = "dlopen(";
        var path = line.StartsWith(apple, StringComparison.Ordinal)
            ? line[apple.Length..].Split(", 0x")[0]
            : line.Split(": ")[0];
        return Path.GetFileName(path).Contains(library, StringComparison.Ordinal)
            && !File.Exists(path);
    }
}
