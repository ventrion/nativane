// What an application draws with, written by hand on what is generated.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Runtime.CompilerServices;
using Nativane.Extensions;

namespace Nativane.Drawing;

public sealed partial class Canvas
{
    /// <summary>Makes a canvas, which shows what <paramref name="draw"/> draws of the value of a state
    /// or a signal.</summary>
    /// <remarks>
    /// <paramref name="draw"/> runs when the value has changed, the size, or which part is chosen, and
    /// with each picture while a <see cref="Pen.Glide"/> is on its way: right before the picture that
    /// shows it, so it only draws and does not wait for anything. It begins with an empty drawing each
    /// time. What holds for the function of <c>Map</c> holds for it: it changes no state and reads no
    /// other one, so <c>Combine</c> several. Nor does it destroy the canvas. An exception that it
    /// throws is an error of the drawing.
    /// <para>A canvas has no size by itself, so give it one, or let it <c>Grow</c>:</para>
    /// <code>
    /// var level = ui.State(0.3);
    /// ui.Window().Child(Canvas.Of(ui, level, (pen, level) =>
    /// {
    ///     var (middle, radius) = (pen.Width / 2, pen.Height / 2);
    ///     pen.Fill(Color.Separator).Circle(middle, radius, radius);
    ///     pen.Fill(Color.Accent).Circle(middle, radius, radius * level);
    /// }).Width(80).Height(80));
    /// </code>
    /// </remarks>
    public static Canvas Of<T>(
        Ui ui,
        Signal<T> value,
        Action<Pen, T> draw,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        new Canvas(ui, file, line).Shows(value, draw, file, line);

    // On its own, as `new` says whether the calls in it are those of this Nativane, and .NET looks
    // for all that a method calls before it begins.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private Canvas Shows<T>(Signal<T> value, Action<Pen, T> draw, string file, int line)
    {
        var computed = new ExtensionComputed<T>(Instance, "Draw", value, file, line);
        if (draw is null)
        {
            computed.Complain("takes a function, not null");
        }
        else if (computed.IsUsable)
        {
            var picture = new Picture<T>(this, computed, draw, file, line);
            OnFrame(picture.Show, file, line).Follow(value, _ => picture.Show(), file, line);
        }
        return this;
    }

    internal (double Width, double Height)? LaidOut => Instance.Size;

    internal void Refuse(Mistake wrong) =>
        Instance.Report(wrong.Method, wrong.Reason, wrong.File, wrong.Line);
}

/// <summary>A colour by its role, which follows the look of the platform, light or dark, without
/// another drawing, such as <see cref="Accent"/>, or one of your own from <see cref="Own"/>.</summary>
/// <remarks><c>default</c> is no colour, and to draw with it is an error.</remarks>
public readonly record struct Color
{
    // Below 0, 1 for one of the application, and 0 for none.
    private readonly int role;
    private readonly uint light, dark;

    private Color(int role, uint light = 0, uint dark = 0) =>
        (this.role, this.light, this.dark) = (role, light, dark);

    /// <summary>What is chosen or stands out.</summary>
    public static Color Accent => new(-1);

    /// <summary>A text.</summary>
    public static Color Text => new(-2);

    /// <summary>What steps back: a remark, or a bar that is not chosen.</summary>
    public static Color Muted => new(-3);

    /// <summary>What is behind the canvas.</summary>
    public static Color Background => new(-4);

    /// <summary>A thin line between things.</summary>
    public static Color Separator => new(-5);

    /// <summary>One of your own, for a light and for a dark look, each as <c>0xRRGGBB</c>.</summary>
    public static Color Own(uint light, uint dark) => new(1, light, dark);

    // As the numbers of the drawing.
    internal (double Light, double Dark) Codes =>
        role < 0 ? (role, role) : (light * 256.0 + 255, dark * 256.0 + 255);

    // Why one cannot draw with it, or null.
    internal string? Wrong => role switch
    {
        < 0 => null,
        0 => "a Color that nobody has made is no colour: take one such as Color.Accent, or one of "
            + "Color.Own",
        _ when Math.Max(light, dark) <= 0xFFFFFF => null,
        _ => $"0x{(light > 0xFFFFFF ? light : dark):x} is no colour of the form 0xRRGGBB",
    };
}

/// <summary>Draws on a canvas, each shape on top of those before it. All places and sizes are in
/// logical pixels, from the upper left corner of the canvas. What lies beyond its edge is not
/// seen.</summary>
/// <remarks>
/// A number that is infinite or none is an error, which names the line, and the drawing before
/// stays. So it is with a place or a size of more than 16777216 on either side of 0, a font of more
/// than 8192, and a text with half of a surrogate pair.
/// <para>It is only for the call of the function that gets it, and only for the thread of that call.
/// After the call it does nothing, nor does a <see cref="Brush"/> of it: <see cref="Measure"/> is 0,
/// <see cref="Part"/> is false and <see cref="Glide"/> is the value that it is given.</para>
/// </remarks>
public sealed class Pen
{
    private readonly Canvas node;
    private readonly Glides glides;
    private double textSize;

