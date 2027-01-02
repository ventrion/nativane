// The counter in F#, with the same package.
open Nativane

App("dev.nativane.Counter").Run(fun ui ->
    let count = ui.State 0
    let shown = ui.Label().Id("count").Text(count.Map(fun n -> $"Count: {n}"))
    let reset = ui.Button().Id("reset").Text("Reset").OnClick(fun () -> count.Value <- 0)

    let increment =
        ui.Button().Id("increment").Text("Increment").OnClick(fun () -> count.Value <- count.Value + 1)

    ui.Window().Id("main").Title("Counter").Width(280).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            shown,
            ui.Row().Gap(8).Justify(Justify.End).Children(reset, increment)
        )
    )
    |> ignore)
