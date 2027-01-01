using System;
using Nativane;
using static Scenarios;

// The collection of errors, and handlers that fail, as in `errors.rs` of the program in Rust.
internal static class Failures
{
    // Each mistake is in a line of its own and in this order.
    internal static void Errors(Ui ui)
    {
        var window = ui.Window();
        var column = ui.Column();
        window.Child(column);
        var gone = ui.Button();
        gone.Destroy();
        var count = ui.State(0);
        var other = ui.State(0);

        ui.Checkbox().Width(-4);
        ui.TextInput().Height(-3);
        ui.Label().MinWidth(-2);
        ui.Row().Gap(-8);
        column.Padding(-1);
        gone.Text("too late");
        window.Child(ui.Label());
        // A function that computes must not set a state.
        count.Map(n =>
        {
            other.Set(1);
            return n;
        });
        throw new InvalidOperationException("the application's own error");
    }

    // An interface that would never end.
    internal static void NoWindow(Ui ui) => ui.Label().Text("Alone");

    // Mistakes that are made while the application runs. The handler for errors adds each as a
    // line to the text of the label `errors`.
    internal static void LaterErrors(App app)
    {
        State<string>? errors = null;
        Column? column = null;
        app.OnError(error =>
        {
            errors!.Value += error.Message + "\n";
            // A mistake of the handler itself is printed, and not given to it.
            if (error.Method == "Label.Width")
            {
                column!.Padding(-1);
            }
        }).Run(ui =>
        {
            var log = new Log(ui);
            errors = ui.State("");
            column = ui.Column();
            var isWrong = ui.State(false);
            var gone = ui.Button();
            gone.Destroy();
            var status = ui.Label().Id("status").Text("started");
            ui.Window().Id("main").Child(
                column.Children(
                    Button(ui, log, "wrong", () => column.Gap(-1)),
                    Button(ui, log, "gone", () => gone.Text("x")),
                    Button(ui, log, "signal", () => isWrong.Value = true),
                    // The handler for errors makes a mistake when it gets this one.
                    Button(ui, log, "inner", () => status.Width(-1)),
                    Button(ui, log, "more", () => status.Text("still here")),
                    // The mistake of a later value of a signal.
                    ui.Row().Gap(isWrong.Map(isWrong => isWrong ? -1.0 : 2.0)),
                    status,
                    ui.Label().Id("errors").Text(errors),
                    log.Label()));
        });
    }

    // A handler that throws.
    internal static void FailingHandler(App app)
    {
        State<string>? errors = null;
        app.OnError(error => errors!.Value += error.Message + "\n").Run(ui =>
        {
            var log = new Log(ui);
            errors = ui.State("");
            var did = ui.Label().Id("did");
            var status = ui.Label().Id("status").Text("started");
            ui.Window().Id("main").Child(
                ui.Column().Children(
                    Button(ui, log, "fail", () =>
                    {
                        did.Text("before");
                        throw new InvalidOperationException("the handler fails");
                    }),
                    Button(ui, log, "more", () => status.Text("still here")),
                    did,
                    status,
                    ui.Label().Id("errors").Text(errors),
                    log.Label()));
        });
    }
}
