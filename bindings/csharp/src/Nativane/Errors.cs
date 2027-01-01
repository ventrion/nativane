using System;
using System.Collections.Generic;
using System.Diagnostics;

namespace Nativane;

/// <summary>A wrong call, or a function of the application that has failed.</summary>
public sealed class NativaneException : Exception
{
    internal NativaneException(string method, string reason, string file, int line, Exception? inner = null)
        : base($"{method}: {reason}{Place(file, line)}", inner)
    {
        Method = method;
        File = file;
        Line = line;
    }

    /// <summary>The type and the method, such as <c>Column.Gap</c>.</summary>
    public string Method { get; }

    /// <summary>The source file of the call, or an empty text if it is unknown.</summary>
    public string File { get; }

    /// <summary>The line of the call, or 0 if it is unknown.</summary>
    public int Line { get; }

    // The compiler of another system may have written the path.
    private static string Place(string file, int line) =>
        line > 0 ? $" ({file[(file.LastIndexOfAny(['/', '\\']) + 1)..]}:{line})" : "";

    // The place of the first caller outside of this assembly, for a call that the compiler
    // gave none: one with `params`, the setter of a state, a method given as a handler.
    internal static (string File, int Line) Caller()
    {
        var own = typeof(NativaneException).Assembly.GetName().Name;
        foreach (var frame in new StackTrace(1, true).GetFrames())
        {
            // Without them, as when compiled ahead of time, there is no line.
            if (DiagnosticMethodInfo.Create(frame)?.DeclaringAssemblyName is { } of
                && !of.StartsWith(own + ",", StringComparison.Ordinal)
                && frame.GetFileName() is { } file)
            {
                return (file, frame.GetFileLineNumber());
            }
        }
        return ("", 0);
    }
}

/// <summary>What was wrong while the interface was built, so that nothing was shown.</summary>
public sealed class InterfaceException : AggregateException
{
    internal InterfaceException(IEnumerable<Exception> errors)
        : base("the interface could not be built", errors)
    {
    }
}
