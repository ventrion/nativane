using System;
using System.Globalization;

namespace Nativane;

/// <summary>A width or height: a number of logical pixels, or <see cref="Auto"/>.</summary>
public readonly struct Length : IEquatable<Length>
{
    /// <summary>The layout decides.</summary>
    public static readonly Length Auto = new(Native.Auto);

    /// <summary>A number of logical pixels.</summary>
    /// <param name="pixels">The number.</param>
    public Length(double pixels) => Number = pixels;

    // As the library takes it, which has one number for `Auto`.
    internal double Number { get; }

    /// <summary>A number of logical pixels.</summary>
    /// <param name="pixels">The number.</param>
    public static implicit operator Length(double pixels) => new(pixels);

    /// <summary>Whether two are the same length.</summary>
    /// <param name="left">One.</param>
    /// <param name="right">The other.</param>
    /// <returns>Whether they are.</returns>
    public static bool operator ==(Length left, Length right) => left.Equals(right);

    /// <summary>Whether two are different lengths.</summary>
    /// <param name="left">One.</param>
    /// <param name="right">The other.</param>
    /// <returns>Whether they are.</returns>
    public static bool operator !=(Length left, Length right) => !left.Equals(right);

    /// <inheritdoc/>
    public bool Equals(Length other) => Number.Equals(other.Number);

    /// <inheritdoc/>
    public override bool Equals(object? obj) => obj is Length other && Equals(other);

    /// <inheritdoc/>
    public override int GetHashCode() => Number.GetHashCode();

    /// <summary>The number of pixels, or <c>Auto</c>.</summary>
    /// <returns>The text.</returns>
    public override string ToString() =>
        Equals(Auto) ? "Auto" : Number.ToString(CultureInfo.InvariantCulture);
}

/// <summary>A distance for each of the four sides.</summary>
/// <param name="Top">At the top.</param>
/// <param name="Right">At the right.</param>
/// <param name="Bottom">At the bottom.</param>
/// <param name="Left">At the left.</param>
public readonly record struct Insets(
    double Top = 0, double Right = 0, double Bottom = 0, double Left = 0)
{
    /// <summary>The same distance on all sides.</summary>
    /// <param name="all">The distance.</param>
    public Insets(double all)
        : this(all, all, all, all)
    {
    }

    /// <summary>The same distance on all sides.</summary>
    /// <param name="all">The distance.</param>
    public static implicit operator Insets(double all) => new(all);
}
