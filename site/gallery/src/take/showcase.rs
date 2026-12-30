//! Pictures of the applications in `site/showcase`, whole, as somebody uses them.

use std::path::Path;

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
    alt: &'static str,
}

const SCENES: &[Scene] = &[
    Scene {
        program: "fieldbook",
        name: "goldfinch",
        steps: &[&["set-value", "birds", "04"]],
        alt: "A field guide: a library of families, a table of birds with what was seen, and the plate of a goldfinch above its description.",
    },
    Scene {
        program: "fieldbook",
        name: "puffin",
        steps: &[
            &["set-value", "shelves", "Seen this year"],
            &["click", "by-last"],
            &["click", "by-last"],
            &["set-value", "birds", "26"],
            &["set-value", "pages", "diary"],
        ],
        alt: "The birds seen this year, the latest first, beside the plate of a puffin and the diary of its sightings.",
    },
    Scene {
        program: "fieldbook",
        name: "sighting",
        steps: &[
            &["set-value", "birds", "53"],
            &["click", "add"],
            &["set-value", "place", "Orchard"],
            &["set-value", "number", "4"],
            &[
                "set-value",
                "text",
                "In the snow, eating the last rowan berries.",
            ],
        ],
        alt: "A dialog over the field guide that asks for a new sighting of a bullfinch.",
    },
    Scene {
        program: "tremor",
        name: "all",
        steps: &[],
        alt: "Tremor: about 90,000 earthquakes as points on a map of the world, where they draw the edges of the plates, above a table of the same earthquakes.",
    },
    Scene {
        program: "tremor",
        name: "japan",
        steps: &[
            &["set-value", "place", "japan"],
            &["set-value", "magnitude", "6"],
            &["click", "by-magnitude"],
        ],
        alt: "Tremor with the word japan as its filter: only the earthquakes near Japan are left on the map and in the table, the strongest first.",
    },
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
        let shown = windows.iter().copied().reduce(Rect::union);
        Ok((screen.cut(shown.ok_or("no window")?, &windows), scale))
    })
}
