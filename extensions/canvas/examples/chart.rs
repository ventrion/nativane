//! What was sold in each month, of which the user chooses one.
// `draw` gets what the state has, which is a `Vec` and no slice.
#![allow(clippy::ptr_arg)]

use nativane::{App, RunError};
// snippet: chart
use nativane_canvas::{Color, Pen, Rect, canvas};

#[derive(Clone, PartialEq)]
struct Month {
    name: String,
    sold: f64,
}

impl Month {
    fn words(&self) -> String {
        format!("{}: {}", self.name, self.sold)
    }
}

fn draw(pen: &mut Pen, months: &Vec<Month>) {
    let wide = pen.width() / months.len() as f64;
    for (at, month) in months.iter().enumerate() {
        let high = pen.glide(&month.name, month.sold, 0.2);
        let bar = Rect::new(at as f64 * wide, 90.0 - high, wide - 8.0, high);
        let color = match pen.part(&month.name, &month.words(), bar) {
            true => Color::Accent,
            false => Color::Muted,
        };
        pen.fill(color).round_rect(bar, 3.0);
        pen.fill(Color::Text).text(bar.x, 94.0, &month.name);
    }
}
// end: chart

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Chart").run(|ui| {
        let sold = [("Jan", 40.0), ("Feb", 65.0), ("Mar", 82.0), ("Apr", 54.0)];
        let month = |(name, sold): (&str, f64)| Month {
            name: name.into(),
            sold,
        };
        let months = ui.state(sold.map(month).to_vec());
        let chosen = ui.state(String::from("Mar"));

        // snippet: chart
        let chart = canvas(ui, months, draw)
            .id("sales")
            .value(chosen)
            .on_change(move |key| chosen.set(key))
            .accessible_label("Sold in a month")
            .width(268)
            .height(112);
        // end: chart

        let words = months.combine(&chosen, |months, chosen| {
            let month = months.iter().find(|month| month.name == *chosen);
            month.map(Month::words).unwrap_or_default()
        });
        let more = move || months.update(|all| all.iter_mut().for_each(|month| month.sold /= 2.0));
        ui.window().id("main").title("Sales").child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(chart)
                .child(ui.label().id("words").text(words))
                .child(
                    ui.button()
                        .id("halve")
                        .text("Halve")
                        .primary(true)
                        .on_click(more),
                ),
        );
    })
}
