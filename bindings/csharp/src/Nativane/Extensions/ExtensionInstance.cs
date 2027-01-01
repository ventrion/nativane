using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

namespace Nativane.Extensions;

/// <summary>An instance of the library of an extension, with what the binding keeps for it. For
/// generated code, and for what is written by hand in the package of an extension.</summary>
/// <remarks>What takes a source file and a line takes those of the call of the application, for an
/// error. Once the node has ended, each method is an error of that, and nothing
/// happens.</remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
public sealed unsafe class ExtensionInstance
{
    // That of a library whose widget has understood a value and keeps what it shows.
    private const int Kept = 1;

    // Shows a widget in a node. The tests put another function here.
    private static Func<ulong, nint, int> show = ShowOnPlatform;

    // Those that no turn was left for. Their libraries take a call only on the thread of the
    // application, so the next one that is made there frees them.
    [ThreadStatic]
    private static List<ExtensionInstance>? left;

    internal readonly Ui Ui;
    private readonly ExtensionKind kind;
    // The call that has made the node.
    private readonly Place made;
    private readonly Dictionary<string, Tracked> properties = [];
    private readonly Dictionary<string, (EventSlot Slot, nint Handle)> slots = [];

    // 0 if it could not be made.
    private ulong node;
    private nint instance;

    // How many internal events of it run, during which it is not freed.
    private int hearing;

    private ExtensionInstance(Ui ui, ExtensionKind kind, string file, int line)
    {
        Ui = ui;
        this.kind = kind;
        made = At("new", file, line);
    }

    /// <summary>The width and the height that the layout of Nativane has given the node, for a
    /// package that needs them before the platform has laid its widget out. Both are 0 before the
    /// first layout. Null once the node has ended, which is no error here.</summary>
    public (double Width, double Height)? Size
    {
        get
        {
            double width, height;
            return node != 0 && Native.nva_node_computed_size(node, &width, &height) == 0
                ? (width, height)
                : null;
        }
    }

    internal bool IsMade => node != 0;

    // The node is gone.
    internal bool HasEnded { get; private set; }

    internal static ulong Make(
        Ui ui, ExtensionKind kind, string file, int line, out ExtensionInstance instance)
    {
        ArgumentNullException.ThrowIfNull(ui);
        FreeLeft();
        instance = new ExtensionInstance(ui, kind, file, line);
        // First, as it also says whether this is the thread of the application.
        var node = instance.made.Made(Native.nva_native_host_new(ui.Handle));
        instance.node = node;
        if (node != 0 && !instance.Fill())
        {
            instance.node = 0;
            instance.made.Check(Native.nva_node_destroy(node));
        }
        return instance.node;
    }

    /// <summary>Gives a property a value at once, in place of what it was given before.</summary>
    /// <remarks>While an event waits that tells of a change of it, the value waits too, and is
    /// dropped if the handler of an older one has given it.</remarks>
    /// <typeparam name="T">The type of the value.</typeparam>
    /// <param name="property">The property.</param>
    /// <param name="value">The value.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    public void Set<T>(ExtensionProperty<T> property, T value, string file, int line)
    {
        if (!Reaches(property.Method, file, line))
        {
            return;
        }
        var place = At(property.Method, file, line);
        var tracked = Track<T>(property.Name);
        if (tracked.Queued > 0 && !tracked.IsHandled)
        {
            tracked.Waits = GiveAndEnd;
        }
        else
        {
            // Also while a handler runs with events waiting: what it says of an edit, the next
            // edit makes out of date, so it is dropped.
            GiveAndEnd();
        }

        // One that the library refuses changes nothing, so a signal is still followed.
        void GiveAndEnd()
        {
            if (Give(property, tracked, value, place))
            {
                EndFollowing(tracked);
            }
        }
    }

    /// <summary>Has a property follow a signal, in place of what it was given before.</summary>
    /// <typeparam name="T">The type of the value.</typeparam>
    /// <param name="property">The property.</param>
    /// <param name="signal">The signal.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    public void Bind<T>(ExtensionProperty<T> property, Signal<T> signal, string file, int line)
    {
        if (!Reaches(property.Method, file, line))
        {
            return;
        }
        var place = At(property.Method, file, line);
        if (signal is null)
        {
            place.Wrong("takes a signal, not null");
            return;
        }
        var tracked = Track<T>(property.Name);
        // The cell and not the signal, whose finalizer has to run.
        var cell = signal.Cell;
        Action show = () =>
        {
            if (!HasEnded && cell.Has)
            {
                Give(property, tracked, cell.Value, place);
            }
        };
        var effect = NewEffect(signal.Handle, place, show);
        if (effect != 0)
        {
            EndFollowing(tracked);
            (tracked.Follows, tracked.Show) = (effect, show);
        }
    }

