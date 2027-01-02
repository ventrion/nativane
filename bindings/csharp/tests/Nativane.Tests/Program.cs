// Runs the tests, or with words only those whose class and method have one of them, such as
// `SignalTests` or `LifetimeTests.Nothing`. After a run of
// `scripts/binding-tests.sh csharp headless`:
//
//   dotnet target/bindings/csharp/headless/tests/Nativane.Tests.dll SignalTests
using System;
using Nativane.Tests;

if (args is [var program] && (InterruptTests.Runs(program) || LoadingTests.Runs(program)))
{
    return Environment.ExitCode;
}
return Runner.Run(args);
