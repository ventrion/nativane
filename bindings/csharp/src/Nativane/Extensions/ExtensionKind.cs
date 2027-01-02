using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Nativane.Extensions;

/// <summary>The shared library of an extension. Only generated code makes one.</summary>
[EditorBrowsable(EditorBrowsableState.Never)]
public sealed unsafe class ExtensionLibrary
{
    /// <summary>The version of what generated code calls in this namespace. As a constant it is in
    /// the package that was compiled with it, and so says for which Nativane that was.</summary>
    public const int Frame = 1;

    private readonly string name;
    private readonly uint needs;
    private readonly delegate*<uint> version;
    private readonly delegate*<byte*> lastError;

    /// <summary>Describes it. Nothing is loaded yet.</summary>
    /// <param name="name">Its name, for errors.</param>
    /// <param name="needs">The version that the code was made for: the major part times 65536 plus
    /// the minor one.</param>
    /// <param name="version">Returns the version that it was built with.</param>
    /// <param name="lastError">Says what was wrong with the last call that has failed.</param>
    public ExtensionLibrary(
        string name, uint needs, delegate*<uint> version, delegate*<byte*> lastError)
    {
        this.name = name;
        this.needs = needs;
        this.version = version;
        this.lastError = lastError;
    }

    /// <summary>What to install if the system lacks a library that this one needs, by a part of the
    /// name of that library, as the loader of the system says it. Written by hand in the package of
    /// an extension, in <c>static Native()</c>.</summary>
    public IReadOnlyDictionary<string, string> Missing { get; set; } =
        new Dictionary<string, string>();

    internal string LastError => Marshal.PtrToStringUTF8((nint)lastError()) ?? "";

    // Why a package with this frame cannot be used, or null.
    internal static string? ProblemOf(int frame) =>
        frame == Frame ? null
        : frame < Frame ? "the package was made for an older Nativane: take a newer package"
        : "the package was made for a newer Nativane: take an older package";

    // Why it cannot be used, or null.
    internal string? Problem()
    {
        var found = version();
        // Before 1.0 nothing is promised, as in the C ABI.
        var major = needs >> 16;
        return found >> 16 == major && found >= needs && (major > 0 || found == needs)
            ? null
            : $"the library has the version {Text(found)}, and this needs {Text(needs)}";
    }

    internal string Unloaded(Exception e)
    {
        var said = Loading.OfExtension(e, name);
        foreach (var (file, advice) in Missing)
        {
            if (said.Contains(file, StringComparison.Ordinal))
            {
                return $"{said}. {advice}";
            }
        }
        return said;
    }

    private static string Text(uint version) => $"{version >> 16}.{version & 0xFFFF}";
}

/// <summary>What the library of an extension has for one kind. Only generated code makes
/// one.</summary>
/// <remarks>The functions take the instance first. Those that return an <see cref="int"/> return a
/// status, which is below 0 for an error.</remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
public sealed unsafe class ExtensionKind
{
    internal readonly byte[] NameBytes;
    internal readonly delegate*<nint> New;
    internal readonly delegate*<nint, nint> Widget;
    internal readonly delegate*<nint, void> Free;

    /// <summary>Describes it.</summary>
    /// <param name="library">The library.</param>
    /// <param name="name">The name of the kind, for errors and agents.</param>
    /// <param name="make">Makes an instance, or returns 0.</param>
    /// <param name="widget">Its <c>GtkWidget</c>, <c>HWND</c> or <c>NSView</c>, or 0 for a stand-in
    /// without one.</param>
    /// <param name="free">The end of it.</param>
    public ExtensionKind(
        ExtensionLibrary library, string name, delegate*<nint> make, delegate*<nint, nint> widget,
        delegate*<nint, void> free)
    {
        Library = library;
        Name = name;
        NameBytes = Utf8.Encode(name);
        New = make;
        Widget = widget;
        Free = free;
    }

    internal ExtensionLibrary Library { get; }

    internal string Name { get; }

    /// <summary>The name of the property that is the value for an agent.</summary>
    public string? Value { get; init; }

    /// <summary>Does what the user does to choose another value.</summary>
    public delegate*<nint, byte*, nuint, int> Enter { get; init; }

    /// <summary>Tells the parts of the widget.</summary>
    public delegate*<nint, delegate* unmanaged<
        void*, byte*, nuint, byte*, nuint, double, double, double, double, void>, void*, int> Parts { get; init; }

    /// <summary>Does what the user does to click one of them.</summary>
    public delegate*<nint, byte*, nuint, int> ClickPart { get; init; }

    /// <summary>The events that the library has to be listened to for from the beginning: those
    /// that tell of a change of a property, or that the library wants to be handled.</summary>
    public IReadOnlyList<ExtensionEvent> Events { get; init; } = [];
}

