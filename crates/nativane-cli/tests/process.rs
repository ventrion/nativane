//! The real binary against an application in a process of its own: the example
//! `sign_up` of the inspection crate, which `cargo test` has built.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::fs::File;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use support::{App, FakeApp, Place, code, err, out};

const ENABLING: &str = "NATIVANE_INSPECT=1";

/// The result that `--json` has printed, on one line.
fn parsed(output: &Output) -> Value {
    let text = out(output);
    assert_eq!(text.matches('\n').count(), 1, "{text}");
    assert!(text.ends_with('\n'));
    serde_json::from_str(&text).unwrap()
}

/// The targets that a listing prints, which are quoted if they need to be.
fn targets(listing: &str) -> Vec<&str> {
    let lines = listing.lines().map(str::trim_start);
    lines.map(|line| line.split_once("  ").unwrap().0).collect()
}

/// Nothing but the line breaks of the listing controls the terminal.
fn assert_harmless(text: &str) {
    let found = text.chars().find(|c| c.is_control() && *c != '\n');
    assert_eq!(found, None, "{text:?}");
}

#[test]
fn tree_prints_a_line_for_each_node() {
    let place = Place::new();
    let _app = App::start(&place);
    let tree = place.run(&["tree"]);
    assert_eq!(code(&tree), 0, "{}", err(&tree));
    assert_eq!(
        out(&tree),
        concat!(
            "main  Window  \"Sign up\"  0,0 184x120\n",
            "  'main/column[0]'  Column  0,0 184x120\n",
            "    name  TextInput  value=\"\"  8,8 160x24\n",
            "    terms  Checkbox  \"I accept the terms\"  8,40 168x16\n",
            "    submit  Button  \"Submit application\"  8,64 120x24  disabled\n",
            "    status  Label  8,96 0x16\n",
        )
    );
    assert_eq!(err(&tree), "");

    let json = parsed(&place.run(&["tree", "--json"]));
    assert_eq!(json["backend"], "headless");
    assert_eq!(json["roots"][0]["properties"]["title"], "Sign up");
}

#[test]
fn every_printed_target_can_be_pasted_back_into_a_shell() {
    let place = Place::new();
    let _app = App::start(&place);
    let tree = out(&place.run(&["tree"]));
    for target in targets(&tree) {
        let node = place.shell(&format!("\"$NATIVANE\" node {target}"));
        assert_eq!(code(&node), 0, "{target}: {}", err(&node));
        assert_eq!(targets(&out(&node))[0], target);
    }
}

#[test]
fn node_prints_the_subtree_with_all_properties() {
    let place = Place::new();
    let _app = App::start(&place);
    let node = place.run(&["node", "main/column[0]"]);
    assert_eq!(code(&node), 0, "{}", err(&node));
    let listing = out(&node);
    let mut lines = listing.lines();
    assert_eq!(
        lines.next(),
        Some("'main/column[0]'  Column  gap=8  padding=[8,8,8,8]  0,0 184x120")
    );
    assert_eq!(
        lines.next(),
        Some("  name  TextInput  value=\"\"  placeholder=\"Your name\"  8,8 160x24")
    );
    assert_eq!(lines.count(), 3);

    let json = parsed(&place.run(&["node", "submit", "--json"]));
    assert_eq!(json["path"], "main/column[0]/button[0]");
    assert_eq!(json["enabled"], false);
}

#[test]
fn issues_are_listed_and_change_the_exit_code() {
    let place = Place::new();
    let _app = App::start(&place);
    let issues = place.run(&["issues"]);
    assert_eq!(code(&issues), 1, "{}", err(&issues));
    let listing = out(&issues);
    let kinds: Vec<_> = listing
        .lines()
        .map(|line| {
            let mut parts = line.splitn(3, "  ");
            (parts.next().unwrap(), parts.next().unwrap())
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("name", "missing_accessible_name"),
            ("submit", "text_clipped")
        ]
    );
    assert!(listing.contains("make it at least 160 wide"), "{listing}");

    let json = place.run(&["issues", "--json"]);
    assert_eq!(code(&json), 1);
    assert_eq!(parsed(&json)["issues"][1]["type"], "text_clipped");
}

