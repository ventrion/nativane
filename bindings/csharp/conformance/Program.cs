// The program in C# of the suite for bindings. The comment in
// crates/nativane-conformance/src/bin/nativane-binding/main.rs says what it does, and the same
// program in Rust there what each interface is for.
using System;
using System.Linq;
using Nativane;

var app = new App("dev.nativane.Binding");
switch (args.LastOrDefault())
{
    case "every": app.Run(Every.Build); break;
    case "signals": app.Run(Scenarios.Signals); break;
    case "children": app.Run(Scenarios.Children); break;
    case "records": app.Run(Scenarios.Records); break;
    case "list": app.Run(Scenarios.List); break;
    case "windows": app.Run(Scenarios.Windows); break;
    case "scrolling": app.Run(Scenarios.Scrolling); break;
    case "context_menu": app.Run(Scenarios.ContextMenu); break;
    case "clipboard": app.Run(Scenarios.Clipboard); break;
    case "quit": app.Run(Scenarios.Quit); break;
    case "errors": app.Run(Failures.Errors); break;
    case "no_window": app.Run(Failures.NoWindow); break;
    case "later_errors": Failures.LaterErrors(app); break;
    case "failing_handler": Failures.FailingHandler(app); break;
    case "content": app.Run(Outside.Content); break;
    case "post": app.Run(Outside.Post); break;
    case "flood": app.Run(Outside.Flood); break;
    case var other: throw new ArgumentException($"there is no scenario \"{other}\"");
}
