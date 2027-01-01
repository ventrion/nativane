open System.Threading.Tasks
open Nativane

App("org.example.FSharp").Run(fun ui ->
    let count = ui.State 0
    let name = ui.State ""
    let add =
        ui.Button().Text("Add").OnClick(fun () -> count.Value <- count.Value + 1)
    let load =
        ui.Button().Text("Load").OnClick(fun () -> task { do! Task.Delay 5
                                                          count.Value <- 42 } :> Task)
    let label = ui.Label().Text(count.Map(fun n -> $"Count: {n}"))
    ui.Window().Title("Counter").Width(280).Child(
        ui.Column().Gap(12).Align(Align.Stretch).Children(
            label, add, load, ui.TextInput().Value(name).OnChange(name.Set)))
    |> ignore
    let rec wait () =
        if label.Property("text").Contains "42" then
            printfn "F#: %s" (label.Property "text")
            ui.Quit()
        else ui.Post(fun () -> wait ()) |> ignore
    ui.Post(fun () -> ui.Post(fun () -> add.Perform "click"; load.Perform "click"; wait ()) |> ignore) |> ignore)

try App("org.example.FSharp2").Run(fun ui -> ui.Window().Child(ui.Column().Gap(-1)) |> ignore)
with :? InterfaceException as e -> printfn "%s" e.InnerExceptions[0].Message
