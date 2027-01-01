namespace Nativane;

/// <summary>A handle of a node. Every method changes the node at once.</summary>
/// <remarks>
/// It has no members that a property of the spec could hide: what the methods of the
/// kinds need is in <c>Calls</c>.
/// </remarks>
public abstract class Node : INode
{
    internal readonly Ui Ui;

    // 0 for a node that could not be made.
    internal readonly ulong Handle;

    private protected Node(Ui ui, ulong handle)
    {
        Ui = ui;
        Handle = handle;
    }

    Node INode.Node => this;
}

/// <summary>A node as a value of a parameter. Only the handles of Nativane are one.</summary>
public interface INode
{
    internal Node Node { get; }
}
