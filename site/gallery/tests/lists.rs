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

/// A list as a run writes it, with what it could not take.
fn without_pictures(directory: &Path, platform: &str, missing: Value, failed: Value) {
    let list = json!({ "pictures": [], "missing": missing, "failed": failed });
    let file = directory.join(format!("gallery.{platform}.json"));
    std::fs::write(file, list.to_string()).unwrap();
}

fn reason(platform: &str, kind: &str, reason: &str) -> Value {
    json!({ "kind": kind, "state": "bar", "platform": platform, "reason": reason })
}

/// What `gallery.json` says of a platform under `missing` or `failed`, sorted.
fn told(directory: &Path, key: &str, platform: &str) -> Vec<String> {
    let text = std::fs::read_to_string(directory.join("gallery.json")).unwrap();
    let list: Value = serde_json::from_str(&text).unwrap();
    let mut told: Vec<String> = list[key]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|one| match one.as_str() {
            Some(text) => text.starts_with(platform).then(|| text.into()),
            None => (one["platform"] == platform).then(|| {
                let word = |key: &str| one[key].as_str().unwrap().to_owned();
                format!("{}: {}", word("kind"), word("reason"))
            }),
        })
        .collect();
    told.sort();
    told
}

/// A run of a shot that the platform does not have gives a reason and no picture.
#[test]
fn a_run_with_reasons_only_is_kept() {
    let (all, new) = (directory("reasons"), directory("reasons-new"));
    run(&all, "gtk", &["normal"], "old");
    run(&all, "web", &["normal"], "old");
    gallery(&[&all], "merge");
    let before = pictures(&all);

    // The web has pictures already, macOS has nothing yet.
    let absent = |platform| json!([reason(platform, "Tabs", "not there")]);
    without_pictures(&new, "web", absent("web"), json!([]));
    without_pictures(&new, "appkit", absent("appkit"), json!([]));
    gallery(&[&new, &all], "update");
    for _ in 0..2 {
        assert_eq!(pictures(&all), before);
        assert_eq!(told(&all, "missing", "web"), ["Menu: -", "Tabs: not there"]);
        assert_eq!(told(&all, "missing", "appkit"), ["Tabs: not there"]);
        gallery(&[&all], "merge");
    }
}

/// The reason of the last run counts, and none is given for a picture that is there.
#[test]
fn a_newer_reason_takes_the_place_of_the_old_one() {
    let (all, new) = (directory("newer"), directory("newer-new"));
    run(&all, "web", &["normal"], "old");
    gallery(&[&all], "merge");
    let mut shown = reason("web", "Label", "not there");
    shown["state"] = "normal".into();
    let missing = json!([reason("web", "Menu", "newer"), shown]);
    without_pictures(&new, "web", missing, json!([]));
    gallery(&[&new, &all], "update");
    assert_eq!(told(&all, "missing", "web"), ["Menu: newer"]);
    assert_eq!(pictures(&all), ["web/light/Label-normal.png old"]);
}

/// What has failed is told until the same picture is taken.
#[test]
fn a_failure_is_kept_until_the_picture_is_taken() {
    let (all, new) = (directory("failed"), directory("failed-new"));
    run(&all, "gtk", &["normal"], "old");
    gallery(&[&all], "merge");
    let failure = "gtk/light/Label-title.png: no window";
    without_pictures(&new, "gtk", json!([]), json!([failure]));
    gallery(&[&new, &all], "update");
    for _ in 0..2 {
        assert_eq!(told(&all, "failed", "gtk"), [failure]);
        gallery(&[&all], "merge");
    }

    let again = directory("failed-again");
    run(&again, "gtk", &["title"], "new");
    gallery(&[&again, &all], "update");
    assert_eq!(told(&all, "failed", "gtk"), Vec::<String>::new());
    assert_eq!(pictures(&all).len(), 2);
}
