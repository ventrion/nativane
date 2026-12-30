//! The program of the guide "Show 3D": a crystal that the graphics card draws, and nodes
//! that turn and paint it. What draws it is in a file for each platform.

use nativane::{Align, App, RunError, Ui};

use solid::Solid;

// snippet: platforms
// The features are those of Nativane: without the backend there is no screen.
#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "solid_gtk.rs"]
mod solid;
#[cfg(all(windows, feature = "win32"))]
#[path = "solid_win32.rs"]
mod solid;
#[cfg(all(target_os = "macos", feature = "appkit"))]
#[path = "solid_appkit.rs"]
mod solid;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
#[path = "solid_web.rs"]
mod solid;
// OpenGL and WebGL 2 are so much alike that one file draws with both.
#[cfg(any(
    all(target_os = "linux", feature = "gtk"),
    all(target_arch = "wasm32", feature = "web")
))]
#[path = "solid_gl.rs"]
mod solid_gl;
// end: platforms
/// Without a screen there is nothing to draw on, as in the tests of Nativane.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit"),
    all(target_arch = "wasm32", feature = "web")
)))]
#[path = "solid_none.rs"]
mod solid;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Guide3d").run(build)
}

const COLORS: [(&str, [f32; 3]); 3] = [
    ("Amber", [1.0, 0.62, 0.16]),
    ("Sea", [0.13, 0.62, 0.8]),
    ("Rose", [0.9, 0.3, 0.45]),
];

fn build(ui: Ui) {
    // snippet: angle
    let angle = ui.state(20.0);
    // The user has turned it, or it has turned by itself.
    let solid = Solid::new("Crystal", move |degrees| angle.set(degrees));
    // end: angle

    // snippet: host
    let turns = ui.state(false);
    let color = ui.state("Amber".to_owned());
    let host = ui
        .native_host()
        .id("solid")
        .min_width(240)
        .min_height(240)
        .grow(1);
    solid.put_into(host);
    let (shown, painted) = (solid.clone(), solid.clone());
    host.follow(angle, move |degrees| shown.show(*degrees))
        .follow(color, move |name| {
            let color = COLORS.iter().find(|color| color.0 == name);
            painted.paint(color.unwrap_or(&COLORS[0]).1);
        })
        .follow(turns, move |turns| solid.turn(*turns));
    // end: host

    let controls = ui
        .column()
        .gap(12)
        .width(180)
        .child(
            ui.label()
                .id("degrees")
                .text(angle.map(|degrees| format!("Turned by {degrees:.0}°"))),
        )
        .child(
            ui.slider()
                .id("angle")
                .accessible_label("Angle")
                .maximum(360)
                .value(angle)
                .on_change(move |degrees| angle.set(degrees)),
        )
        .child(
            ui.checkbox()
                .id("turns")
                .text("Turn by itself")
                .checked(turns)
                .on_change(move |on| turns.set(on)),
        )
        .child(
            ui.select()
                .id("color")
                .accessible_label("Color")
                .options(COLORS.map(|(name, _)| name.to_owned()).to_vec())
                .value(color)
                .on_change(move |name| color.set(name)),
        );
    ui.window().id("main").title("A crystal").child(
        ui.row()
            .padding(16)
            .gap(16)
            .align(Align::Stretch)
            .child(host)
            .child(controls),
    );
}