    internal Pen(Canvas node, Glides glides, double width, double height) =>
        (this.node, this.glides, Width, Height) = (node, glides, width, height);

    /// <summary>The width of the canvas.</summary>
    public double Width { get; }

    /// <summary>The height of the canvas.</summary>
    public double Height { get; }

    // Whether the function of the application has it.
    internal bool IsOpen { get; set; }

    internal CanvasDrawing Drawing { get; } = new();

    // The first call that was wrong.
    internal Mistake? Wrong { get; private set; }

    // Whether the drawing has not destroyed its canvas.
    internal bool IsThere => node.LaidOut is not null;

    internal double FontSize => textSize;

    /// <summary>Fills the next shape: <c>pen.Fill(Color.Accent).Rect(bar)</c>.</summary>
    /// <param name="color">The colour.</param>
    /// <param name="opacity">How much of the colour covers what is below: 0 is nothing and 1 the
    /// whole colour.</param>
    /// <returns>What draws the shape.</returns>
    public Brush Fill(Color color, double opacity = 1) => new(this, color, opacity, -1);

    /// <summary>Draws the outline of the next shape.</summary>
    /// <param name="color">The colour.</param>
    /// <param name="width">The width of the line. Half of it is on each side of the edge.</param>
    /// <param name="opacity">As for <see cref="Fill"/>.</param>
    /// <returns>What draws the shape.</returns>
    public Brush Stroke(Color color, double width, double opacity = 1) =>
        // Below 0 is what fills. A line that is less than nothing wide is none.
        new(this, color, opacity, width < 0 ? 0 : width);

    /// <summary>The size of the font of the texts that follow. At first it is that of a Label, to which
    /// 0 returns.</summary>
    public void TextSize(
        double size, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        if (Refuses(Limits.Font(size), "Pen.TextSize", file, line))
        {
            return;
        }
        textSize = size;
    }

