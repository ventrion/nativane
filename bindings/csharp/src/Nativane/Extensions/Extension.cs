using System;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;

namespace Nativane.Extensions;

/// <summary>What the handle of an extension has as every <see cref="NativeHost"/> has it: a node
/// that shows a widget of a library of its own.</summary>
/// <remarks>
/// <c>nativane-bindgen</c> writes the class of a kind from the description of the extension. It
/// gives itself as <typeparamref name="TSelf"/>, so that a chain of methods goes on with it:
/// <c>public sealed class Gauge : Extension&lt;Gauge&gt;</c>. An application uses such a class, and
/// nothing else of this namespace.
/// <para>Before version 1.0 a package with an extension is for one minor version of Nativane, as
/// the library of an extension is.</para>
/// </remarks>
/// <typeparam name="TSelf">The class itself.</typeparam>
public abstract partial class Extension<TSelf> : Node, IChild
    where TSelf : Extension<TSelf>
{
    // Its errors name who calls it.
    static Extension() => NativaneException.AddBinding(typeof(TSelf).Assembly);

    /// <summary>Makes the node with an instance of the library. If that fails, which is an error of
    /// <c>new</c>, the handle can be used without another one.</summary>
    /// <remarks>It looks at <paramref name="frame"/> before it calls anything of the package, whose
    /// calls of another Nativane may not be there. So this is the one signature that never changes,
    /// with all types in it, whatever <see cref="ExtensionLibrary.Frame"/> is.</remarks>
    /// <param name="ui">That of the application.</param>
    /// <param name="frame"><see cref="ExtensionLibrary.Frame"/>.</param>
    /// <param name="kind">Returns what the library has for the class.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    /// <exception cref="NativaneException">The package was made for another Nativane. It is thrown,
    /// as no method of the class could be called either.</exception>
    protected Extension(Ui ui, int frame, Func<ExtensionKind> kind, string file, int line)
        : base(
            ui,
            ExtensionInstance.Make(
                ui, KindOf(frame, kind, file, line), file, line, out var instance)) =>
        Instance = instance;

    /// <summary>The instance of the library, for the code of the extension.</summary>
    protected ExtensionInstance Instance { get; }

    private TSelf Self => (TSelf)this;

    private static ExtensionKind KindOf(
        int frame, Func<ExtensionKind> kind, string file, int line) =>
        ExtensionLibrary.ProblemOf(frame) is { } problem
            ? throw new NativaneException($"{typeof(TSelf).Name}.new", problem, file, line)
            : kind();

    /// <inheritdoc cref="NativeHost.Follow{T}(Signal{T}, Action{T}, string, int)"/>
    public TSelf Follow<T>(
        Signal<T> signal,
        Action<T> show,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        Calls.Follow(this, signal, show, Instance.Named("Follow"), file, line);
        return Self;
    }

    /// <inheritdoc cref="NativeHost.Follow{T}(Signal{T}, Action{T}, string, int)"/>
    public TSelf Follow<T>(
        Signal<T> signal,
        Func<T, Task> show,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        Calls.Follow(this, signal, show, Instance.Named("Follow"), file, line);
        return Self;
    }
}
