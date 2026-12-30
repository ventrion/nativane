//! The program of the guide "A control of your own": a rating with stars that the
//! application draws itself. The control is in a file for each platform.

use nativane::{Align, App, RunError, Ui};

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
    stars.show(rating.get());
    // Every other change goes through this, as nothing tells the control of it.
    let rate = {
        let stars = stars.clone();
        move |value| {
            rating.set(value);
            stars.show(value);
        }
    };
    // end: rating

    // snippet: menu
    // What the user can do with the mouse and the keys, an agent does with these.
    let menu = ui.menu();
    for value in 0..=5 {
        let rate = rate.clone();
        menu.child(
            ui.menu_item()
                .id(format!("rate-{value}"))
                .text(in_words(value))
                .on_click(move || rate(value)),
        );
    }
    // end: menu

    // snippet: host
    let is_locked = ui.state(false);
    let host = ui
        .native_host()
        .id("stars")
        .enabled(is_locked.map(|is_locked| !is_locked))
        .context_menu(menu);
    stars.put_into(host);
    // end: host

    let lock = ui
        .checkbox()
        .id("locked")
        .text("Keep this rating")
        .checked(is_locked)
        .on_change(move |on| {
            is_locked.set(on);
            stars.enable(!on);
        });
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
                .child(clear.on_click(move || rate(0))),
        );
}

/// Without a screen there is nothing to draw on.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit"),
    all(target_arch = "wasm32", feature = "web")
)))]
mod stars {
    #[derive(Clone)]
    pub struct Stars;

    impl Stars {
        pub fn new(_: &str, _: impl Fn(u32) + 'static) -> Stars {
            Stars
        }

        pub fn put_into(&self, _: nativane::NativeHost) {}

        pub fn show(&self, _: u32) {}

        pub fn enable(&self, _: bool) {}
    }
}
