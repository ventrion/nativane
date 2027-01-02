namespace Nativane;

/// <summary>A handle of a node. Every method changes the node at once.</summary>
/// <remarks>
/// It has no members that a property of the spec could hide: what the methods of the
/// kinds need is in <c>Calls</c>.
/// </remarks>
public abstract class Node : INode
{
    internal readonly Ui Ui;

    private protected Node(Ui ui, ulong handle)
    {
        Ui = ui;
        Handle = handle;
    }

    /// <summary>The <c>nva_node</c> of the C ABI, for tools and tests, or 0 if the node could not
    /// be made, which is an error of its own. An application does not need it.</summary>
    public ulong Handle { get; }

    Node INode.Node => this;
}

/// <summary>A node as a value of a parameter. Only the handles of Nativane are one.</summary>
public interface INode
{
    internal Node Node { get; }
}
