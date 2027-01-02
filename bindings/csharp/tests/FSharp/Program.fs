// The binding as somebody has it who writes F#: a state, a signal made of it, records, a handler
// that is a task, errors with their lines, a length and insets. It acts as the user itself, and
// fails if something is not as it should be.
open System
open System.Collections.Generic
open System.Diagnostics
open System.Runtime.InteropServices
open System.Threading.Tasks
open Nativane

[<DllImport("nativane_ffi")>]
extern int nva_test_perform(uint64 node, [<MarshalAs(UnmanagedType.LPUTF8Str)>] string action)

[<DllImport("nativane_ffi")>]
extern nativeint nva_test_property(uint64 node, [<MarshalAs(UnmanagedType.LPUTF8Str)>] string name)

[<DllImport("nativane_ffi")>]
extern nativeint nva_test_rows(uint64 node)

type Item = { Name: string; Count: int }

let check what (expected: 'T) (found: 'T) =
    if expected <> found then
        failwith $"{what}: expected {expected}, found {found}"

let click (node: Node) =
    check "the click" 0 (nva_test_perform (node.Handle, "click"))

let text (address: nativeint) =
    match Marshal.PtrToStringUTF8 address with
    | null -> ""
    | text -> text

/// The value of a property as Rust shows it.
let property name (node: Node) =
    text (nva_test_property (node.Handle, name))

/// Lets the application go on until something is as expected.
let until what isSo =
    task {
        let watch = Stopwatch.StartNew()

        while not (isSo ()) do
            if watch.Elapsed.TotalSeconds > 10.0 then
                failwith $"{what} does not come"

            do! Task.Yield()
    }

let errors = List<NativaneException>()
let mutable failure: exn option = Some(Exception "it has ended too soon")

App("dev.nativane.FSharp")
    .OnError(fun error -> errors.Add error)
    .Run(fun ui ->
        let count = ui.State 0
        let items = ui.Records([ { Name = "Nut"; Count = 2 } ], fun item -> item.Name)
        let label = ui.Label().Text(count.Map(fun n -> $"Count: {n}"))
        let add = ui.Button().Text("Add").OnClick(fun () -> count.Value <- count.Value + 1)

        let load =
            ui.Button().Text("Load").OnClick(fun () ->
                task {
                    do! Task.Delay 1
                    count.Value <- 40
                    items.Update("Nut", fun item -> { item with Count = count.Value }) |> ignore
                }
                :> Task)

        let row = ui.Row().Padding(Insets(Top = 4, Left = 2)).Height(20)
        row.Width(100).Width(Length.Auto) |> ignore
        let firstWrong = int __LINE__ + 1
        let wrong = ui.Button().Text("Wrong").OnClick(fun () -> row.Gap -1 |> ignore)
        let failing = ui.Button().Text("Fail").OnClick(fun () -> failwith "no luck")

        let table =
            ui.Table()
                .AccessibleLabel("Stock")
                .Height(100)
                .Children(ui.TableColumn().Text("Name").Grow(1), ui.TableColumn().Text("Count"))
                .Records(items, fun item -> [ item.Name; string item.Count ])

        ui.Window().Title("F#").Width(320).Child(
            ui.Column().Padding(16).Children(label, add, load, row, wrong, failing, table)
        )
        |> ignore

        let shown (label: Label) = (property "text" label).Split('"')[1]
        let rows () = text (nva_test_rows table.Handle)

        let operate () =
            task {
                try
                    // In the first turn there are no controls yet.
                    do! Task.Yield()
                    do! Task.Yield()
                    let insets = "Insets { top: 4.0, right: 0.0, bottom: 0.0, left: 2.0 }"
                    check "the insets" $"Insets({insets})" (property "padding" row)
                    check "the width" "Length(Length(None))" (property "width" row)
                    check "the height" "Length(Length(Some(20.0)))" (property "height" row)
                    click add
                    do! until "the click" (fun () -> shown label = "Count: 1")
                    click load
                    do! until "the end of the task" (fun () -> shown label = "Count: 40")
                    do! until "the record" (fun () -> rows().EndsWith "Nut=Nut|40")
                    click wrong
                    do! until "the wrong call" (fun () -> errors.Count = 1)
                    click failing
                    do! until "the exception" (fun () -> errors.Count = 2)
                    let places = [ for e in errors -> $"{e.Method} {e.Line - firstWrong}" ]
                    check "the errors" [ "Row.Gap 0"; "Button.OnClick 1" ] places
                    failure <- None
                with error ->
                    failure <- Some error

                ui.Quit()
            }
            :> Task

        ui.Post operate |> ignore)

match failure with
| Some error -> raise (Exception("the program in F# has failed", error))
| None -> ()
