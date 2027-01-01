// Runs the tests: the public static methods of the classes whose names end with `Tests`. With
// words, only those whose class and method have one of them, such as `SignalTests` or
// `LifetimeTests.Nothing`. After a run of `scripts/binding-tests.sh csharp headless`:
//
//   dotnet target/bindings/csharp/headless/tests/Nativane.Tests.dll SignalTests
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Diagnostics.CodeAnalysis;
using System.Linq;
using System.Reflection;
using Nativane.Tests;

if (args is [var program] && (InterruptTests.Runs(program) || LoadingTests.Runs(program)))
{
    return Environment.ExitCode;
}
var failures = 0;
var runs = 0;
var watch = Stopwatch.StartNew();
foreach (var method in Methods())
{
    var name = $"{method.DeclaringType!.Name}.{method.Name}";
    if ((args.Length > 0 && !args.Any(name.Contains)) || !OnlyAttribute.Allows(method))
    {
        continue;
    }
    runs++;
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

[UnconditionalSuppressMessage(
    "Trimming", "IL2026:RequiresUnreferencedCode", Justification = "The project keeps all.")]
static IEnumerable<MethodInfo> Methods() =>
    typeof(Check).Assembly.GetTypes().Where(type => type.Name.EndsWith("Tests"))
        .SelectMany(MethodsOf);

[UnconditionalSuppressMessage(
    "Trimming", "IL2070:DynamicallyAccessedMembers", Justification = "The project keeps all.")]
static MethodInfo[] MethodsOf(Type type) =>
    type.GetMethods(BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly);
