//! The lists of the pictures, after runs that have taken all of them or only some.
#![cfg(not(target_arch = "wasm32"))]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// A directory of its own for a test, empty.
fn directory(name: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// What a run writes: the list of a platform, and its pictures.
fn run(directory: &Path, platform: &str, states: &[&str], revision: &str) {
    let pictures = states.iter().map(|state| {
        let file = format!("{platform}/light/Label-{state}.png");
        let place = directory.join(&file);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(place, revision).unwrap();
        json!({
            "kind": "Label", "state": state, "platform": platform, "scheme": "light",
            "file": file, "revision": revision,
        })
    });
    let missing = json!([{ "kind": "Menu", "state": "bar", "platform": platform, "reason": "-" }]);
    let list = json!({
        "pictures": pictures.collect::<Vec<_>>(), "missing": missing, "failed": [],
    });
    let file = directory.join(format!("gallery.{platform}.json"));
    std::fs::write(file, list.to_string()).unwrap();
}

fn gallery(arguments: &[&Path], command: &str) {
    let status = Command::new(env!("CARGO_BIN_EXE_nativane-gallery"))
        .arg(command)
        .args(arguments)
        .status()
        .unwrap();
    assert!(status.success(), "{command}: {status}");
}

/// Each picture of `gallery.json` with its revision, in the order of their names.
fn pictures(directory: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(directory.join("gallery.json")).unwrap();
    let list: Value = serde_json::from_str(&text).unwrap();
    let pictures = list["pictures"].as_array().unwrap().iter();
    let mut all: Vec<String> = pictures
        .map(|one| {
            let file = one["file"].as_str().unwrap();
            let revision = one["revision"].as_str().unwrap();
            // The list tells of the picture that is there.
            assert_eq!(
                std::fs::read_to_string(directory.join(file)).unwrap(),
                revision
            );
            format!("{file} {revision}")
        })
        .collect();
    all.sort();
    all
}

const AFTER: [&str; 4] = [
    "gtk/light/Label-normal.png old",
    "gtk/light/Label-title.png new",
    "gtk/light/Label-wrapped.png new",
    "web/light/Label-normal.png old",
];

#[test]
fn a_merge_keeps_what_a_partial_run_has_taken() {
    let (all, new) = (directory("partial"), directory("partial-new"));
    run(&all, "gtk", &["normal", "wrapped"], "old");
    run(&all, "web", &["normal"], "old");
    gallery(&[&all], "merge");

    run(&new, "gtk", &["wrapped", "title"], "new");
    gallery(&[&new, &all], "update");
    assert_eq!(pictures(&all), AFTER);

    gallery(&[&all], "merge");
    assert_eq!(pictures(&all), AFTER);
}

/// The branch `site-media` has `gallery.json` and no list of a platform.
#[test]
fn a_merge_keeps_the_platforms_without_a_list() {
    let (all, new) = (directory("fetched"), directory("fetched-new"));
    run(&all, "gtk", &["normal", "wrapped"], "old");
    run(&all, "web", &["normal"], "old");
    gallery(&[&all], "merge");
    for platform in ["gtk", "web"] {
        std::fs::remove_file(all.join(format!("gallery.{platform}.json"))).unwrap();
    }

    run(&new, "gtk", &["wrapped", "title"], "new");
    gallery(&[&new, &all], "update");
    assert_eq!(pictures(&all), AFTER);

    // A whole run of one platform.
    run(&all, "web", &["normal"], "whole");
    gallery(&[&all], "merge");
    let mut after = AFTER.map(String::from);
    after[3] = "web/light/Label-normal.png whole".into();
    assert_eq!(pictures(&all), after);
}
