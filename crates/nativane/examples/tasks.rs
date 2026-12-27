//! A list of tasks: add one with Enter, tick it off, remove it, count the open
//! ones, and show only those.

// snippet: tasks
use std::collections::BTreeMap;

use nativane::{Align, App, Child, RunError, State, Ui};

/// Whether each task is done, by its number. The data of all rows is in one
/// state, because a state is never freed.
type Tasks = BTreeMap<u32, bool>;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Tasks").run(build)
}

fn build(ui: Ui) {
    let made = ui.state(0);
    let tasks = ui.state(Tasks::new());
    let draft = ui.state(String::new());
    let is_open_only = ui.state(false);

    let list = ui.column().id("list").gap(4).align(Align::Stretch);
    let input = ui
        .text_input()
        .id("new")
        .accessible_label("New task")
        .placeholder("What is to do?")
        .grow(1)
        .value(draft)
        .on_change(move |text| draft.set(text))
        .focus();

    // The same for Enter in the input and for the button.
    let add = move || {
        let title = draft.get().trim().to_owned();
        if title.is_empty() {
            return;
        }
        let number = made.get() + 1;
        made.set(number);
        tasks.update(|all| {
            all.insert(number, false);
        });
        list.child(row(ui, number, &title, tasks, is_open_only));
        draft.set(String::new());
        input.focus();
    };
    input.on_submit(add);

    let open = tasks.map(|all| all.values().filter(|is_done| !**is_done).count());

    ui.window().id("main").title("Tasks").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(
                ui.row().gap(8).child(input).child(
                    ui.button()
                        .id("add")
                        .text("Add")
                        .enabled(draft.map(|text| !text.trim().is_empty()))
                        .on_click(add),
                ),
            )
            .child(list)
            .child(
                ui.row()
                    .gap(8)
                    .align(Align::Center)
                    .child(
                        ui.label()
                            .id("count")
                            .grow(1)
                            .text(open.map(|open| format!("{open} open"))),
                    )
                    .child(
                        ui.checkbox()
                            .id("open-only")
                            .text("Open only")
                            .on_change(move |is_on| is_open_only.set(is_on)),
                    ),
            ),
    );
}

// snippet: row
/// One row of the list. What removes it takes its data out of the state too.
fn row(
    ui: Ui,
    number: u32,
    title: &str,
    tasks: State<Tasks>,
    is_open_only: State<bool>,
) -> impl Child {
    let row = ui
        .row()
        .id(format!("task-{number}"))
        .gap(8)
        .align(Align::Center);
    let is_hidden = is_open_only.combine(&tasks, move |open_only, all| {
        *open_only && all.get(&number) == Some(&true)
    });
    row.visible(is_hidden.map(|is_hidden| !is_hidden))
        .child(
            ui.checkbox()
                .id(format!("done-{number}"))
                .text(title)
                .grow(1)
                .on_change(move |is_done| {
                    tasks.update(|all| {
                        all.insert(number, is_done);
                    });
                }),
        )
        .child(
            ui.button()
                .id(format!("remove-{number}"))
                .text("Remove")
                .on_click(move || {
                    tasks.update(|all| {
                        all.remove(&number);
                    });
                    row.destroy();
                }),
        )
}
// end: row
// end: tasks
