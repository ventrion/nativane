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
    /// <param name="ui">That of the application.</param>
    /// <param name="kind">What the library has for the class.</param>
    /// <param name="file">The source file of the call.</param>
    /// <param name="line">Its line.</param>
    protected Extension(Ui ui, ExtensionKind kind, string file, int line)
        : base(ui, ExtensionInstance.Make(ui, kind, file, line, out var instance)) =>
        Instance = instance;

    /// <summary>The instance of the library, for the code of the extension.</summary>
    protected ExtensionInstance Instance { get; }

    private TSelf Self => (TSelf)this;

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
