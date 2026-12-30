from nativane import App, Ui


def build(ui: Ui) -> None:
    number = 0
    things: dict[int, dict] = {}
    choice = ui.state("All")
    open_count = ui.state(0)
    text = ui.state("")

    def count() -> None:
        open_count.set(sum(not t["done"].get() for t in things.values()))

    def add() -> None:
        nonlocal number
        if not text.get().strip():
            return
        number += 1
        n = number
        done = ui.state(False)

        def toggle(on: bool) -> None:
            done.set(on)
            count()

        def remove() -> None:
            things.pop(n)["row"].destroy()
            count()

        shown = choice.combine(done, lambda c, d: c == "All" or d == (c == "Done"))
        row = ui.row().gap(8).visible(shown).children([
            ui.checkbox().id(f"done-{n}").text(text.get()).checked(done).on_change(toggle),
            ui.button().id(f"remove-{n}").text("Remove").on_click(remove),
        ])
        things[n] = {"done": done, "row": row}
        rows.child(row)
        text.set("")
        count()

    rows = ui.column().gap(4)
    ui.window().id("main").title("To do").child(ui.column().padding(12).gap(8).children([
        ui.row().gap(8).children([
            ui.text_input().id("new").accessible_label("New thing").value(text).on_change(text.set).on_submit(add).grow(1),
            ui.button().id("add").text("Add").on_click(add),
        ]),
        ui.select().id("filter").accessible_label("Shown").options(["All", "Open", "Done"]).value(choice).on_change(choice.set),
        rows,
        ui.label().id("count").text(open_count.map(lambda n: f"{n} open")),
    ]))


App("dev.nativane.Todo").run(build)