    /// <summary>Sets the handler of an event, in place of the one before. It runs in the turn after
    /// the event.</summary>
    /// <param name="of">The event.</param>
    /// <param name="handler">The handler.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    public void On(ExtensionEvent<ValueTuple> of, Action handler, string file, int line) =>
        SetHandler(of, handler, false, file, line);

    /// <inheritdoc cref="On(ExtensionEvent{ValueTuple}, Action, string, int)"/>
    public void On(ExtensionEvent<ValueTuple> of, Func<Task> handler, string file, int line) =>
        SetHandler(of, handler, false, file, line);

    /// <inheritdoc cref="On(ExtensionEvent{ValueTuple}, Action, string, int)"/>
    /// <typeparam name="T">The type of the value.</typeparam>
    public void On<T>(ExtensionEvent<T> of, Action<T> handler, string file, int line) =>
        SetHandler(of, handler, false, file, line);

    /// <inheritdoc cref="On{T}(ExtensionEvent{T}, Action{T}, string, int)"/>
    public void On<T>(ExtensionEvent<T> of, Func<T, Task> handler, string file, int line) =>
        SetHandler(of, handler, false, file, line);

    /// <summary>Sets the function of an internal event, which the package of the extension hears and
    /// no application: it asks for something that the platform needs now.</summary>
    /// <remarks>It runs at once, within the library, and only computes, as that given to
    /// <c>Map</c>: it must not set a state. An exception is an error that is told in a turn that
    /// comes. It never runs within itself, and the instance is not freed while it runs.</remarks>
    /// <param name="of">The event.</param>
    /// <param name="function">The function.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    public void Hear(ExtensionEvent<ValueTuple> of, Action function, string file, int line) =>
        SetHandler(of, function, true, file, line);

    /// <inheritdoc cref="Hear(ExtensionEvent{ValueTuple}, Action, string, int)"/>
    /// <typeparam name="T">The type of the value.</typeparam>
    public void Hear<T>(ExtensionEvent<T> of, Action<T> function, string file, int line) =>
        SetHandler(of, function, true, file, line);

    /// <summary>Calls the library at once.</summary>
    /// <param name="method">The name of the method, for an error.</param>
    /// <param name="call">Calls a function with the instance, and returns its status.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    /// <returns>Whether it has succeeded.</returns>
    public bool Call(string method, Func<nint, int> call, string file, int line) =>
        Reaches(method, file, line) && Succeeds(() => call(instance), At(method, file, line));