    /// <summary>The size that this text has.</summary>
    public (double Width, double Height) Measure(
        string text, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Refuses(Limits.Text(text), "Pen.Measure", file, line) || !IsThere
            ? default
            : node.Measure(text, textSize, file, line);

    /// <summary>Makes a place in the drawing a part that the user can choose, with a click, the arrow
    /// keys or a screen reader, as an option of a RadioGroup.</summary>
    /// <remarks>It shows nothing by itself, but the ring of the focus.</remarks>
    /// <param name="name">The value of the canvas when the part is chosen.</param>
    /// <param name="text">What people hear of the part.</param>
    /// <param name="frame">The place.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    /// <returns>Whether it is the chosen one.</returns>
    public bool Part(
        string name,
        string text,
        Rect frame,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        var wrong = Limits.Places(frame.X, frame.Y, frame.Width, frame.Height)
            ?? Limits.Text(name) ?? Limits.Text(text);
        if (Refuses(wrong, "Pen.Part", file, line))
        {
            return false;
        }
        Drawing.Part(name, text, frame);
        return IsThere && node.IsChosen(name, file, line);
    }

    /// <summary><paramref name="value"/>, or a number on the way there: when a value of this name is
    /// another one than in the drawing before, it goes there evenly. It ends at the value
    /// exactly.</summary>
    /// <remarks>The first value of a name is there at once, and so is each while nobody can see the
    /// canvas or the user has switched animations off.</remarks>
    /// <param name="name">The name.</param>
    /// <param name="value">Where it goes.</param>
    /// <param name="seconds">How long that takes.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    /// <returns>The number for this picture.</returns>
    public double Glide(
        string name,
        double value,
        double seconds,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "Pen.Glide";
        var wrong = Limits.Number(value) ?? Limits.Number(seconds) ?? Limits.Text(name);
        if (Refuses(wrong, method, file, line))
        {
            return value;
        }
        if (glides.Next(name, value, seconds) is { } now)
        {
            return now;
        }
        Refuses($"the name \"{name}\" has two values in this drawing", method, file, line);
        return value;
    }

    // Whether a call is not done: after the drawing, or as something is wrong, which is kept. The
    // first one counts.
    internal bool Refuses(string? wrong, string method, string file, int line)
    {
        if (IsOpen && wrong is not null)
        {
            Wrong ??= new Mistake(method, wrong, file, line);
        }
        return !IsOpen || wrong is not null;
    }
}

/// <summary>Draws shapes with one paint. <see cref="Pen.Fill"/> and <see cref="Pen.Stroke"/> make
/// it.</summary>
/// <remarks>A shape that is less than nothing wide or high shows nothing, as it comes of itself in a
/// small window.</remarks>
public readonly struct Brush
{
    private readonly Pen? pen;
    private readonly Color color;
    private readonly double opacity;

    // The width of the line, or below 0 to fill.
    private readonly double width;

    internal Brush(Pen pen, Color color, double opacity, double width) =>
        (this.pen, this.color, this.opacity, this.width) = (pen, color, opacity, width);

    /// <summary>A rectangle.</summary>
    public void Rect(
        Rect frame, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        var wrong = Limits.Places(frame.X, frame.Y, frame.Width, frame.Height);
        On(wrong, "Pen.Rect", file, line)?.Rect(color.Codes, opacity, width, frame);
    }

    /// <summary>A rectangle with round corners, whose radius is at most half of the shorter
    /// side.</summary>
    public void RoundRect(
        Rect frame,
        double radius,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        var wrong = Limits.Places(frame.X, frame.Y, frame.Width, frame.Height, radius);
        On(wrong, "Pen.RoundRect", file, line)?
            .RoundRect(color.Codes, opacity, width, frame, radius);
    }

    /// <summary>A circle around a point.</summary>
    public void Circle(
        double x,
        double y,
        double radius,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        On(Limits.Places(x, y, radius), "Pen.Circle", file, line)?
            .Circle(color.Codes, opacity, width, (x, y), radius);

    /// <summary>Lines from point to point, with round joints. Filled, it is a
    /// <see cref="Polygon"/>.</summary>
    public void Polyline(
        ReadOnlySpan<(double X, double Y)> points,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        On(Limits.Points(points), "Pen.Polyline", file, line)?
            .Polyline(color.Codes, opacity, width, points);

    /// <summary>Lines from point to point and back to the first, with round joints.</summary>
    public void Polygon(
        ReadOnlySpan<(double X, double Y)> points,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        On(Limits.Points(points), "Pen.Polygon", file, line)?
            .Polygon(color.Codes, opacity, width, points);

    /// <summary>A text, whose upper left corner is there. Its size is that of
    /// <see cref="Pen.TextSize"/>.</summary>
    public void Text(
        double x,
        double y,
        string text,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        On(Limits.Text(text) ?? Limits.Places(x, y), "Pen.Text", file, line)?
            .Text(color.Codes, opacity, width, (x, y), pen!.FontSize, text);

    // The drawing for one more shape, unless something is wrong with that or with the paint.
    private CanvasDrawing? On(string? wrong, string method, string file, int line)
    {
        wrong ??= Limits.Number(opacity) ?? Limits.Places(width) ?? color.Wrong;
        return pen is null || pen.Refuses(wrong, method, file, line) ? null : pen.Drawing;
    }
}

// A wrong call of the pen.
internal sealed record Mistake(string Method, string Reason, string File, int Line);

// Each of these says why one cannot draw with something, or null.
internal static class Limits
{
    // The largest place and size, on each side of 0, and the largest font, as the library has them.
    private const double MostPlace = 16777216, MostFont = 8192;

    internal static string? Number(double number) =>
        double.IsFinite(number) ? null : $"{Say(number)} is no number to draw with";

    internal static string? Places(params ReadOnlySpan<double> numbers)
    {
        foreach (var number in numbers)
        {
            // False for none too.
            if (!(Math.Abs(number) <= MostPlace))
            {
                return Number(number)
                    ?? $"{Say(number)} is too large to draw with: a place or a size is at most "
                    + Say(MostPlace);
            }
        }
        return null;
    }

    internal static string? Points(ReadOnlySpan<(double X, double Y)> points)
    {
        foreach (var (x, y) in points)
        {
            if (Places(x, y) is { } wrong)
            {
                return wrong;
            }
        }
        return null;
    }

    internal static string? Font(double size) =>
        size is >= 0 and <= MostFont ? null
        : Number(size) ?? $"a font cannot have the size {Say(size)}"
            + (size < 0 ? "" : $": it is at most {Say(MostFont)}");

    internal static string? Text(string text) => ExtensionInstance.ProblemOf(text);

    private static string Say(double number) => number.ToString(CultureInfo.InvariantCulture);
}

// The values that glide, by their names.
internal sealed class Glides
{
    private readonly Dictionary<string, Glide> all = [];

    // The number of this drawing.
    private ulong drawing;
    private double now;
    private bool isAnimated;

    private sealed class Glide
    {
        internal double From, To, Began;

        // What was drawn last.
        internal double Shown;

        // The drawing that has asked for it last.
        internal ulong Drawing;
    }

    // Whether one of them is on its way, so that another drawing is needed.
    internal bool IsMoving { get; set; }

    internal void Begin(double time, bool animates)
    {
        drawing++;
        (now, isAnimated, IsMoving) = (time, animates, false);
    }

    // Null if this drawing has another value of this name already.
    internal double? Next(string name, double value, double seconds)
    {
        if (!all.TryGetValue(name, out var one))
        {
            all[name] = one = new Glide { From = value, To = value, Began = now, Shown = value };
        }
        if (one.To != value)
        {
            if (one.Drawing == drawing)
            {
                return null;
            }
            (one.From, one.To, one.Began) = (one.Shown, value, now);
        }
        one.Drawing = drawing;
        var done = (now - one.Began) / seconds;
        if (one.Shown == value || !isAnimated || seconds <= 0 || done >= 1)
        {
            one.Shown = value;
        }
        else
        {
            IsMoving = true;
            // In two steps, each of them rounded: the number is the same in every language.
            var way = (value - one.From) * Math.Max(done, 0);
            one.Shown = one.From + way;
        }
        return one.Shown;
    }

    // Forgets those that this drawing did not have.
    internal void End()
    {
        foreach (var name in all.Where(one => one.Value.Drawing != drawing).Select(one => one.Key))
        {
            all.Remove(name);
        }
    }
}

// What a canvas draws, and when.
internal sealed class Picture<T>(
    Canvas node, ExtensionComputed<T> value, Action<Pen, T> draw, string file, int line)
{
    private readonly Glides glides = new();
    private bool isDrawing;

    // Of the drawing before.
    private (int, int) size;

    // Draws, if there is a reason to.
    internal void Show()
    {
        // Never within itself, as nothing runs while something is only computed.
        if (isDrawing)
        {
            return;
        }
        isDrawing = true;
        try
        {
            Draw();
        }
        finally
        {
            isDrawing = false;
        }
    }

    private void Draw()
    {
        var (width, height, time, isAnimated, isOutdated) = node.View(file, line);
        if (!isOutdated && !glides.IsMoving && !value.IsOutdated)
        {
            return;
        }
        if (width <= 0 || height <= 0)
        {
            // The platform may not have laid it out yet, but the parts are asked for: the layout of
            // Nativane is done by then.
            (width, height) = node.LaidOut ?? default;
        }
        if (width <= 0 || height <= 0)
        {
            return;
        }
        // A new one for each drawing, so that one that is kept stays closed.
        var pen = new Pen(node, glides, width, height);
        pen.Drawing.Drawing.Reserve(size);
        glides.Begin(time, isAnimated);
        var isDone = value.Run(now =>
        {
            pen.IsOpen = true;
            try
            {
                draw(pen, now);
            }
            catch (Exception) when (pen.Wrong is not null)
            {
                // Only the first error is told, and that of the pen was before.
            }
            finally
            {
                pen.IsOpen = false;
            }
        });
        size = pen.Drawing.Drawing.Size;
        if (!pen.IsThere)
        {
            if (pen.Wrong is not null)
            {
                node.Refuse(pen.Wrong);
            }
            else if (isDone)
            {
                value.Complain("the drawing has destroyed its canvas");
            }
            return;
        }
        glides.End();
        if (!isDone || pen.Wrong is not null)
        {
            // The drawing before stays, until there is another reason to draw.
            glides.IsMoving = false;
            node.Tried(width, height, file, line);
            if (pen.Wrong is not null)
            {
                node.Refuse(pen.Wrong);
            }
            return;
        }
        node.Draw(pen.Drawing, file, line);
        if (glides.IsMoving)
        {
            node.Animate(file, line);
        }
    }
}
