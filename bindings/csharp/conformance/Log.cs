using System.Collections.Generic;
using System.Globalization;
using Nativane;

// What the handlers of a scenario have been told, for the suite to see: the text of a Label
// that is not visible. It is `Log` of the crate `nativane-conformance` in C#.
internal sealed class Log(Ui ui)
{
    private readonly State<string> lines = ui.State("");

    // It has to be somewhere in a window.
    internal Label Label() => ui.Label().Id("log").Visible(false).Text(lines);

    // Says that the handler of an event at the node with this id runs.
    internal void Event(string id, string name) => lines.Value += $"{id}.{name}\n";

    // The same for an event that carries a value.
    internal void Event(string id, string name, string value) => Event(id, $"{name}: {value}");

    internal void Event(string id, string name, bool value) =>
        Event(id, name, value ? "true" : "false");

    internal void Event(string id, string name, double value) =>
        Event(id, name, value.ToString(CultureInfo.InvariantCulture));

    internal void Event(string id, string name, IReadOnlyList<string> value) =>
        Event(id, name, string.Join(' ', value));
}