#[test]
fn an_application_without_issues() {
    let place = Place::new();
    let _app = FakeApp::start(&place, |_| Ok(json!({ "issues": [] })));
    let issues = place.run(&["issues"]);
    assert_eq!((code(&issues), out(&issues).as_str()), (0, ""));
    assert!(err(&issues).contains("no issues"));
    let json = place.run(&["issues", "--json"]);
    assert_eq!(code(&json), 0);
    assert_eq!(parsed(&json), json!({ "issues": [] }));
}

#[test]
fn the_actions_operate_the_application() {
    let place = Place::new();
    let mut app = App::start(&place);
    let succeed = |arguments: &[&str]| {
        let output = place.run(arguments);
        assert_eq!(code(&output), 0, "{arguments:?}: {}", err(&output));
        out(&output)
    };
    assert_eq!(
        succeed(&["set-value", "name", "Ada"]),
        "name  TextInput  value=\"Ada\"  8,8 160x24\n"
    );
    assert_eq!(
        succeed(&["toggle", "terms"]),
        "terms  Checkbox  \"I accept the terms\"  8,40 168x16  checked\n"
    );
    assert_eq!(
        succeed(&["click", "submit"]),
        "submit  Button  \"Submit application\"  8,64 120x24\n"
    );
    assert!(succeed(&["tree"]).contains("status  Label  \"Ada\""));
    assert!(succeed(&["focus", "submit"]).ends_with("  focused\n"));
    assert!(succeed(&["submit", "name"]).starts_with("name  TextInput"));

    // A Checkbox takes a truth value, any other control the text.
    assert!(!succeed(&["set-value", "terms", "false"]).contains("checked"));
    assert!(succeed(&["set-value", "terms", "true"]).contains("checked"));
    // It is as wanted already, and stays so.
    let again = place.run(&["set-value", "terms", "true", "--json"]);
    assert_eq!(code(&again), 0, "{}", err(&again));
    assert_eq!(parsed(&again)["node"]["properties"]["checked"], true);
    assert!(err(&again).contains("checked already"), "{}", err(&again));
    let wrong = place.run(&["set-value", "terms", "yes"]);
    assert_eq!(code(&wrong), 2);
    assert!(err(&wrong).contains("`true` or `false`"), "{}", err(&wrong));
    assert!(succeed(&["set-value", "name", "-5"]).contains("value=\"-5\""));
    assert!(succeed(&["set-value", "name", "true"]).contains("value=\"true\""));

    let json = parsed(&place.run(&["click", "submit", "--json"]));
    assert_eq!(json["node"]["id"], "submit");

    let close = place.run(&["close", "main"]);
    assert_eq!((code(&close), out(&close).as_str()), (0, ""));
    assert!(err(&close).contains("main is gone"), "{}", err(&close));
    assert!(app.wait().success());
}

#[test]
fn a_refusal_says_why_and_what_to_do() {
    let place = Place::new();
    let _app = App::start(&place);
    let cases: &[(&[&str], &[&str])] = &[
        (&["click", "submit"], &["(disabled)", "enables it"]),
        (&["toggle", "name"], &["(unsupported)", "kind"]),
        (&["click", "nothing"], &["no node has", "\"tree\""]),
        (&["node", "nothing"], &["no node has"]),
        (&["set-value", "nothing", "x"], &["no node has"]),
        (
            &["screenshot", "--output", "unused.png"],
            &["(unsupported)"],
        ),
    ];
    for (arguments, expected) in cases {
        let output = place.run(arguments);
        assert_eq!(code(&output), 3, "{arguments:?}: {}", err(&output));
        assert_eq!(out(&output), "", "{arguments:?}");
        for part in *expected {
            assert!(
                err(&output).contains(part),
                "{arguments:?}: {}",
                err(&output)
            );
        }
    }
    assert!(!place.path().join("unused.png").exists());
}

#[test]
fn several_applications_need_a_choice() {
    let place = Place::new();
    let first = App::start(&place);
    let second = App::start(&place);
    let output = place.run(&["tree"]);
    assert_eq!((code(&output), out(&output).as_str()), (2, ""));
    let message = err(&output);
    assert!(message.contains("--pid <PID>"), "{message}");
    for app in [&first, &second] {
        let line = format!("  {}  cli_sign_up  \"Sign up\"", app.pid());
        assert!(message.contains(&line), "{message}");
    }

    let pid = first.pid().to_string();
    let chosen = place.run(&["set-value", "name", "first", "--pid", &pid]);
    assert_eq!(code(&chosen), 0, "{}", err(&chosen));
    let other = second.pid().to_string();
    let tree = out(&place.run(&["--pid", &other, "tree"]));
    assert!(tree.contains("value=\"\""), "{tree}");
}

