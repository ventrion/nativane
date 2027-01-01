using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Reflection;

namespace Nativane;

/// <summary>A wrong call, or a function of the application that has failed. Then
/// <see cref="Exception.InnerException"/> is what it has thrown.</summary>
public sealed class NativaneException : Exception
{
    internal const string Elsewhere =
        "this is another thread than that of the application: use Ui.Post";

    internal const string OnlyComputes =
        "nothing can be changed while a signal, a text of a row or an order is computed";

    internal NativaneException(
        string method, string reason, string file = "", int line = 0, Exception? inner = null)
        : base($"{method}: {reason}{Place(file, line)}", inner)
    {
        Method = method;
        Reason = reason;
        File = line > 0 ? file : "";
        Line = Math.Max(line, 0);
    }

    /// <summary>The type and the method, such as <c>Column.Gap</c>.</summary>
    public string Method { get; }

    /// <summary>What is wrong, without the method and the place.</summary>
    public string Reason { get; }

    /// <summary>The source file of the call, or an empty text if it is unknown. For a handler,
    /// and for a later value of a signal, it is the call that was given the handler or the
    /// signal.</summary>
    public string File { get; }

    /// <summary>The line of the call, or 0 if it is unknown.</summary>
    public int Line { get; }

    // The compiler of another system may have written the path.
    private static string Place(string file, int line) =>
        line > 0 ? $" ({file[(file.LastIndexOfAny(['/', '\\']) + 1)..]}:{line})" : "";

    // The assemblies of extensions, whose callers are looked for as those of this one.
    private static volatile string[] bindings = [Start(typeof(NativaneException).Assembly)];

    private static string Start(Assembly of) => of.GetName().Name + ",";

    internal static void AddBinding(Assembly of)
    {
        lock (typeof(NativaneException))
        {
            bindings = [.. bindings, Start(of)];
        }
    }

    // The place of the first caller outside of the binding, for a call that the compiler
    // gave none: one with `params`, the setter of a state, a method given as a handler.
    internal static (string File, int Line) Caller()
    {
        foreach (var frame in new StackTrace(1, true).GetFrames())
        {
            if (DiagnosticMethodInfo.Create(frame) is not { } method)
            {
                break;
            }
            var assembly = method.DeclaringAssemblyName;
            // .NET calls functions of the application, as `Select` does.
            if (assembly.StartsWith("System.", StringComparison.Ordinal))
            {
                continue;
            }
            if (!Array.Exists(
                bindings, own => assembly.StartsWith(own, StringComparison.Ordinal)))
            {
                // There is none without the file with the symbols, for some calls of a program
                // that is optimized, and if it is compiled ahead of time. That of a caller
                // further up would be wrong.
                return (frame.GetFileName() ?? "", frame.GetFileLineNumber());
            }
            if (method.DeclaringTypeName == typeof(Callbacks).FullName)
            {
                // The library has called the method itself, as with `OnChange(name.Set)`. Those
                // below have not: they only run the application.
                return Callbacks.Running is { } given ? (given.File, given.Line) : ("", 0);
            }
        }
        return ("", 0);
    }

    // The exception of a function of the application, in a message. It may override its
    // message with what throws.
    internal static string Said(Exception e)
    {
        var type = e.GetType().Name;
        try
        {
            return $"{type}: {e.Message}";
        }
        catch (Exception)
        {
            return type;
        }
    }

    // For an error that nobody handles, with the stack of what the application has thrown. A
    // program may have put a writer in place of stderr that throws.
    internal void Print()
    {
        var stack = "";
        try
        {
            stack = InnerException is { } inner ? $"\n{inner}" : "";
        }
        catch (Exception)
        {
        }
        try
        {
            Console.Error.WriteLine($"nativane: {Message}{stack}");
        }
        catch (Exception)
        {
        }
    }
}

/// <summary>Calls that build the interface were wrong, so nothing was shown.
/// <see cref="AggregateException.InnerExceptions"/> has a <see cref="NativaneException"/> for
/// each, in their order, and after them what the function that builds it has thrown, if it
/// has.</summary>
public sealed class InterfaceException : AggregateException
{
    internal InterfaceException(IEnumerable<Exception> errors)
        : base(errors)
    {
    }

    /// <summary>All that is wrong, each in a line.</summary>
    public override string Message =>
        "the interface could not be built:" + Lines(
            error => error is NativaneException ? error.Message : NativaneException.Said(error));

    /// <summary>All that is wrong, with the stacks of what the application has thrown and of this.
    /// So it is printed if nobody catches it.</summary>
    /// <returns>The text.</returns>
    // That of the base would have each error twice, and all of them in one line first.
    public override string ToString() =>
        $"{GetType()}: the interface could not be built:" + Lines(
            error => error is NativaneException { InnerException: null }
                ? error.Message
                : error.ToString().Replace("\n", "\n  "))
        + $"{Environment.NewLine}{StackTrace}";

    private string Lines(Func<Exception, string> text) =>
        string.Concat(InnerExceptions.Select(error => "\n  " + text(error)));
}

// What is wrong with a value of the application, such as a text that is null. It never
// leaves the binding.
internal sealed class Refused(string reason) : Exception(reason);
