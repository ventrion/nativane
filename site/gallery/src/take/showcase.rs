//! Pictures of the applications in `site/showcase`, whole, as somebody uses them.

use std::path::Path;
use std::time::{Duration, Instant};

use nativane_gallery::SCHEMES;
use serde_json::json;

use super::app::{App, Programs};
use super::image::{Picture, Rect};
use super::{Platform, Result, platform, revision, settled};

/// An application in a state that is worth a picture.
struct Scene {
    program: &'static str,
    name: &'static str,
    /// The commands of `nativane` that lead there.
    steps: &'static [&'static [&'static str]],
    /// Whether the picture is of the dialog alone.
    is_dialog: bool,
    alt: &'static str,
}

const SCENES: &[Scene] = &[
    Scene {
        program: "fieldbook",
        name: "recent",
        steps: &[
            &["set-value", "shelves", "Seen this year"],
            &["click", "by-last"],
            &["click", "by-last"],
            &["set-value", "birds", "04"],
            &["focus", "birds"],
        ],
        is_dialog: false,
        alt: "Fieldbook, a field guide: the birds seen this year, the latest first, beside the old plate of a goldfinch and what the book says about it.",
    },
    Scene {
        program: "fieldbook",
        name: "puffin",
        steps: &[
            &["set-value", "birds", "26"],
            &["set-value", "pages", "diary"],
            &["focus", "birds"],
        ],
        is_dialog: false,
        alt: "Fieldbook with all its birds, beside the plate of a puffin and the diary of when it was seen.",
    },
    Scene {
        program: "fieldbook",
        name: "sighting",
        steps: SIGHTING,
        is_dialog: false,
        alt: "A dialog over the field guide that asks for a new sighting of a bullfinch.",
    },
    Scene {
        program: "fieldbook",
        name: "dialog",
        steps: SIGHTING,
        is_dialog: true,
        alt: "The dialog for a new sighting: a list of birds, two text fields, a slider, three radio buttons, a note and two buttons.",
    },
    Scene {
        program: "tremor",
        name: "all",
        steps: &[],
        is_dialog: false,
        alt: "Tremor: 89,878 earthquakes as points on a map of the world, where they draw the edges of the plates, above a table of the same earthquakes.",
    },
    Scene {
        program: "tremor",
        name: "japan",
        steps: &[
            &["set-value", "place", "japan"],
            &["set-value", "magnitude", "6"],
            &["click", "by-magnitude"],
        ],
        is_dialog: false,
        alt: "Tremor with the word japan as its filter: only the earthquakes near Japan are left on the map and in the table, the strongest first.",
    },
];

const SIGHTING: &[&[&str]] = &[
    &["set-value", "birds", "53"],
    &["click", "add"],
    &["set-value", "place", "Orchard"],
    &["set-value", "number", "4"],
    &[
        "set-value",
        "text",
        "In the snow, eating the last rowan berries.",
    ],
];

pub fn take(name: &str, directory: &Path, only: &[&str]) -> Result<()> {
    std::fs::create_dir_all(directory)?;
    let programs = Programs::beside_this_one()?;
    let mut platform = platform(name, directory)?;
    let (mut pictures, mut failed) = (Vec::new(), Vec::new());
    for scheme in SCHEMES {
        for scene in SCENES {
            let id = format!("{}-{}", scene.program, scene.name);
            if !only.is_empty() && !only.contains(&id.as_str()) {
                continue;
            }
            let file = format!("{name}/{scheme}/{id}.png");
            let taken =
                picture(&mut *platform, &programs, scheme, scene).and_then(|(picture, scale)| {
                    picture.write(&directory.join(&file))?;
                    Ok((picture, scale))
                });
            match taken {
                Ok((picture, scale)) => {
                    println!("{file} {}x{} @{scale}", picture.width, picture.height);
                    pictures.push(json!({
                        "program": scene.program, "scene": scene.name, "platform": name,
                        "scheme": scheme, "file": file, "width": picture.width,
                        "height": picture.height, "scale": scale, "alt": scene.alt,
                        "revision": revision(),
                    }));
                }
                Err(error) => {
                    eprintln!("FAILED {file}: {error}");
                    failed.push(format!("{file}: {error}"));
                }
            }
            let list = json!({ "pictures": pictures, "failed": failed });
            std::fs::write(
                directory.join(format!("showcase.{name}.json")),
                serde_json::to_string_pretty(&list)?,
            )?;
        }
    }
    let _ = std::fs::remove_file(directory.join("screen.png"));
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("{} pictures failed:\n{}", failed.len(), failed.join("\n")).into())
    }
}