/// <summary>Makes the description of a property. Only generated code does.</summary>
/// <remarks>Each takes the name in the description of the extension, that of the method, and the
/// function that gives an instance a value.</remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
public static unsafe class ExtensionProperty
{
    /// <summary>A number.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="method">That of the method.</param>
    /// <param name="set">The function.</param>
    /// <returns>The description.</returns>
    public static ExtensionProperty<double> Number(
        string name, string method, delegate*<nint, double, int> set) =>
        new NumberProperty(name, method, set);

    /// <summary>A truth value.</summary>
    /// <inheritdoc cref="Number"/>
    public static ExtensionProperty<bool> Flag(
        string name, string method, delegate*<nint, int, int> set) =>
        new CodeProperty<bool>(name, method, set, null);

    /// <summary>A text.</summary>
    /// <inheritdoc cref="Number"/>
    public static ExtensionProperty<string> Text(
        string name, string method, delegate*<nint, byte*, nuint, int> set) =>
        new TextProperty(name, method, set);

    /// <summary>A value of an enum of the extension.</summary>
    /// <typeparam name="T">The enum.</typeparam>
    /// <param name="name">Its name.</param>
    /// <param name="method">That of the method.</param>
    /// <param name="set">The function.</param>
    /// <param name="nameOf">The name of a value in the description, or null for one that there is
    /// not.</param>
    /// <returns>The description.</returns>
    public static ExtensionProperty<T> Choice<T>(
        string name, string method, delegate*<nint, int, int> set, Func<T, string?> nameOf)
        where T : unmanaged, Enum =>
        new CodeProperty<T>(name, method, set, nameOf);

    private sealed class NumberProperty(
        string name, string method, delegate*<nint, double, int> set)
        : ExtensionProperty<double>(name, method, null)
    {
        private readonly delegate*<nint, double, int> set = set;

        internal override int Give(nint instance, double value) => set(instance, value);
    }

    private sealed class CodeProperty<T>(
        string name, string method, delegate*<nint, int, int> set, Func<T, string?>? nameOf)
        : ExtensionProperty<T>(name, method, nameOf)
        where T : unmanaged
    {
        private readonly delegate*<nint, int, int> set = set;

        internal override int Give(nint instance, T value) =>
            set(instance, value is bool flag ? (flag ? 1 : 0) : Unsafe.As<T, int>(ref value));
    }

    private sealed class TextProperty(
        string name, string method, delegate*<nint, byte*, nuint, int> set)
        : ExtensionProperty<string>(name, method, null)
    {
        private readonly delegate*<nint, byte*, nuint, int> set = set;

        internal override int Give(nint instance, string value) =>
            ExtensionInstance.Pass(instance, value, set);
    }
}

/// <summary>A property of a kind of an extension. <see cref="ExtensionProperty"/> makes
/// it.</summary>
/// <typeparam name="T">The type of the value.</typeparam>
[EditorBrowsable(EditorBrowsableState.Never)]
public abstract class ExtensionProperty<T>
{
    private protected ExtensionProperty(string name, string method, Func<T, string?>? nameOf)
    {
        Name = name;
        Method = method;
        NameOf = nameOf;
    }

    internal string Name { get; }

    internal string Method { get; }

    internal Func<T, string?>? NameOf { get; }

    internal abstract int Give(nint instance, T value);
}

/// <summary>An event of a kind of an extension. Only generated code makes one.</summary>
[EditorBrowsable(EditorBrowsableState.Never)]
public abstract unsafe class ExtensionEvent
{
    private protected ExtensionEvent(string method, string? property, delegate*<nint, int> heard)
    {
        Method = method;
        Property = property;
        Heard = heard;
    }

    internal string Method { get; }

    // The property whose changes it tells of, which the widget shows already. While such an event
    // waits for its turn, the widget is not given the value of a signal, which would be older than
    // what the user sees.
    internal string? Property { get; }

    // Tells the library that one was handled: once for each, in their order, in the turn after that
    // of the handler. Null if the library does not ask for that.
    internal delegate*<nint, int> Heard { get; }

    /// <summary>One without a value.</summary>
    /// <param name="method">The name of the method for its handler, such as <c>OnChange</c>.</param>
    /// <param name="tell">Gives an instance what it calls with each event.</param>
    /// <param name="heard">Tells the library that an event was handled, if it wants to know.</param>
    /// <returns>The description.</returns>
    public static ExtensionEvent<ValueTuple> Plain(
        string method, delegate*<nint, delegate* unmanaged<void*, void>, void*, int> tell,
        delegate*<nint, int> heard = null) =>
        new PlainEvent(method, tell, heard);

    /// <summary>One with a number.</summary>
    /// <param name="method">The name of the method for its handler, such as <c>OnChange</c>.</param>
    /// <param name="tell">Gives an instance what it calls with each event.</param>
    /// <param name="property">The name of the property whose changes it tells of, if it does.</param>
    /// <param name="heard">Tells the library that an event was handled, if it wants to know.</param>
    /// <returns>The description.</returns>
    public static ExtensionEvent<double> Number(
        string method, delegate*<nint, delegate* unmanaged<void*, double, void>, void*, int> tell,
        string? property = null, delegate*<nint, int> heard = null) =>
        new NumberEvent(method, tell, property, heard);

