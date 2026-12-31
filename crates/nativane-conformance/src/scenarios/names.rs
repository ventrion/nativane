//! A Label that names the control beside it.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const NAMES: Scenario = Scenario {
    name: "names",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let label = |id: &str| ui.label().id(format!("of_{id}"));
    let (text, own) = (ui.state("City".to_owned()), ui.state(String::new()));
    let shown = ui.state(true);
    let city = ui.text_input().id("city").accessible_label(own);
    let of_city = label("city").text(text).visible(shown).names(city);
    let notes = ui.text_area().id("notes");
    let of_notes = label("notes").text("Notes").names(notes);
    let volume = ui.slider().id("volume");
    let size = ui.select().id("size").options(["A4", "A5"]);
    let color = ui.radio_group().id("color").options(["Red", "Blue"]);
    let done = ui.progress_bar().id("done");
    let rooms = ui.records([1], |room: &i32| room.to_string());
    let rooms = ui
        .list()
        .id("rooms")
        .height(40)
        .records(rooms, move |room| {
            let field = ui.checkbox().id("in_row");
            let name = ui.label().text(format!("Room {}", room.get()));
            ui.row().child(name.names(field)).child(field)
        });
    let button = |id: &str| ui.button().id(id).text(id);
    let form = ui
        .grid()
        .columns(2)
        .gap(8)
        .child(of_city)
        .child(city)
        .child(of_notes)
        .child(notes)
        .child(label("volume").text("Volume").names(volume))
        .child(volume)
        .child(label("size").text("Size").names(size))
        .child(size)
        .child(label("color").text("Color").names(color))
        .child(color)
        .child(label("done").text("Done").names(done))
        .child(done)
        .child(label("rooms").text("Rooms").names(rooms))
        .child(rooms);
    let actions = ui
        .row()
        .gap(8)
        .child(button("change").on_click(move || {
            log.event("change", "click");
            text.set("Town".to_owned());
        }))
        .child(button("own").on_click(move || {
            log.event("own", "click");
            own.set("Where you live".to_owned());
        }))
        .child(button("hide").on_click(move || {
            log.event("hide", "click");
            own.set(String::new());
            shown.set(false);
        }))
        .child(button("away").on_click(move || {
            log.event("away", "click");
            of_city.detach();
            text.set("Place".to_owned());
        }))
        .child(button("end").on_click(move || {
            log.event("end", "click");
            of_city.destroy();
        }))
        .child(button("take").on_click(move || {
            log.event("take", "click");
            of_notes.names(city);
        }));
    ui.window()
        .id("main")
        .child(ui.column().child(form).child(actions).child(log.label()));
}

fn check(ui: &mut Driver) {
    // Nothing here has a name of its own but the Buttons and the Labels.
    ui.expect_issues(&[]);
    for (id, name) in [
        ("city", "City"),
        ("notes", "Notes"),
        ("volume", "Volume"),
        ("size", "Size"),
        ("color", "Color"),
        ("done", "Done"),
        ("rooms", "Rooms"),
        ("in_row", "Room 1"),
    ] {
        ui.expect_name(id, name);
    }
    let city = "main/column[0]/grid[0]/text_input[0]";
    ui.expect("of_city", PropertyId::Names, city);

    ui.click("change", &["change.click"]);
    ui.expect_name("city", "Town");
    // One of its own wins, and the other is back when that goes.
    ui.click("own", &["own.click"]);
    ui.expect_name("city", "");
    ui.expect("city", PropertyId::AccessibleLabel, "Where you live");
    ui.click("hide", &["hide.click"]);
    ui.expect_shown("of_city", false);
    ui.expect_name("city", "Town");
    // The Label is in no window any more.
    ui.click("away", &["away.click"]);
    ui.expect_name("city", "Place");
    ui.expect_issues(&[]);

    ui.click("end", &["end.click"]);
    ui.expect_name("city", "");
    ui.expect_issues(&["city: missing_accessible_name"]);
    ui.click("take", &["take.click"]);
    ui.expect_name("city", "Notes");
    ui.expect("of_notes", PropertyId::Names, city);
    ui.expect_issues(&["notes: missing_accessible_name"]);
}