fn picture(
    platform: &mut dyn Platform,
    programs: &Programs,
    scheme: &str,
    scene: &Scene,
) -> Result<(Picture, f64)> {
    let mut command = programs.showcase(scene.program);
    platform.scheme(scheme, &mut command)?;
    let mut app = App::start(command, &programs.nativane())?;
    let pid = app.pid();
    app.wait_for("a window", |_| {
        Ok((!platform.windows(pid)?.is_empty()).then_some(()))
    })?;
    app.reach()?;
    platform.arrange(pid)?;
    let scale = match platform.screen_scale()? {
        Some(scale) => scale,
        None => {
            let own = Picture::read(app.call(&["screenshot", "main"])?.as_slice())?;
            (own.width as f64 / app.frame("main")?[2] * 4.0).round() / 4.0
        }
    };
    for step in scene.steps {
        app.call(step)?;
    }
    // A dialog that has opened has to be placed.
    platform.arrange(pid)?;
    settled(|| {
        let windows = platform.windows(pid)?;
        let screen = platform.screen(pid)?;
        let shown = if scene.is_dialog {
            windows.iter().copied().min_by_key(|rect| rect.w * rect.h)
        } else {
            windows.iter().copied().reduce(Rect::union)
        };
        let shown = shown.ok_or("no window")?;
        let keep = if scene.is_dialog {
            vec![shown]
        } else {
            windows
        };
        Ok((screen.cut(shown, &keep), scale))
    })
}

/// What the user does in the recording: a command of `nativane`, and how long
/// to look at what it has done, in milliseconds.
const RECORDING: &[(&[&str], u64)] = &[
    (&["focus", "place"], 1400),
    (&["set-value", "place", "j"], 230),
    (&["set-value", "place", "ja"], 200),
    (&["set-value", "place", "jap"], 210),
    (&["set-value", "place", "japa"], 180),
    (&["set-value", "place", "japan"], 1500),
    (&["click", "by-magnitude"], 1700),
    (&["click", "all"], 1100),
    (&["set-value", "depth", "Deep, below 300 km"], 1700),
    (&["set-value", "depth", "Any depth"], 700),
    (&["set-value", "magnitude", "5.4"], 60),
    (&["set-value", "magnitude", "5.8"], 60),
    (&["set-value", "magnitude", "6.2"], 60),
    (&["set-value", "magnitude", "6.6"], 60),
    (&["set-value", "magnitude", "7"], 60),
    (&["set-value", "magnitude", "7.4"], 60),
    (&["set-value", "magnitude", "7.8"], 1700),
    (&["click", "all"], 400),
    (&["click", "by-time"], 1000),
];

/// Records Tremor from the screen as it runs: each picture that differs from the
/// one before, and when it came. `publish.py` makes a film of them.
pub fn record(name: &str, directory: &Path, only: &[&str]) -> Result<()> {
    let programs = Programs::beside_this_one()?;
    let mut platform = platform(name, directory)?;
    for scheme in SCHEMES {
        if !only.is_empty() && !only.contains(&scheme) {
            continue;
        }
        let mut command = programs.showcase("tremor");
        platform.scheme(scheme, &mut command)?;
        let mut app = App::start(command, &programs.nativane())?;
        let pid = app.pid();
        app.wait_for("a window", |_| {
            Ok((!platform.windows(pid)?.is_empty()).then_some(()))
        })?;
        app.reach()?;
        platform.arrange(pid)?;
        settled(|| Ok((platform.screen(pid)?, 1.0)))?;
        let window = *platform.windows(pid)?.first().ok_or("no window")?;

        let mut frames: Vec<(Duration, Picture)> = Vec::new();
        let start = Instant::now();
        let mut until = Duration::ZERO;
        for (step, pause) in RECORDING {
            until += Duration::from_millis(*pause);
            let asked = start.elapsed();
            app.call(step)?;
            println!(
                "{}: {} ms",
                step.join(" "),
                (start.elapsed() - asked).as_millis()
            );
            loop {
                let time = start.elapsed();
                let picture = platform.glance(pid, window)?;
                if frames.last().is_none_or(|(_, last)| *last != picture) {
                    frames.push((time, picture));
                }
                // What takes longer than its pause does not shorten the next.
                if start.elapsed() >= until {
                    until = start.elapsed();
                    break;
                }
            }
        }
        let end = start.elapsed().as_millis() as u64;
        let to = directory.join(format!("{name}/{scheme}/tremor"));
        // Those of an earlier recording may be more.
        let _ = std::fs::remove_dir_all(&to);
        std::fs::create_dir_all(&to)?;
        let mut times = Vec::new();
        for (index, (time, picture)) in frames.iter().enumerate() {
            let file = format!("{index:03}.png");
            picture.write_quickly(&to.join(&file))?;
            times.push(json!({ "file": file, "ms": time.as_millis() as u64 }));
        }
        let film = json!({ "frames": times, "end": end });
        std::fs::write(to.join("film.json"), serde_json::to_string(&film)?)?;
        println!("{}: {} pictures", to.display(), frames.len());
    }
    Ok(())
}
