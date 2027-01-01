using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace Nativane;

// What the generated methods call: each takes the function of the library, and reports
// what is wrong with the name of the method and the place of the call. With a line of 0
// that is looked for in the stack.
internal static unsafe partial class Calls
{
    internal static ulong Make(
        Ui ui, delegate*<ulong, ulong> make, string method, string file, int line) =>
        ui.Made(make(ui.Handle), method, file, line);

    internal static void Set(
        Node node, delegate*<ulong, int, int> set, bool value, string method, string file, int line) =>
        Check(node, set(node.Handle, value ? 1 : 0), method, file, line);

    // A value of an enum.
    internal static void Set(
        Node node, delegate*<ulong, int, int> set, int value, string method, string file, int line) =>
        Check(node, set(node.Handle, value), method, file, line);

    internal static void Set(
        Node node, delegate*<ulong, double, int> set, double value, string method, string file, int line) =>
        Check(node, set(node.Handle, value), method, file, line);

    internal static void Set(
        Node node, delegate*<ulong, double, int> set, Length value, string method, string file, int line) =>
        Check(node, set(node.Handle, value.Number), method, file, line);

    internal static void Set(
        Node node, delegate*<ulong, double, double, double, double, int> set, Insets value,
        string method, string file, int line) =>
        Check(node, set(node.Handle, value.Top, value.Right, value.Bottom, value.Left), method, file, line);

    internal static void Set(
        Node node, delegate*<ulong, byte*, nuint, int> set, string value,
        string method, string file, int line)
    {
        try
        {
            Check(node, Utf8.Give(value, node.Handle, set), method, file, line);
        }
        catch (Refused e)
        {
            Wrong(node, method, e.Message, file, line);
        }
    }

    internal static void Set(
        Node node, delegate*<ulong, byte**, nuint*, nuint, int> set, IEnumerable<string> value,
        string method, string file, int line)
    {
        try
        {
            Check(node, Utf8.Give(value, node.Handle, set), method, file, line);
        }
        catch (Refused e)
        {
            Wrong(node, method, e.Message, file, line);
        }
    }

    internal static void Set(
        Node node, delegate*<ulong, void*, nuint, int> set, ReadOnlyMemory<byte> value,
        string method, string file, int line)
    {
        using var pinned = value.Pin();
        Check(node, set(node.Handle, pinned.Pointer, (nuint)value.Length), method, file, line);
    }

    // `ReadOnlyMemory` would take null as no bytes.
    internal static void Set(
        Node node, delegate*<ulong, void*, nuint, int> set, byte[] value,
        string method, string file, int line)
    {
        if (value is null)
        {
            Wrong(node, method, "takes bytes, not null", file, line);
            return;
        }
        Set(node, set, new ReadOnlyMemory<byte>(value), method, file, line);
    }

    // Another node, such as a child.
    internal static void Set(
        Node node, delegate*<ulong, ulong, int> set, INode value, string method, string file, int line)
    {
        if (Takes(node, value, method, file, line))
        {
            Check(node, set(node.Handle, value.Node.Handle), method, file, line);
        }
    }

    internal static void Bind<T>(
        Node node,
        delegate*<ulong, ulong*, nuint, delegate* unmanaged<void*, ulong, void>, void*,
            delegate* unmanaged<void*, void>, int> bind,
        Signal<T> signal, delegate*<ulong, T, int> pass, string method, string file, int line)
    {
        if (signal is null)
        {
            Wrong(node, method, "takes a signal, not null", file, line);
            return;
        }
        if (node.Handle == 0)
        {
            return;
        }
        // One that could not be made never changes, so the property depends on nothing.
        var input = signal.Handle;
        var binding = new Binding<T>(node.Ui, signal.Cell, pass, method, file, line);
        var status = bind(
            node.Handle, &input, input == 0 ? 0u : 1u, &Callbacks.Value, Callbacks.Keep(binding),
            &Callbacks.Release);
        Check(node, status, method, file, line);
    }

    internal static void On(
        Node node,
        delegate*<ulong, delegate* unmanaged<void*, ulong, void>, void*,
            delegate* unmanaged<void*, void>, int> on,
        Delegate handler, string method, string file, int line)
    {
        var held = Hold(node, handler, method, file, line);
        if (held != null)
        {
            var status = on(node.Handle, &Callbacks.Event, held, &Callbacks.Release);
            Check(node, status, method, file, line);
        }
    }

