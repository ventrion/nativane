using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace Nativane.Extensions;

/// <summary>A drawing on its way to the library of an extension: numbers, and the bytes of its
/// texts. Only generated code writes one.</summary>
[EditorBrowsable(EditorBrowsableState.Never)]
public sealed class ExtensionDrawing
{
    private readonly List<double> numbers = [];
    private readonly List<byte> text = [];

    /// <summary>The numbers so far.</summary>
    internal ReadOnlySpan<double> Numbers => CollectionsMarshal.AsSpan(numbers);

    /// <summary>The bytes of the texts so far.</summary>
    internal ReadOnlySpan<byte> Bytes => CollectionsMarshal.AsSpan(text);

    // Why it cannot be shown: the first text that is none.
    internal string? Wrong { get; private set; }

    /// <summary>How many numbers it has, and how many bytes its texts.</summary>
    public (int Numbers, int Bytes) Size => (numbers.Count, text.Count);

    /// <summary>Makes room, for a drawing that will be about as large as the one before.</summary>
    /// <param name="size">The <see cref="Size"/> of that.</param>
    public void Reserve((int Numbers, int Bytes) size)
    {
        numbers.EnsureCapacity(size.Numbers);
        text.EnsureCapacity(size.Bytes);
    }

    /// <summary>Adds numbers.</summary>
    /// <param name="all">The numbers.</param>
    public void Add(params ReadOnlySpan<double> all) => numbers.AddRange(all);

    /// <summary>Adds two numbers for each point.</summary>
    /// <param name="points">The points.</param>
    public void Add(ReadOnlySpan<(double X, double Y)> points)
    {
        foreach (var (x, y) in points)
        {
            numbers.Add(x);
            numbers.Add(y);
        }
    }

    /// <summary>Adds the bytes of a text. What is no text is an error once the drawing is to be
    /// shown.</summary>
    /// <param name="value">The text.</param>
    /// <returns>How many bytes it has.</returns>
    public double Text(string value)
    {
        try
        {
            var bytes = Utf8.Encode(value);
            text.AddRange(bytes);
            return bytes.Length;
        }
        catch (Refused e)
        {
            Wrong ??= e.Message;
            return 0;
        }
    }
}
