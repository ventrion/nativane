// As much of a Nativane before this one as the generated code of a bare extension takes. All but
// the constructor of Extension, which never changes, has a parameter that there is no more.
using System;

namespace Nativane
{
    public sealed class Ui;

    public sealed class Signal<T>;
}

namespace Nativane.Extensions
{
    public abstract class Extension<TSelf>
    {
        protected Extension(Ui ui, int frame, Func<ExtensionKind> kind, string file, int line) =>
            throw new NotSupportedException();

        protected ExtensionInstance Instance => throw new NotSupportedException();
    }

    public sealed unsafe class ExtensionLibrary
    {
        public const int Frame = 0;

        public ExtensionLibrary(
            string name, uint needs, delegate*<uint> version, delegate*<byte*> lastError,
            bool isGone = true)
        {
        }
    }

    public sealed unsafe class ExtensionKind
    {
        public ExtensionKind(
            ExtensionLibrary library, string name, delegate*<nint> make,
            delegate*<nint, nint> widget, delegate*<nint, void> free, bool isGone = true)
        {
        }
    }

    public sealed class ExtensionInstance
    {
        public void Set<T>(
            ExtensionProperty<T> property, T value, string file, int line, bool isGone = true)
        {
        }

        public void Bind<T>(
            ExtensionProperty<T> property, Signal<T> signal, string file, int line,
            bool isGone = true)
        {
        }
    }

    public static unsafe class ExtensionProperty
    {
        public static ExtensionProperty<double> Number(
            string name, string method, delegate*<nint, double, int> set, bool isGone = true) =>
            throw new NotSupportedException();
    }

    public abstract class ExtensionProperty<T>;
}
