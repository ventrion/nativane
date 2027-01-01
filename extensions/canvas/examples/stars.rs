//! A rating with stars.

use std::f64::consts::PI;

use nativane::{App, RunError};
use nativane_canvas::{Color, Pen, Rect, canvas};

fn corner(star: i32, n: i32) -> (f64, f64) {
    let angle = f64::from(n * 36 - 90) * PI / 180.0;
    let radius = if n % 2 == 1 { 4.8 } else { 10.5 };
    let x = f64::from(28 * star + 12) + radius * angle.cos();
    (x, 12.6 + radius * angle.sin())
}

fn in_words(stars: i32) -> String {
    match stars {
        1 => "1 star".into(),
        _ => format!("{stars} stars"),
    }
}

fn draw(pen: &mut Pen, rating: &i32) {
    let filled = pen.glide("filled", f64::from(*rating), 0.2);
    for star in 0..5 {
        let frame = Rect::new(f64::from(28 * star), 0.0, 28.0, 26.0);
        pen.part(&(star + 1).to_string(), &in_words(star + 1), frame);
        let points: Vec<_> = (0..10).map(|n| corner(star, n)).collect();
        let full = (filled - f64::from(star)).clamp(0.0, 1.0);
        pen.fill(Color::Accent.opacity(full)).polygon(&points);
        pen.stroke(Color::Accent, 1.5).polygon(&points);
    }
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Stars").run(|ui| {
        let rating = ui.state(3);
        let is_open = ui.state(true);
        let stars = canvas(ui, rating, draw)
            .id("rating")
            .value(rating.map(i32::to_string))
            .on_change(move |key| rating.set(key.parse().unwrap_or(0)))
            .accessible_label("Rating")
            .enabled(is_open)
            .width(140)
            .height(26);

        ui.window().id("main").title("Stars").width(240).child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(stars)
                .child(ui.label().id("words").text(rating.map(|n| in_words(*n))))
                .child(
                    ui.button()
                        .id("none")
                        .text("None")
                        .on_click(move || rating.set(0)),
                )
                .child(
                    ui.checkbox()
                        .id("open")
                        .text("Open")
                        .checked(is_open)
                        .on_change(move |is| is_open.set(is)),
                ),
        );
    })
}