    /// <summary>Gives the library a drawing, instead of the one before.</summary>
    /// <param name="drawing">The drawing.</param>
    /// <param name="draw">The function for it.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    public void Draw(
        ExtensionDrawing drawing, delegate*<nint, double*, nuint, byte*, nuint, int> draw,
        string file, int line) =>
        Call(
            "Draw",
            of =>
            {
                if (drawing.Wrong is { } wrong)
                {
                    throw new Refused(wrong);
                }
                var numbers = drawing.Numbers;
                var text = drawing.Bytes;
                fixed (double* first = numbers)
                fixed (byte* start = text)
                {
                    return draw(of, first, (nuint)numbers.Length, start, (nuint)text.Length);
                }
            },
            file,
            line);

    /// <summary>A text for the library. Within <see cref="Call"/>, one that is none is an
    /// error.</summary>
    /// <param name="text">The text.</param>
    /// <returns>Its bytes in UTF-8.</returns>
    public static byte[] Encode(string text) => Utf8.Encode(text);

    /// <summary>Why a text is none for the library, or null. It is looked at where it is, so this
    /// is for one that is only passed on later.</summary>
    /// <param name="text">The text.</param>
    /// <returns>What is wrong with it.</returns>
    public static string? ProblemOf(string text) => Utf8.ProblemOf(text);

    /// <summary>Reports what the application does wrong with something of an extension that is no
    /// property, event or call of a node, such as the pen of a drawing. Also once the node has
    /// ended.</summary>
    /// <param name="method">The type and the method, such as <c>Pen.Rect</c>.</param>
    /// <param name="reason">What is wrong.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    public void Report(string method, string reason, string file, int line)
    {
        if (node != 0)
        {
            Ui.Wrong(method, reason, file, line);
        }
    }

    internal static int Pass(nint instance, string text, delegate*<nint, byte*, nuint, int> give)
    {
        var bytes = Utf8.Encode(text);
        // There is an address also if it is empty.
        fixed (byte* start = &MemoryMarshal.GetArrayDataReference(bytes))
        {
            return give(instance, start, (nuint)bytes.Length);
        }
    }

    internal string Named(string method) => $"{kind.Name}.{method}";

    // The function for the widgets of the platform that the library of Nativane is built for.
    private static int ShowOnPlatform(ulong node, nint widget)
    {
        try
        {
            return OperatingSystem.IsWindows() ? Native.nva_win32_native_host_set_content(node, widget)
                : OperatingSystem.IsMacOS() ? Native.nva_appkit_native_host_set_content(node, widget)
                : Native.nva_gtk_native_host_set_content(node, widget);
        }
        catch (EntryPointNotFoundException)
        {
            // Else the widget would be missing and nothing would say so.
            throw new Refused(
                "there is a widget, and the library of Nativane has no function that shows the "
                + "widget: it is built without the platform");
        }
    }

    // Puts an instance into the new node. It reports what is wrong.
    private bool Fill()
    {
        try
        {
            if (kind.Library.Problem() is { } problem)
            {
                made.Wrong(problem);
                return false;
            }
            instance = kind.New();
        }
        catch (Exception e) when (e is DllNotFoundException or EntryPointNotFoundException
            or BadImageFormatException)
        {
            made.Wrong(kind.Library.Unloaded(e));
            return false;
        }
        if (instance == 0)
        {
            made.Wrong(kind.Library.LastError);
            return false;
        }
        if (!Show() || !SetText(&Native.nva_native_host_set_kind_name, kind.NameBytes, made))
        {
            kind.Free(instance);
            return false;
        }
        // The effect runs once and does nothing. It ends with the node, and the instance with it.
        // One that is refused is released at once.
        var owner = Native.nva_effect_new(
            node, null, 0, &Callbacks.Nothing, Callbacks.Keep(this), &Callbacks.ReleaseNode);
        if (made.Made(owner) == 0)
        {
            return false;
        }
        Listen();
        return true;
    }

    private bool Show()
    {
        // A view of AppKit must not wait for the pool of the program.
        using var pool = new AppKit.AutoreleasePool();
        var widget = kind.Widget(instance);
        if (widget == 0)
        {
            return true;
        }
        try
        {
            var status = show(node, widget);
            // Without a screen there is nothing to show it in.
            if (status is 0 or NativeStatus.Capability)
            {
                return true;
            }
            made.Check(status);
        }
        catch (Refused e)
        {
            made.Wrong(e.Message);
        }
        return false;
    }

    // What the library is listened to for from the beginning, and what an agent does.
    private void Listen()
    {
        if (kind.Enter != null)
        {
            Act(&Native.nva_native_host_on_set_value, "Enter", kind.Enter);
        }
        foreach (var of in kind.Events)
        {
            SlotFor(of, false, made);
        }
        if (kind.Parts == null)
        {
            return;
        }
        var teller = new PartTeller(Ui, Parts, made.Method, made.File, made.Line);
        made.Check(Native.nva_native_host_set_parts(
            node, &Callbacks.Parts, Callbacks.Keep(teller), &Callbacks.Release));
        if (kind.ClickPart != null)
        {
            Act(&Native.nva_native_host_on_click_part, "ClickPart", kind.ClickPart);
        }
    }

    private void Act(
        delegate*<ulong, delegate* unmanaged<void*, ulong, byte*, nuint, void>, void*,
            delegate* unmanaged<void*, void>, int> on,
        string method, delegate*<nint, byte*, nuint, int> act)
    {
        var place = At(method, made.File, made.Line);
        Action<string> handler = text =>
        {
            if (!HasEnded)
            {
                Succeeds(() => Pass(instance, text, act), place);
            }
        };
        var held = new Held(Ui, handler, place.Method, place.File, place.Line);
        place.Check(on(node, &Callbacks.TextEvent, Callbacks.Keep(held), &Callbacks.Release));
    }

    private List<Part> Parts()
    {
        List<Part> found = [];
        if (!HasEnded)
        {
            var handle = GCHandle.Alloc(found);
            Succeeds(
                () => kind.Parts(instance, &Callbacks.ToldPart, (void*)GCHandle.ToIntPtr(handle)), made);
            handle.Free();
        }
        return found;
    }

    // Whether the node is there and this is the thread of the application. Nothing of the instance
    // is looked at before.
    private bool Reaches(string method, string file, int line)
    {
        if (node == 0)
        {
            return false;
        }
        // It has the name already, so this only asks.
        var status = GiveText(&Native.nva_native_host_set_kind_name, kind.NameBytes);
        if (status != 0)
        {
            Ui.Check(status, Named(method), file, line);
        }
        return status == 0 && !HasEnded;
    }

    private Place At(string method, string file, int line) => new(Ui, Named(method), file, line);

    private bool Succeeds(Func<int> call, Place place)
    {
        try
        {
            return Succeeds(call(), place);
        }
        catch (Refused e)
        {
            place.Wrong(e.Message);
            return false;
        }
    }

    private bool Succeeds(int status, Place place)
    {
        if (status < 0)
        {
            place.Wrong(kind.Library.LastError);
        }
        return status >= 0;
    }

    private int GiveText(delegate*<ulong, byte*, nuint, int> set, byte[] text)
    {
        fixed (byte* start = text)
        {
            return set(node, start, (nuint)text.Length);
        }
    }

    private bool SetText(delegate*<ulong, byte*, nuint, int> set, byte[] text, Place place)
    {
        var status = GiveText(set, text);
        place.Check(status);
        return status == 0;
    }

    private Tracked<T> Track<T>(string name)
    {
        if (!properties.TryGetValue(name, out var found))
        {
            properties[name] = found = new Tracked<T>();
        }
        return (Tracked<T>)found;
    }

    // Gives the widget a value, and says whether that is done or will be.
    private bool Give<T>(
        ExtensionProperty<T> property, Tracked<T> tracked, T value, Place place)
    {
        // The widget has something newer, and the last event of it compares.
        if (tracked.Queued > 0
            || (tracked.IsTold && EqualityComparer<T>.Default.Equals(tracked.Told, value)))
        {
            return true;
        }
        int status;
        try
        {
            status = property.Give(instance, value);
        }
        catch (Refused e)
        {
            place.Wrong(e.Message);
            return false;
        }
        if (!Succeeds(status, place))
        {
            return false;
        }
        // It has what the last event said, and an agent reads that already.
        if (status != Kept)
        {
            tracked.Forget();
            TellValue(property.Name, value, property.NameOf);
        }
        return true;
    }

    // For an agent.
    private void TellValue<T>(string property, T value, Func<T, string?>? nameOf)
    {
        if (property == kind.Value)
        {
            // A text of the library or one that has just been given to it, so it is one.
            SetText(&Native.nva_native_host_set_value, Utf8.Encode(TextOf(value, nameOf)), made);
        }
    }

    private static string TextOf<T>(T value, Func<T, string?>? nameOf) => value switch
    {
        string text => text,
        bool flag => flag ? "true" : "false",
        double number => TextOf(number),
        // A value that the binding does not know has no name.
        _ => nameOf?.Invoke(value) ?? EventSlot.CodeOf(value).ToString(CultureInfo.InvariantCulture),
    };

    // As C and most languages write it.
    private static string TextOf(double number)
    {
        if (!double.IsFinite(number))
        {
            return double.IsNaN(number) ? "nan" : number > 0 ? "inf" : "-inf";
        }
        var text = "";
        foreach (var format in (ReadOnlySpan<string>)["g15", "g16", "g17"])
        {
            text = number.ToString(format, CultureInfo.InvariantCulture);
            if (double.Parse(text, CultureInfo.InvariantCulture) == number)
            {
                break;
            }
        }
        return text;
    }

    // Has a function run in the next turn and then whenever a signal changes. 0 if that fails,
    // which is reported.
    private ulong NewEffect(ulong signal, Place place, Action run)
    {
        var held = new Held(Ui, run, place.Method, place.File, place.Line);
        return place.Made(Native.nva_effect_new(
            node, &signal, signal == 0 ? 0u : 1u, &Callbacks.Posted, Callbacks.Keep(held),
            &Callbacks.Release));
    }

    private void Release(ulong effect)
    {
        if (effect != 0)
        {
            made.Check(Native.nva_effect_release(effect));
        }
    }

    // Takes away what a property follows or waits for.
    private void EndFollowing(Tracked tracked)
    {
        var (again, follows) = (tracked.Again, tracked.Follows);
        (tracked.Again, tracked.Follows) = (0, 0);
        (tracked.Show, tracked.Waits) = (null, null);
        Release(again);
        Release(follows);
    }

    // Gives what has waited for the events, and has a property that follows a signal look at it
    // again, after all that the handler of the last event has caused: the signal may say something
    // else than the widget.
    private void Compare(Tracked tracked)
    {
        var waits = tracked.Waits;
        tracked.Waits = null;
        waits?.Invoke();
        if (tracked.Follows == 0 || tracked.Show is null)
        {
            return;
        }
        var before = tracked.Again;
        tracked.Again = NewEffect(0, made, tracked.Show);
        Release(before);
    }

    private void SetHandler<T>(
        ExtensionEvent<T> of, Delegate handler, bool isInternal, string file, int line)
    {
        if (!Reaches(of.Method, file, line))
        {
            return;
        }
        var place = At(of.Method, file, line);
        if (handler is null)
        {
            place.Wrong($"takes a {(isInternal ? "function" : "handler")}, not null");
        }
        else if (SlotFor(of, isInternal, place) is { } slot)
        {
            slot.Handler = new Held(Ui, handler, place.Method, place.File, place.Line);
        }
    }

    // That of an event. If it is new, the library is given a function for it. Null if it takes
    // none, which is reported.
    private EventSlot? SlotFor(ExtensionEvent of, bool isInternal, Place place)
    {
        if (slots.TryGetValue(of.Method, out var found))
        {
            return found.Slot;
        }
        var slot = of.NewSlot(this);
        slot.IsInternal = isInternal;
        var handle = (nint)Callbacks.Keep(slot);
        // Before the call, as the library may tell of an event within it.
        slots[of.Method] = (slot, handle);
        if (Succeeds(of.Tell(instance, (void*)handle), place))
        {
            return slot;
        }
        slots.Remove(of.Method);
        GCHandle.FromIntPtr(handle).Free();
        return null;
    }

    // Runs the function of an internal event. What it does wrong waits, as the handler for errors
    // could set no state here.
    internal void Answer(Held function, Action<Held> call)
    {
        hearing++;
        try
        {
            Callbacks.Run(function, held => Ui.Compute(() =>
            {
                try
                {
                    call(held);
                }
                catch (Exception e)
                {
                    held.Failed(e);
                }
                return 0;
            }));
        }
        finally
        {
            hearing--;
            if (HasEnded && hearing == 0)
            {
                FreeLater();
            }
        }
    }

    // An event is on its way to its handler.
    internal void Queue<T>(ExtensionEvent<T> of, EventSlot<T> slot, T value)
    {
        if (HasEnded)
        {
            return;
        }
        var tracked = of.Property is { } name ? Track<T>(name) : null;
        if (tracked is not null)
        {
            tracked.Queued++;
        }
        Ui.Post(() => Handle(of, slot, tracked, value), made.Method, made.File, made.Line);
    }

    private void Handle<T>(
        ExtensionEvent<T> of, EventSlot<T> slot, Tracked<T>? tracked, T value)
    {
        if (HasEnded)
        {
            return;
        }
        if (tracked is not null)
        {
            tracked.Queued--;
            tracked.IsHandled = true;
            tracked.Tell(value);
            TellValue(of.Property!, value, of.NameOf);
        }
        // That of now, also if it sets another one while it runs.
        var handler = slot.Handler;
        if (of.NameOf is { } nameOf && nameOf(value) is null)
        {
            Given by = handler is null ? At(of.Method, made.File, made.Line) : handler;
            by.Failed(slot.Unknown(value));
        }
        else if (handler is not null)
        {
            Callbacks.Run(handler, held => EventSlot<T>.Call(held, value));
        }
        if (tracked is not null)
        {
            tracked.IsHandled = false;
            if (tracked.Queued == 0 && !HasEnded)
            {
                Compare(tracked);
            }
        }
        // The turn settles all that this has caused, however many rounds that takes, and what is
        // posted in it has the next one.
        if (of.Heard != null && !HasEnded)
        {
            var place = At($"{of.Method["On".Length..]}Heard", made.File, made.Line);
            Ui.Post(
                () =>
                {
                    if (!HasEnded)
                    {
                        Succeeds(of.Heard(instance), place);
                    }
                },
                place.Method, place.File, place.Line);
        }
    }

    // Called once, when the node goes.
    internal void NodeHasEnded()
    {
        HasEnded = true;
        // Else `Answer` has the instance freed once the library is through with it.
        if (hearing == 0)
        {
            Finish();
        }
    }

    // Frees the instance in the next turn, or with the end of the application. The library has
    // called an internal event, and goes on with the instance when that has returned.
    private void FreeLater()
    {
        var turn = new LastTurn(Finish);
        // The application may have ended, such as within this event.
        if (Native.nva_app_post(
            Ui.Handle, &Callbacks.Nothing, Callbacks.Keep(turn), &Callbacks.ReleaseLast) != 0)
        {
            (left ??= []).Add(this);
        }
        turn.IsPosted = true;
    }

    private static void FreeLeft()
    {
        if (left is { } all)
        {
            left = null;
            all.ForEach(one => one.Finish());
        }
    }

    // Frees the instance, and what the library was given lives until that has returned.
    private void Finish()
    {
        try
        {
            kind.Free(instance);
        }
        catch (Exception e)
        {
            // C is on the stack.
            made.Failed(e);
        }
        foreach (var (_, handle) in slots.Values)
        {
            GCHandle.FromIntPtr(handle).Free();
        }
        slots.Clear();
        properties.Clear();
    }

    // A call of the application, for its errors.
    private sealed class Place(Ui ui, string method, string file, int line)
        : Given(ui, method, file, line)
    {
        private readonly Ui ui = ui;

        internal string Method { get; } = method;

        internal void Wrong(string reason) => ui.Wrong(Method, reason, File, LineOrNone);

        internal new void Check(int status) => ui.Check(status, Method, File, LineOrNone);

        internal ulong Made(ulong handle) => ui.Made(handle, Method, File, LineOrNone);

        // That of none was looked for already.
        private int LineOrNone => Line == 0 ? -1 : Line;
    }
}

