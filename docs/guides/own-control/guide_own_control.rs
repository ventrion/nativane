//! The program of the guide "A control of your own": a rating with stars that the
//! application draws itself. The control is in a file for each platform.

use nativane::{Align, App, Part, Rect, RunError, Ui};

use stars::Stars;

// snippet: platforms
// The features are those of Nativane: without the backend there is no screen.
#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "stars_gtk.rs"]
mod stars;
#[cfg(all(windows, feature = "win32"))]
#[path = "stars_win32.rs"]
mod stars;
#[cfg(all(target_os = "macos", feature = "appkit"))]
#[path = "stars_appkit.rs"]
mod stars;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
#[path = "stars_web.rs"]
mod stars;
// end: platforms
/// Without a screen there is nothing to draw on, as in the tests of Nativane.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit"),
    all(target_arch = "wasm32", feature = "web")
)))]
#[path = "stars_none.rs"]
mod stars;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideOwnControl").run(build)
}

/// What a number of stars is called.
fn in_words(stars: u32) -> String {
    match stars {
        0 => "No stars".to_owned(),
        1 => "1 star".to_owned(),
        _ => format!("{stars} stars"),
    }
}

fn build(ui: Ui) {
    // snippet: rating
    let rating = ui.state(3);
    // The control has changed by itself when it calls this.
    let stars = Stars::new("Rating", move |value| rating.set(value));
    // end: rating

    // snippet: host
    let is_locked = ui.state(false);
    let host = ui
        .native_host()
        .id("stars")
        .enabled(is_locked.map(|is_locked| !is_locked));
    stars.put_into(host);
    // Every change gets to the control through these, wherever it comes from.
    let shown = stars.clone();
    host.follow(rating, move |value| shown.show(*value))
        .follow(is_locked, move |is_locked| stars.enable(!is_locked));
    // end: host

    // snippet: agent
    // What the user can do with the mouse and the keys, an agent does with these.
    let star = |value: u32| Part {
        name: value.to_string(),
        text: in_words(value),
        frame: Rect {
            x: f64::from(value - 1) * 28.0,
            y: 0.0,
            width: 24.0,
            height: 24.0,
        },
    };
    host.kind_name("Rating")
        .value(rating.map(|value| value.to_string()))
        .on_set_value(move |value| {
            if let Ok(value @ 0..=5) = value.parse() {
                rating.set(value);
            }
        })
        .parts(move || (1..=5).map(star).collect())
        .on_click_part(move |star| rating.set(star.parse().unwrap_or_default()));
    // end: agent

    let lock = ui
        .checkbox()
        .id("locked")
        .text("Keep this rating")
        .checked(is_locked)
        .on_change(move |on| is_locked.set(on));
    let clear = ui.button().id("clear").text("Clear");
    ui.window()
        .id("main")
        .title("Rate a film")
        .width(320)
        .child(
            ui.column()
                .padding(16)
                .gap(12)
                .child(ui.label().text("Metropolis (1927)"))
                .child(
                    ui.row().gap(12).align(Align::Center).child(host).child(
                        ui.label()
                            .id("rating")
                            .text(rating.map(|value| in_words(*value))),
                    ),
                )
                .child(lock)
                .child(clear.on_click(move || rating.set(0))),
        );
}