#[test]
fn without_an_application_it_says_how_to_get_one() {
    let place = Place::new();
    for arguments in [&["tree"] as &[_], &["issues"], &["tree", "--pid", "1"]] {
        let output = place.run(arguments);
        assert_eq!((code(&output), out(&output).as_str()), (3, ""));
        let message = err(&output);
        assert!(message.contains(ENABLING), "{message}");
        assert!(message.contains("inspection feature"), "{message}");
    }
    let _app = App::start(&place);
    let output = place.run(&["tree", "--pid", "1"]);
    assert_eq!(code(&output), 3);
    assert!(err(&output).contains("with pid 1"), "{}", err(&output));
}

#[test]
fn wrong_usage_and_the_help_that_names_the_exit_codes() {
    let place = Place::new();
    let wrong: &[&[&str]] = &[
        &[],
        &["dance"],
        &["click"],
        &["set-value", "name"],
        &["tree", "--pid", "me"],
        &["screenshot", "--force"],
        &["screenshot", "--json", "--output", "a.png"],
    ];
    for arguments in wrong {
        let output = place.run(arguments);
        assert_eq!(code(&output), 2, "{arguments:?}: {}", err(&output));
        assert_eq!(out(&output), "", "{arguments:?}");
    }
    for help in ["-h", "--help"] {
        let output = place.run(&[help]);
        assert_eq!(code(&output), 0);
        let text = out(&output);
        for part in [
            "0  success",
            "1  issues found",
            "2  wrong usage",
            "3  failed",
            ENABLING,
        ] {
            assert!(text.contains(part), "{help}: {text}");
        }
    }
}

#[test]
fn text_of_the_application_cannot_drive_the_terminal() {
    const HOSTILE: &str = "a\u{1b}[31mred\r\nnext\u{9b}2J\u{7f}\u{202e}end";
    let place = Place::new();
    let _app = App::start(&place);
    for arguments in [
        &["set-value", "name", HOSTILE] as &[_],
        &["toggle", "terms"],
        // Copies the name into the label `status`.
        &["click", "submit"],
    ] {
        let output = place.run(arguments);
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert_harmless(&out(&output));
    }
    for command in [&["tree"] as &[_], &["node", "status"], &["issues"]] {
        let output = place.run(command);
        assert_harmless(&out(&output));
        assert_harmless(&err(&output));
        let mut json = command.to_vec();
        json.push("--json");
        let json = place.run(&json);
        assert_harmless(&out(&json));
        parsed(&json);
    }
    // One line for each node, and the text is all there.
    let tree = out(&place.run(&["tree"]));
    assert_eq!(tree.lines().count(), 6, "{tree}");
    let written = r#""a\u{1b}[31mred\r\nnext\u{9b}2J\u{7f}\u{202e}end""#;
    assert!(
        tree.contains(&format!("status  Label  {written}")),
        "{tree}"
    );
    let json = parsed(&place.run(&["node", "status", "--json"]));
    assert_eq!(json["properties"]["text"], HOSTILE);
}