// Frees an instance when the library releases it. A post that is refused does so at once, which is
// too early.
internal sealed class LastTurn(Action free)
{
    internal bool IsPosted { get; set; }

    internal void Released()
    {
        if (IsPosted)
        {
            free();
        }
    }
}

// What is known of a property.
internal abstract class Tracked
{
    // How many events wait that tell of a change of it.
    internal int Queued;

    // Whether the handler of such an event runs.
    internal bool IsHandled;

    // The effect with which it follows a signal, what that does, and the effect that did it once
    // more after the last event.
    internal ulong Follows, Again;
    internal Action? Show;

    // Gives the widget a value that was held back while events waited.
    internal Action? Waits;
}

internal sealed class Tracked<T> : Tracked
{
    // What the last event said that the widget has, until it is given something else.
    internal bool IsTold { get; private set; }

    internal T? Told { get; private set; }

    internal void Tell(T value) => (IsTold, Told) = (true, value);

    internal void Forget() => (IsTold, Told) = (false, default);
}

// What the library calls with the value of an event, as it tells that.
internal interface IHears<T>
{
    void Hear(T told);
}

// One event, whose function the library is given once.
internal abstract class EventSlot
{
    internal Held? Handler { get; set; }

    // Whether the handler is that of an internal event, which runs at once.
    internal bool IsInternal { get; set; }