    /// <summary>One with a truth value.</summary>
    /// <inheritdoc cref="Number"/>
    public static ExtensionEvent<bool> Flag(
        string method, delegate*<nint, delegate* unmanaged<void*, int, void>, void*, int> tell,
        string? property = null, delegate*<nint, int> heard = null) =>
        new CodeEvent<bool>(method, tell, null, property, heard);

    /// <summary>One with a text.</summary>
    /// <inheritdoc cref="Number"/>
    public static ExtensionEvent<string> Text(
        string method,
        delegate*<nint, delegate* unmanaged<void*, byte*, nuint, void>, void*, int> tell,
        string? property = null, delegate*<nint, int> heard = null) =>
        new TextEvent(method, tell, property, heard);

    /// <summary>One with a value of an enum of the extension.</summary>
    /// <typeparam name="T">The enum.</typeparam>
    /// <param name="method">The name of the method for its handler, such as <c>OnChange</c>.</param>
    /// <param name="tell">Gives an instance what it calls with each event.</param>
    /// <param name="nameOf">The name of a value in the description, or null for one that there is
    /// not.</param>
    /// <param name="property">The name of the property whose changes it tells of, if it does.</param>
    /// <param name="heard">Tells the library that an event was handled, if it wants to know.</param>
    /// <returns>The description.</returns>
    public static ExtensionEvent<T> Choice<T>(
        string method, delegate*<nint, delegate* unmanaged<void*, int, void>, void*, int> tell,
        Func<T, string?> nameOf, string? property = null, delegate*<nint, int> heard = null)
        where T : unmanaged, Enum =>
        new CodeEvent<T>(method, tell, nameOf, property, heard);

    internal abstract EventSlot NewSlot(ExtensionInstance instance);

    internal abstract int Tell(nint instance, void* slot);

    private sealed class PlainEvent(
        string method, delegate*<nint, delegate* unmanaged<void*, void>, void*, int> tell,
        delegate*<nint, int> heard)
        : ExtensionEvent<ValueTuple>(method, null, null, heard)
    {
        private readonly delegate*<nint, delegate* unmanaged<void*, void>, void*, int> tell = tell;

        internal override int Tell(nint instance, void* slot) =>
            tell(instance, &Callbacks.Told, slot);
    }

    private sealed class NumberEvent(
        string method, delegate*<nint, delegate* unmanaged<void*, double, void>, void*, int> tell,
        string? property, delegate*<nint, int> heard)
        : ExtensionEvent<double>(method, null, property, heard)
    {
        private readonly delegate*<nint, delegate* unmanaged<void*, double, void>, void*, int> tell =
            tell;

        internal override int Tell(nint instance, void* slot) =>
            tell(instance, &Callbacks.ToldNumber, slot);
    }

    private sealed class CodeEvent<T>(
        string method, delegate*<nint, delegate* unmanaged<void*, int, void>, void*, int> tell,
        Func<T, string?>? nameOf, string? property, delegate*<nint, int> heard)
        : ExtensionEvent<T>(method, nameOf, property, heard)
        where T : unmanaged
    {
        private readonly delegate*<nint, delegate* unmanaged<void*, int, void>, void*, int> tell =
            tell;

        internal override EventSlot NewSlot(ExtensionInstance instance) =>
            new CodeSlot<T>(instance, this);

        internal override int Tell(nint instance, void* slot) =>
            tell(instance, &Callbacks.ToldCode, slot);
    }

    private sealed class TextEvent(
        string method,
        delegate*<nint, delegate* unmanaged<void*, byte*, nuint, void>, void*, int> tell,
        string? property, delegate*<nint, int> heard)
        : ExtensionEvent<string>(method, null, property, heard)
    {
        private readonly delegate*<nint, delegate* unmanaged<void*, byte*, nuint, void>, void*, int>
            tell = tell;

        internal override int Tell(nint instance, void* slot) =>
            tell(instance, &Callbacks.ToldText, slot);
    }
}

/// <summary>An event with a value. <see cref="ExtensionEvent"/> makes it.</summary>
/// <typeparam name="T">The type of the value: <see cref="ValueTuple"/> if there is
/// none.</typeparam>
[EditorBrowsable(EditorBrowsableState.Never)]
public abstract unsafe class ExtensionEvent<T> : ExtensionEvent
{
    private protected ExtensionEvent(
        string method, Func<T, string?>? nameOf, string? property, delegate*<nint, int> heard)
        : base(method, property, heard) => NameOf = nameOf;

    internal Func<T, string?>? NameOf { get; }

    internal override EventSlot NewSlot(ExtensionInstance instance) =>
        new EventSlot<T>(instance, this);
}
