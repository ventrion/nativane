namespace Nativane;

/// <summary>A width or height: a number of logical pixels, or <see cref="Auto"/>.</summary>
/// <param name="Pixels">The number of logical pixels.</param>
public readonly record struct Length(double Pixels)
{
    /// <summary>The layout decides.</summary>
    public static readonly Length Auto = new(-1e300);

    /// <summary>A number of logical pixels.</summary>
    /// <param name="pixels">The number.</param>
    public static implicit operator Length(double pixels) => new(pixels);
}

/// <summary>A distance for each of the four sides.</summary>
/// <param name="Top">At the top.</param>
/// <param name="Right">At the right.</param>
/// <param name="Bottom">At the bottom.</param>
/// <param name="Left">At the left.</param>
public readonly record struct Insets(double Top = 0, double Right = 0, double Bottom = 0, double Left = 0)
{
    /// <summary>The same distance on all sides.</summary>
    /// <param name="all">The distance.</param>
    public static implicit operator Insets(double all) => new(all, all, all, all);
}
