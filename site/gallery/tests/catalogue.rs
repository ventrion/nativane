//! The catalogue covers every kind of the spec, on every platform.

use std::cell::RefCell;
use std::rc::Rc;

use nativane::App;
use nativane::untyped::{Application, NodeId};
use nativane_gallery::{APPLICATION, PLATFORMS, SHOTS, Take, build, missing, spec};

/// The names of the kinds of the node and of all in and on it.
fn kinds(app: &Application, node: NodeId, found: &mut Vec<String>) {
    if let Ok(kind) = app.kind(node) {
        found.push(format!("{kind:?}"));
    }
    if let Ok(Some(menu)) = app.context_menu(node) {
        kinds(app, menu, found);
    }
    for child in app.children(node).unwrap_or_default() {
        kinds(app, child, found);
    }
}

#[test]
fn every_kind_of_the_spec_has_a_picture() {
    let spec = spec().expect("the spec");
    let without: Vec<&str> = spec
        .kinds
        .iter()
        .map(|kind| kind.name.as_str())
        .filter(|name| !SHOTS.iter().any(|shot| shot.kind == *name))
        .collect();
    assert!(
        without.is_empty(),
        "no picture for the website of {without:?}: add a shot to site/gallery/src/catalogue.rs \
         and its interface to site/gallery/src/scenes.rs"
    );
}

#[test]
fn every_shot_shows_its_kind() {
    for shot in SHOTS.iter().filter(|shot| shot.take != Take::Example) {
        let id = shot.id();
        // What the application refuses is a fault of the interface.
        let errors = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&errors);
        let (app, headless) = App::new("dev.nativane.Gallery")
            .on_error(move |error| seen.borrow_mut().push(error.to_string()))
            .start_headless({
                let id = id.clone();
                move |ui| build(ui, &id)
            })
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        headless
            .run()
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        assert!(errors.borrow().is_empty(), "{id}: {:?}", errors.borrow());
        let mut found = Vec::new();
        for root in app.roots() {
            kinds(&app, root, &mut found);
        }
        assert!(
            found.iter().any(|kind| kind == shot.kind),
            "the interface of {id} in site/gallery/src/scenes.rs has no {}: {found:?}",
            shot.kind
        );
    }
}

#[test]
fn each_platform_has_a_picture_of_each_kind_or_a_reason() {
    let spec = spec().expect("the spec");
    for shot in SHOTS {
        let kind = spec.kinds.iter().find(|kind| kind.name == shot.kind);
        assert!(
            kind.is_some() || shot.kind == APPLICATION,
            "{}: the spec has no such kind",
            shot.id()
        );
        for platform in PLATFORMS {
            let reason = missing(&spec, shot, platform);
            let is_unfinished =
                kind.is_some_and(|kind| kind.unfinished.iter().any(|p| p == platform));
            assert!(
                !is_unfinished || reason.is_some(),
                "{} is unfinished on {platform}, which the gallery does not say",
                shot.id()
            );
        }
    }
}

#[test]
fn the_files_of_two_shots_differ() {
    let mut ids: Vec<String> = SHOTS.iter().map(|shot| shot.id()).collect();
    ids.sort();
    let count = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), count);
}
