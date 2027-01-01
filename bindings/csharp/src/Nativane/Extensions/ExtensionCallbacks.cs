using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Nativane.Extensions;

namespace Nativane;

// Those that the library of an extension calls, and those for the end of its instances.
internal static unsafe partial class Callbacks
{
    [UnmanagedCallersOnly]
    internal static void Told(void* data) => Slot(data, default(ValueTuple));

    [UnmanagedCallersOnly]
    internal static void ToldNumber(void* data, double value) => Slot(data, value);

    [UnmanagedCallersOnly]
    internal static void ToldCode(void* data, int value) => Slot(data, value);

    [UnmanagedCallersOnly]
    internal static void ToldText(void* data, byte* value, nuint length) =>
        Slot(data, Utf8.Decode(value, length));

    [UnmanagedCallersOnly]
    internal static void ToldPart(
        void* data, byte* name, nuint nameLength, byte* text, nuint textLength, double x, double y,
        double width, double height) =>
        ((List<Part>)Target(data)!).Add(new Part(
            Utf8.Decode(name, nameLength), Utf8.Decode(text, textLength), new(x, y, width, height)));

    // For an effect or a posted function that is only there for its release.
    [UnmanagedCallersOnly]
    internal static void Nothing(void* data)
    {
    }

    [UnmanagedCallersOnly]
    internal static void ReleaseNode(void* data) => Released<ExtensionInstance>(data).NodeHasEnded();

    [UnmanagedCallersOnly]
    internal static void ReleaseLast(void* data) => Released<LastTurn>(data).Released();

    private static void Slot<T>(void* data, T value) => ((IHears<T>)Target(data)!).Hear(value);

    private static T Released<T>(void* data)
        where T : class
    {
        var target = (T)Target(data)!;
        GCHandle.FromIntPtr((nint)data).Free();
        return target;
    }
}