    internal static void On(
        Node node,
        delegate*<ulong, delegate* unmanaged<void*, ulong, int, void>, void*,
            delegate* unmanaged<void*, void>, int> on,
        Delegate handler, string method, string file, int line)
    {
        var held = Hold(node, handler, method, file, line);
        if (held != null)
        {
            var status = on(node.Handle, &Callbacks.BoolEvent, held, &Callbacks.Release);
            Check(node, status, method, file, line);
        }
    }

    internal static void On(
        Node node,
        delegate*<ulong, delegate* unmanaged<void*, ulong, double, void>, void*,
            delegate* unmanaged<void*, void>, int> on,
        Delegate handler, string method, string file, int line)
    {
        var held = Hold(node, handler, method, file, line);
        if (held != null)
        {
            var status = on(node.Handle, &Callbacks.NumberEvent, held, &Callbacks.Release);
            Check(node, status, method, file, line);
        }
    }

    internal static void On(
        Node node,
        delegate*<ulong, delegate* unmanaged<void*, ulong, byte*, nuint, void>, void*,
            delegate* unmanaged<void*, void>, int> on,
        Delegate handler, string method, string file, int line)
    {
        var held = Hold(node, handler, method, file, line);
        if (held != null)
        {
            var status = on(node.Handle, &Callbacks.TextEvent, held, &Callbacks.Release);
            Check(node, status, method, file, line);
        }
    }

    internal static void On(
        Node node,
        delegate*<ulong, delegate* unmanaged<void*, ulong, byte**, nuint*, nuint, void>, void*,
            delegate* unmanaged<void*, void>, int> on,
        Delegate handler, string method, string file, int line)
    {
        var held = Hold(node, handler, method, file, line);
        if (held != null)
        {
            var status = on(node.Handle, &Callbacks.TextsEvent, held, &Callbacks.Release);
            Check(node, status, method, file, line);
        }
    }

    // Has a function follow a signal until the node ends.
    internal static void Follow<T>(
        Node node, Signal<T> signal, Delegate show, string method, string file, int line)
    {
        if (node.Handle == 0)
        {
            return;
        }
        if (signal is null || show is null)
        {
            var what = signal is null ? "signal" : "function";
            Wrong(node, method, $"takes a {what}, not null", file, line);
            return;
        }
        // One that could not be made never changes.
        var input = signal.Handle;
        var follower = new Follower<T>(node.Ui, signal.Cell, show, method, file, line);
        var effect = Native.nva_effect_new(
            node.Handle, &input, input == 0 ? 0u : 1u, &Callbacks.Posted, Callbacks.Keep(follower),
            &Callbacks.Release);
        node.Ui.Made(effect, method, file, line);
    }

    // What is done with a node alone.
    internal static void Change(
        Node node, delegate*<ulong, int> change, string method, string file, int line) =>
        Check(node, change(node.Handle), method, file, line);

    internal static void Append(
        Node node, IEnumerable<INode> children, string method, string file, int line)
    {
        if (children is null)
        {
            Wrong(node, method, "takes nodes, not null", file, line);
            return;
        }
        foreach (var child in children)
        {
            Set(node, &Native.nva_node_append, child, method, file, line);
        }
    }

    internal static void Insert(
        Node node, int index, INode child, string method, string file, int line)
    {
        if (index < 0)
        {
            Wrong(node, method, $"takes a position counted from 0, not {index}", file, line);
        }
        else if (Takes(node, child, method, file, line))
        {
            var status = Native.nva_node_insert(node.Handle, child.Node.Handle, (nuint)index);
            Check(node, status, method, file, line);
        }
    }

    // Whether there is another node. One that could not be made has been reported.
    private static bool Takes(Node node, INode other, string method, string file, int line)
    {
        if (other is null)
        {
            Wrong(node, method, "takes a node, not null", file, line);
            return false;
        }
        return other.Node.Handle != 0;
    }

    // What the library gets for a handler, or null after its error.
    private static void* Hold(Node node, Delegate handler, string method, string file, int line)
    {
        if (handler is null)
        {
            Wrong(node, method, "takes a handler, not null", file, line);
            return null;
        }
        return Callbacks.Keep(new Held(node.Ui, handler, method, file, line));
    }

