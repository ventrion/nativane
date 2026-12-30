//! The dialog that asks for a sighting, and the file that all are exported to.

use nativane::{Align, Justify, Ui, Window};

use crate::data::{self, BIRDS, Bird, Sighting};

/// The largest number that the slider offers.
const MANY: f64 = 50.0;

pub fn ask(ui: Ui, window: Window, bird: &Bird, add: impl Fn(Sighting) + 'static) {
    let draft = ui.state(Sighting {
        key: String::new(),
        bird: bird.key.into(),
        date: "2026-12-30".into(),
        place: String::new(),
        count: 1,
        how: "Seen".into(),
        note: String::new(),
    });
    let is_complete =
        draft.map(|draft| data::written(&draft.date).is_some() && !draft.place.trim().is_empty());

    let dialog = ui.dialog().id("sighting").title("New sighting").width(440);
    let label = |text: &str| ui.label().text(text);
    let form = ui
        .grid()
        .columns(2)
        .gap(10)
        .align(Align::Center)
        .child(label("Bird"))
        .child(
            ui.select()
                .id("bird")
                .accessible_label("Bird")
                .grow(1)
                .options(BIRDS.iter().map(|bird| bird.name).collect::<Vec<_>>())
                .value(draft.map(|draft| {
                    let bird = data::bird(&draft.bird);
                    bird.map(|bird| bird.name.to_owned()).unwrap_or_default()
                }))
                .on_change(move |name| {
                    if let Some(bird) = BIRDS.iter().find(|bird| bird.name == name) {
                        draft.update(|draft| draft.bird = bird.key.into());
                    }
                }),
        )
        .child(label("Date"))
        .child(
            ui.text_input()
                .id("date")
                .accessible_label("Date")
                .placeholder("2026-12-30")
                .grow(1)
                .value(draft.map(|draft| draft.date.clone()))
                .on_change(move |date| draft.update(|draft| draft.date = date)),
        )
        .child(label("Place"))
        .child(
            ui.text_input()
                .id("place")
                .accessible_label("Place")
                .grow(1)
                .value(draft.map(|draft| draft.place.clone()))
                .on_change(move |place| draft.update(|draft| draft.place = place)),
        )
        .child(label("How many"))
        .child(
            ui.row()
                .gap(8)
                .grow(1)
                .align(Align::Center)
                .child(
                    ui.slider()
                        .id("number")
                        .accessible_label("How many")
                        .grow(1)
                        .minimum(1)
                        .maximum(MANY)
                        .step(1)
                        .value(draft.map(|draft| f64::from(draft.count)))
                        .on_change(move |count| draft.update(|draft| draft.count = count as u32)),
                )
                .child(
                    ui.label()
                        .width(28)
                        .text(draft.map(|draft| draft.count.to_string())),
                ),
        )
        .child(label("How"))
        .child(
            ui.radio_group()
                .id("how")
                .accessible_label("How")
                .options(["Seen", "Heard", "Both"])
                .value(draft.map(|draft| draft.how.clone()))
                .on_change(move |how| draft.update(|draft| draft.how = how)),
        )
        .child(label("Note"))
        .child(
            ui.text_area()
                .id("text")
                .accessible_label("Note")
                .grow(1)
                .height(72)
                .value(draft.map(|draft| draft.note.clone()))
                .on_change(move |note| draft.update(|draft| draft.note = note)),
        );
    let cancel = ui
        .button()
        .id("cancel")
        .text("Cancel")
        .on_click(move || dialog.close());
    let confirm = ui
        .button()
        .id("confirm")
        .text("Add sighting")
        .primary(true)
        .enabled(is_complete)
        .on_click(move || {
            add(draft.get());
            dialog.close();
        });
    let buttons = ui
        .row()
        .gap(8)
        .justify(Justify::End)
        .children([cancel, confirm]);
    dialog
        .child(
            ui.column()
                .padding(16)
                .gap(16)
                .align(Align::Stretch)
                .child(form)
                .child(buttons),
        )
        .open(window);
}

pub fn to_csv(sightings: &[Sighting]) -> String {
    let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let mut csv = String::from("date,bird,place,count,how,note\n");
    for sighting in sightings {
        let bird = data::bird(&sighting.bird).map_or("", |bird| bird.name);
        let count = sighting.count.to_string();
        let fields = [
            &sighting.date,
            bird,
            &sighting.place,
            &count,
            &sighting.how,
            &sighting.note,
        ];
        csv.push_str(&fields.map(quoted).join(","));
        csv.push('\n');
    }
    csv
}
