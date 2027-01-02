// Runs tests: the public static methods of the classes whose names end with `Tests`. The programs
// for Windows Forms and WPF have this file, too.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Diagnostics.CodeAnalysis;
using System.Linq;
using System.Reflection;
using System.Threading;

namespace Nativane.Tests;

internal static class Runner
{
    // With words, only those whose class and method have one of them. Returns the exit code.
    internal static int Run(params string[] words)
    {
        var failures = 0;
        var runs = 0;
        var watch = Stopwatch.StartNew();
        foreach (var method in Methods())
        {
            var name = $"{method.DeclaringType!.Name}.{method.Name}";
            if ((words.Length > 0 && !words.Any(name.Contains)) || !OnlyAttribute.Allows(method))
            {
                continue;
            }
            runs++;
            // One that hangs is ended from outside, and nobody would know which.
            using var patience = new Timer(
                _ => Console.Error.WriteLine($"{name} still runs after 30 s"), null, 30_000, -1);
            try
            {
                method.CreateDelegate<Action>()();
            }
            catch (Exception e)
            {
                failures++;
                Console.Error.WriteLine($"{name} failed: {e}\n");
            }
        }
        Console.WriteLine($"{runs} tests in {watch.Elapsed.TotalSeconds:0.0} s, {failures} failed");
        return failures == 0 && runs > 0 ? 0 : 1;
    }

    [UnconditionalSuppressMessage(
        "Trimming", "IL2026:RequiresUnreferencedCode", Justification = "The project keeps all.")]
    private static IEnumerable<MethodInfo> Methods() =>
        typeof(Check).Assembly.GetTypes().Where(type => type.Name.EndsWith("Tests"))
            .SelectMany(MethodsOf);

    [UnconditionalSuppressMessage(
        "Trimming", "IL2070:DynamicallyAccessedMembers", Justification = "The project keeps all.")]
    private static MethodInfo[] MethodsOf(Type type) =>
        type.GetMethods(BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly);
}