    private static void Check(Node node, int status, string method, string file, int line)
    {
        // A node that could not be made can be used without further errors.
        if (node.Handle != 0)
        {
            node.Ui.Check(status, method, file, line);
        }
    }

    private static void Wrong(Node node, string method, string reason, string file, int line)
    {
        if (node.Handle != 0)
        {
            node.Ui.Wrong(method, reason, file, line);
        }
    }
}

// What passes the value of a signal on, while the library asks for it.
internal static unsafe class Pass
{
    internal static int Bool(ulong to, bool value) => Native.nva_value_set_bool(to, value ? 1 : 0);

    internal static int Number(ulong to, double value) => Native.nva_value_set_f64(to, value);

    internal static int Length(ulong to, Length value) =>
        Native.nva_value_set_length(to, value.Number);

    internal static int Pixels(ulong to, double value) => Native.nva_value_set_length(to, value);

    internal static int Insets(ulong to, Insets value) =>
        Native.nva_value_set_insets(to, value.Top, value.Right, value.Bottom, value.Left);

    internal static int UniformInsets(ulong to, double value) => Insets(to, value);

    internal static int Enum<T>(ulong to, T value)
        where T : unmanaged, System.Enum =>
        Native.nva_value_set_enum(to, Unsafe.As<T, int>(ref value));

    internal static int Text(ulong to, string value) =>
        Utf8.Give(value, to, &Native.nva_value_set_string);

    internal static int Strings<TList>(ulong to, TList value)
        where TList : IEnumerable<string> =>
        Utf8.Give(value, to, &Native.nva_value_set_strings);

    internal static int Bytes(ulong to, ReadOnlyMemory<byte> value)
    {
        using var pinned = value.Pin();
        return Native.nva_value_set_bytes(to, pinned.Pointer, (nuint)value.Length);
    }

    internal static int Array(ulong to, byte[] value) =>
        value is null ? throw new Refused("takes bytes, not null") : Bytes(to, value);
}

// Texts as the library takes them. What is no text, null or half of a surrogate pair,
// is a `Refused`: .NET would else change it without a word.
internal static unsafe class Utf8
{
    private static readonly UTF8Encoding Strict = new(false, true);

    // Whether the library would take it.
    internal static void Check(string value)
    {
        if (ProblemOf(value) is { } problem)
        {
            throw new Refused(problem);
        }
    }

    // Why the library would not take it, or null.
    internal static string? ProblemOf(string value)
    {
        if (value is null)
        {
            return "takes a text, not null";
        }
        var left = value.AsSpan();
        while (left.IndexOfAnyInRange('\uD800', '\uDFFF') is var at and >= 0)
        {
            left = left[at..];
            if (left.Length < 2 || !char.IsSurrogatePair(left[0], left[1]))
            {
                return "takes a text, not one with half of a surrogate pair";
            }
            left = left[2..];
        }
        return null;
    }

    internal static byte[] Encode(string value)
    {
        Check(value);
        return Strict.GetBytes(value);
    }

    internal static string Decode(byte* text, nuint length) => Encoding.UTF8.GetString(text, checked((int)length));

    internal static string LastError() =>
        Marshal.PtrToStringUTF8((nint)Native.nva_last_error_message()) ?? "";

    internal static int Give(string value, ulong to, delegate*<ulong, byte*, nuint, int> give)
    {
        var bytes = Encode(value);
        fixed (byte* text = bytes)
        {
            return give(to, text, (nuint)bytes.Length);
        }
    }

    internal static int Give(
        IEnumerable<string> values, ulong to, delegate*<ulong, byte**, nuint*, nuint, int> give)
    {
        if (values is null)
        {
            throw new Refused("takes texts, not null");
        }
        var all = new List<byte>();
        var lengths = new List<nuint>();
        foreach (var value in values)
        {
            var bytes = Encode(value);
            all.AddRange(bytes);
            lengths.Add((nuint)bytes.Length);
        }
        // So that there is an address also if all texts are empty.
        all.Add(0);
        var starts = new byte*[lengths.Count];
        fixed (byte* first = all.ToArray())
        fixed (nuint* length = lengths.ToArray())
        fixed (byte** start = starts)
        {
            var at = first;
            for (var i = 0; i < starts.Length; i++)
            {
                start[i] = at;
                at += length[i];
            }
            return give(to, start, length, (nuint)starts.Length);
        }
    }
}
