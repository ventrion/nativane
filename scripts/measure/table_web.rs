//! The Table with 100,000 records that `scripts/measure/table-web.js` measures in a
//! browser, the same as that of `table.rs` for GTK4. The script gives the changes as
//! clicks on buttons.

use nativane::{Align, App, Records, RunError, TextAlign, Ui};

const COUNT: u64 = 100_000;

#[derive(Clone)]
struct File {
    path: String,
    name: String,
    size: u64,
}

fn file(n: u64) -> File {
    File {
        path: format!("src/folder/file-{n}.rs"),
        name: format!("file-{n}.rs"),
        // Out of order.
        size: n.wrapping_mul(7_919) % 100_003,
    }
}

fn build(ui: Ui) {
    let files: Records<File> = ui.records((0..COUNT).map(file), |file| file.path.clone());
    let chosen = ui.state(Vec::new());
    let table = ui.table().accessible_label("Files").multiple(true).grow(1);
    let table = table
        .child(ui.table_column().text("Name").grow(1))
        .child(
            ui.table_column()
                .text("Size")
                .width(90)
                .text_align(TextAlign::End),
        )
        .child(ui.table_column().text("Path").grow(2))
        .records(files, |file| {
            [
                file.name.clone(),
                format!("{} kB", file.size),
                file.path.clone(),
            ]
        })
        .on_change(move |keys| chosen.set(keys));
    let button = |text: &str, run: Box<dyn Fn()>| ui.button().text(text).on_click(run);
    let added = ui.state(COUNT);
    let is_up = ui.state(false);
    let buttons = ui
        .row()
        .child(button(
            "change",
            Box::new(move || {
                files.update("src/folder/file-3.rs", |file| file.size += 1);
            }),
        ))
        .child(button(
            "insert",
            Box::new(move || {
                files.insert(0, file(added.get()));
                added.update(|n| *n += 1);
            }),
        ))
        .child(button(
            "number",
            Box::new(move || {
                is_up.update(|is_up| *is_up = !*is_up);
                match is_up.get() {
                    true => files.sort_by(|a, b| a.size.cmp(&b.size)),
                    false => files.sort_by(|a, b| b.size.cmp(&a.size)),
                }
            }),
        ))
        .child(button(
            "text",
            Box::new(move || {
                is_up.update(|is_up| *is_up = !*is_up);
                match is_up.get() {
                    true => files.sort_by(|a, b| a.name.cmp(&b.name)),
                    false => files.sort_by(|a, b| b.name.cmp(&a.name)),
                }
            }),
        ));
    ui.window().title("Measure").child(
        ui.column()
            .align(Align::Stretch)
            .child(table)
            .child(buttons),
    );
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.MeasureTable").run(build)
}