    // The number of a value of an enum.
    internal static int CodeOf<T>(T value) => value is Enum ? Convert.ToInt32(value) : 0;
}

internal class EventSlot<T>(ExtensionInstance instance, ExtensionEvent<T> of) : EventSlot, IHears<T>
{
    private bool isRunning;

    public void Hear(T told)
    {
        if (!IsInternal)
        {
            instance.Queue(of, this, told);
            return;
        }
        // Never within itself, whatever the library does.
        if (instance.HasEnded || isRunning || Handler is not { } handler)
        {
            return;
        }
        isRunning = true;
        try
        {
            instance.Answer(handler, held =>
            {
                if (of.NameOf is { } nameOf && nameOf(told) is null)
                {
                    throw Unknown(told);
                }
                Call(held, told);
            });
        }
        finally
        {
            isRunning = false;
        }
    }

    internal static void Call(Held handler, T value)
    {
        if (value is ValueTuple)
        {
            handler.Call();
        }
        else
        {
            handler.Call(value);
        }
    }

    // A newer library may tell of a value that the binding does not have.
    internal Refused Unknown(T value) => new(
        $"the library tells the value {CodeOf(value)}, which this binding does not know");
}

// That of a truth value or an enum, which are numbers for the library.
internal sealed class CodeSlot<T>(ExtensionInstance instance, ExtensionEvent<T> of)
    : EventSlot<T>(instance, of), IHears<int>
    where T : unmanaged
{
    public void Hear(int told) => Hear(
        typeof(T) == typeof(bool)
            ? (T)(object)(told != 0)
            : System.Runtime.CompilerServices.Unsafe.As<int, T>(ref told));
}