#[test]
fn hostile_names_paths_and_messages_are_written_out() {
    let place = Place::new();
    let node = |id: &str, path: &str| {
        json!({
            "id": id, "path": path, "kind": "Button", "visible": true, "enabled": true,
            "focused": false, "frame": null, "window_frame": null, "properties": {},
            "issues": [], "children": []
        })
    };
    // The same id twice, one that looks like an option, one with a quote and a
    // line break, and a root whose path has to be quoted.
    let mut root = node("-it's\u{1b}", "-it's\u{1b}");
    root["children"] = json!([
        node("twice", "r/button[0]"),
        node("twice", "r/button[1]"),
        node("a\nb", "r/button[2]"),
        node("it's", "r/button[3]"),
    ]);
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("tree") => Ok(json!({ "backend": "fake", "roots": [root] })),
        Some("node") => Err(json!({
            "code": -32002,
            "message": "fits\u{1b}[2J several",
            "data": { "paths": ["-r/button[0]", "r/button[1]"] }
        })),
        _ => Ok(json!({ "node": null, "turn_error": "broke\u{1b}]0;title\u{7}" })),
    });

    let tree = place.run(&["tree"]);
    assert_eq!(code(&tree), 0, "{}", err(&tree));
    let listing = out(&tree);
    assert_harmless(&listing);
    assert_eq!(
        targets(&listing),
        [
            r"$'/-it\'s\x1b'",
            "'r/button[0]'",
            "'r/button[1]'",
            "'r/button[2]'",
            r"'it'\''s'",
        ]
    );
    let echoed = place.shell(&format!("printf %s {}", targets(&listing)[0]));
    assert_eq!(out(&echoed), "/-it's\u{1b}");

    let ambiguous = place.run(&["node", "twice"]);
    assert_eq!(code(&ambiguous), 3);
    let message = err(&ambiguous);
    assert_harmless(&message);
    assert!(
        message.contains("'/-r/button[0]'\n  'r/button[1]'"),
        "{message}"
    );

    let broken = place.run(&["click", "x"]);
    assert_eq!(code(&broken), 3);
    let message = err(&broken);
    assert_harmless(&message);
    assert!(message.contains(r"broke\u{1b}]0;title\u{7}"), "{message}");
}

#[test]
fn a_reader_that_has_gone_is_no_error() {
    let place = Place::new();
    let _app = App::start(&place);
    let cases: &[(&[&str], i32)] = &[
        (&["tree"], 0),
        (&["tree", "--json"], 0),
        (&["issues"], 1),
        (&["--help"], 0),
    ];
    for (arguments, expected) in cases {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut command = place.command(arguments);
        command.stdout(writer).stderr(Stdio::piped());
        let output = support::finish(command);
        assert_eq!(code(&output), *expected, "{arguments:?}: {}", err(&output));
        assert_eq!(err(&output), "", "{arguments:?}");
    }
}

#[test]
fn screenshot_writes_the_picture() {
    // Not text, as a PNG is not.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\xff";
    const BASE64: &str = "iVBORw0KGgoA/w==";
    let place = Place::new();
    let _app = FakeApp::start(&place, |request| {
        assert_eq!(request["method"], "screenshot");
        Ok(json!({ "png": BASE64 }))
    });
    let file = place.path().join("picture.png");

    let piped = place.run(&["screenshot"]);
    assert_eq!((code(&piped), piped.stdout.as_slice()), (0, PNG));
    let written = place.run(&["screenshot", "main", "--output", "picture.png"]);
    assert_eq!((code(&written), out(&written).as_str()), (0, ""));
    assert_eq!(std::fs::read(&file).unwrap(), PNG);

    std::fs::write(&file, "keep").unwrap();
    let refused = place.run(&["screenshot", "-o", "picture.png"]);
    assert_eq!(code(&refused), 2);
    assert!(err(&refused).contains("--force"), "{}", err(&refused));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
    let forced = place.run(&["screenshot", "-o", "picture.png", "--force"]);
    assert_eq!(code(&forced), 0, "{}", err(&forced));
    assert_eq!(std::fs::read(&file).unwrap(), PNG);

    let nowhere = place.run(&["screenshot", "-o", "no/such/picture.png"]);
    assert_eq!(code(&nowhere), 3, "{}", err(&nowhere));
    assert_eq!(
        parsed(&place.run(&["screenshot", "--json"])),
        json!({ "png": BASE64 })
    );
}

#[test]
fn screenshot_does_not_write_to_a_terminal() {
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

    let controller = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&controller).unwrap();
    unlockpt(&controller).unwrap();
    let name = ptsname(&controller, Vec::new()).unwrap();
    let terminal = File::options()
        .read(true)
        .write(true)
        .open(name.to_str().unwrap())
        .unwrap();

    // Said before looking for an application.
    let place = Place::new();
    let mut command: Command = place.command(&["screenshot"]);
    command.stdout(terminal).stderr(Stdio::piped());
    let output = support::finish(command);
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("--output"), "{}", err(&output));
}
