//! The real binary against an application in a process of its own: the example
//! `sign_up` of the inspection crate, which `cargo test` has built.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

#[cfg(unix)]
use std::fs::File;
use std::path::{MAIN_SEPARATOR_STR, Path};
use std::process::{Command, Output, Stdio};

#[cfg(unix)]
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use serde_json::{Value, json};
use support::{App, FakeApp, HANG_UP, Place, code, err, out};

const ENABLING: &str = "NATIVANE_INSPECT=1";

/// A shell may or may not read its arguments as UTF-8. Only a shell of a Unix
/// system is tried: that is what targets are quoted for.
#[cfg(unix)]
const LOCALES: [&str; 2] = ["C", "C.UTF-8"];

/// Characters without a shape of their own, or that steer what is around them,
/// of each kind: controls, format characters, separators, other spaces,
/// unassigned, private use, others that are ignored, and at the end all of
/// Unicode's Bidi_Control.
const UNSEEN: &str = concat!(
    "\u{1b}\u{7f}\u{9b}",
    "\u{ad}\u{200b}\u{200c}\u{200d}\u{feff}\u{e0001}",
    "\u{2028}\u{2029}",
    "\u{a0}\u{3000}",
    "\u{378}",
    "\u{e000}\u{10fffd}",
    "\u{34f}\u{3164}\u{fe0f}",
    "\u{61c}\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}",
    "\u{2066}\u{2067}\u{2068}\u{2069}",
);

/// Text that is to be read as it is: letters with marks, joined or not, and
/// pictures.
const SEEN: &str = "\u{e9} e\u{301} \u{6f22} \u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{1f389}";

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

/// Nothing but the line breaks of the listing controls the terminal, and nothing
/// is there that cannot be seen.
fn assert_harmless(text: &str) {
    let found = text
        .chars()
        .find(|c| *c != '\n' && (c.is_control() || UNSEEN.contains(*c)));
    assert_eq!(found, None, "{text:?}");
}

/// A node as an application reports it, shown nowhere.
fn button(id: &str, path: &str) -> Value {
    json!({
        "id": id, "path": path, "kind": "Button", "visible": true, "enabled": true,
        "focused": false, "frame": null, "window_frame": null, "properties": {},
        "issues": [], "children": []
    })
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
#[cfg(unix)]
fn every_printed_target_can_be_pasted_back_into_a_shell() {
    let place = Place::new();
    let _app = App::start(&place);
    let tree = out(&place.run(&["tree"]));
    for (target, locale) in targets(&tree)
        .into_iter()
        .flat_map(|t| LOCALES.map(|l| (t, l)))
    {
        let node = place.shell(locale, &format!("\"$NATIVANE\" node {target}"));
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
fn resize_prints_the_window_at_its_new_size() {
    let place = Place::new();
    let _app = App::start(&place);
    let line = |arguments: &[&str]| {
        let output = place.run(arguments);
        assert_eq!(code(&output), 0, "{arguments:?}: {}", err(&output));
        out(&output)
    };
    let wide = line(&["resize", "main", "600x400"]);
    assert!(
        wide.starts_with("main  Window") && wide.ends_with("0,0 600x400\n"),
        "{wide}"
    );
    // One of the two may be left out.
    let narrower = line(&["resize", "main", "500x"]);
    assert!(narrower.ends_with("0,0 500x400\n"), "{narrower}");
    let lower = line(&["resize", "main", "x300"]);
    assert!(lower.ends_with("0,0 500x300\n"), "{lower}");
    // Never smaller than its content needs: the line says what it got, and that it is
    // not what was asked for.
    let least = place.run(&["resize", "main", "1x1"]);
    assert_eq!(code(&least), 0, "{}", err(&least));
    assert!(!out(&least).ends_with("0,0 1x1\n"), "{}", out(&least));
    let note = "not the one asked for";
    assert!(err(&least).contains(note), "{}", err(&least));
    let json = parsed(&place.run(&["resize", "main", "600x400", "--json"]));
    assert_eq!(json["node"]["frame"], json!([0, 0, 600, 400]));

    let refused = place.run(&["resize", "name", "600x400"]);
    assert_eq!(code(&refused), 3, "{}", err(&refused));
    let why = "name: only a Window or Dialog can be resized, not a TextInput";
    assert!(err(&refused).contains(why), "{}", err(&refused));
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
            &["(unsupported)", "`nativane tree`", "tools of the browser"],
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

/// `failed` is also what a request gets that asks for what there is not, so the advice
/// must not put it down to the platform.
#[test]
fn a_key_that_no_record_has_is_not_the_platforms_failure() {
    let place = Place::new();
    let _app = FakeApp::start(&place, |_| {
        Err(json!({
            "code": -32003,
            "message": r#"files: no record has the key "gone""#,
            "data": { "reason": "failed" },
        }))
    });
    let output = place.run(&["set-value", "files", "gone"]);
    assert_eq!(code(&output), 3);
    let printed = err(&output);
    assert!(
        printed.contains(r#"files: no record has the key "gone""#),
        "{printed}"
    );
    assert!(printed.contains("`nativane tree`"), "{printed}");
    assert!(!printed.contains("platform"), "{printed}");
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
        &["resize", "main"],
        &["resize", "main", "400"],
        &["resize", "main", "0x300"],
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
fn a_wrong_command_line_is_repeated_with_escapes() {
    let place = Place::new();
    // What clap repeats: an argument too many, an unknown one, a bad value.
    let cases: &[&[&str]] = &[
        &["click", "a", "b", "\u{1b}[31mX"],
        &["\u{1b}]0;title\u{7}"],
        &["--\u{1b}[31mX"],
        &["tree", "--pid", "\u{1b}[31mX\u{9b}"],
    ];
    for arguments in cases {
        // As into a pipe, and as on a terminal, where clap adds colour.
        for colour in ["0", "1"] {
            let mut command = place.command(arguments);
            command
                .env("CLICOLOR_FORCE", colour)
                .env_remove("NO_COLOR")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let output = support::finish(command);
            assert_eq!(code(&output), 2, "{arguments:?}");
            let message = err(&output);
            assert!(message.contains(r"\u{1b}"), "{arguments:?}: {message:?}");
            for steering in ["\u{1b}[31mX", "\u{1b}]", "\u{7}", "\u{9b}"] {
                assert!(!message.contains(steering), "{arguments:?}: {message:?}");
            }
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
    // The name is a TextInput, so the line break went when it was set.
    let written = r#""a\u{1b}[31mrednext\u{9b}2J\u{7f}\u{202e}end""#;
    assert!(
        tree.contains(&format!("status  Label  {written}")),
        "{tree}"
    );
    let json = parsed(&place.run(&["node", "status", "--json"]));
    assert_eq!(json["properties"]["text"], HOSTILE.replace("\r\n", ""));
}

#[test]
fn hostile_names_paths_and_messages_are_written_out() {
    let place = Place::new();
    // The same id twice, one that looks like an option, one with a quote and a
    // line break, and a root whose path has to be quoted.
    let mut root = button("-it's\u{1b}", "-it's\u{1b}");
    root["children"] = json!([
        button("twice", "r/button[0]"),
        button("twice", "r/button[1]"),
        button("a\nb", "r/button[2]"),
        button("it's", "r/button[3]"),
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
    #[cfg(unix)]
    for locale in LOCALES {
        let echoed = place.shell(locale, &format!("printf %s {}", targets(&listing)[0]));
        assert_eq!(out(&echoed), "/-it's\u{1b}", "{locale}");
    }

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
    // Right also if it was a turn that was pending before the action.
    let report = "the action was performed, but the application reported a problem: ";
    assert!(err(&broken).contains(report), "{}", err(&broken));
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

/// Windows has no modes.
#[test]
#[cfg(unix)]
fn a_replaced_picture_keeps_the_mode_of_the_file() {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new();
    let _app = FakeApp::start(&place, |_| Ok(json!({ "png": "iVBORw0KGgoA/w==" })));
    let file = place.path().join("picture.png");
    // One that is private, and one that has more than the umask would leave.
    for mode in [0o600, 0o666] {
        std::fs::write(&file, "old").unwrap();
        std::fs::set_permissions(&file, Permissions::from_mode(mode)).unwrap();
        let forced = place.run(&["screenshot", "-o", "picture.png", "--force"]);
        assert_eq!(code(&forced), 0, "{}", err(&forced));
        assert_ne!(std::fs::read(&file).unwrap(), b"old");
        let kept = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(kept & 0o7777, mode, "{kept:o}");
    }
}

/// Creates a link to a file. On Windows only an administrator, or somebody who has
/// switched on the developer mode, may do that.
fn symlink(target: &str, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, link).unwrap();
}

#[test]
fn a_forced_picture_replaces_what_a_link_points_to() {
    let place = Place::new();
    let _app = FakeApp::start(&place, |_| Ok(json!({ "png": "iVBORw0KGgoA/w==" })));
    let elsewhere = place.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("there.png"), "old").unwrap();
    // A link to a link to a file, and one to nothing.
    let links = [
        ("first.png", "elsewhere/second.png"),
        ("elsewhere/second.png", "there.png"),
        ("dangling.png", "elsewhere/new.png"),
    ]
    .map(|(link, target)| (link, target.replace('/', MAIN_SEPARATOR_STR)));
    for (link, target) in &links {
        symlink(target, &place.path().join(link));
    }
    for name in ["first.png", "dangling.png"] {
        let forced = place.run(&["screenshot", "-o", name, "--force"]);
        assert_eq!(code(&forced), 0, "{}", err(&forced));
    }
    for (link, target) in links {
        let kept = std::fs::read_link(place.path().join(link)).unwrap();
        assert_eq!(kept.to_str(), Some(target.as_str()));
    }
    for written in ["there.png", "new.png"] {
        let content = std::fs::read(elsewhere.join(written)).unwrap();
        assert!(content.starts_with(b"\x89PNG"), "{written}: {content:?}");
    }
}

/// Windows has no such files.
#[test]
#[cfg(unix)]
fn a_picture_is_written_into_what_is_no_file() {
    use rustix::fs::{Mode, OFlags};
    use std::io::Read;
    use std::os::unix::fs::FileTypeExt;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\xff";
    let place = Place::new();
    let _app = FakeApp::start(&place, |_| Ok(json!({ "png": "iVBORw0KGgoA/w==" })));

    let piped = place.run(&["screenshot", "-o", "/dev/stdout", "--force"]);
    assert_eq!(code(&piped), 0, "{}", err(&piped));
    assert_eq!(piped.stdout, PNG);

    let pipe = place.path().join("pipe.png");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    // Open before the command, so that neither side waits for the other.
    let flags = OFlags::RDONLY | OFlags::NONBLOCK;
    let mut reader = File::from(rustix::fs::open(&pipe, flags, Mode::empty()).unwrap());
    let written = place.run(&["screenshot", "-o", "pipe.png", "--force"]);
    assert_eq!(code(&written), 0, "{}", err(&written));
    let mut content = Vec::new();
    reader.read_to_end(&mut content).unwrap();
    assert_eq!(content, PNG);
    let kind = std::fs::symlink_metadata(&pipe).unwrap().file_type();
    assert!(kind.is_fifo(), "{kind:?}");
}

/// A terminal and the name under which it can be opened. It lasts as long as
/// the side that controls it. Windows has no terminal without a window that a test
/// could look into.
#[cfg(unix)]
fn terminal() -> (std::os::fd::OwnedFd, String) {
    let controller = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&controller).unwrap();
    unlockpt(&controller).unwrap();
    let name = ptsname(&controller, Vec::new()).unwrap();
    (controller, name.into_string().unwrap())
}

#[test]
#[cfg(unix)]
fn screenshot_does_not_write_to_a_terminal() {
    let (_controller, name) = terminal();
    let terminal = File::options().read(true).write(true).open(&name).unwrap();

    // Said before looking for an application.
    let place = Place::new();
    let mut command: Command = place.command(&["screenshot"]);
    command.stdout(terminal).stderr(Stdio::piped());
    let output = support::finish(command);
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("--output"), "{}", err(&output));

    // Nor to one that is named as the file.
    let _app = FakeApp::start(&place, |_| Ok(json!({ "png": "iVBORw0KGgoA/w==" })));
    let output = place.run(&["screenshot", "-o", &name, "--force"]);
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("terminal"), "{}", err(&output));
}

#[test]
fn what_cannot_be_seen_in_a_value_is_written_out() {
    let value = format!("{SEEN}|{UNSEEN}|");
    let place = Place::new();
    let _app = App::start(&place);
    for arguments in [
        &["set-value", "name", &value] as &[_],
        &["toggle", "terms"],
        // Copies the name into the label `status`.
        &["click", "submit"],
    ] {
        let output = place.run(arguments);
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert_harmless(&out(&output));
    }
    let written: String = UNSEEN
        .chars()
        .map(|c| c.escape_unicode().to_string())
        .collect();
    for command in [&["tree"] as &[_], &["node", "status"]] {
        let listing = out(&place.run(command));
        assert_harmless(&listing);
        assert!(
            listing.contains(&format!("\"{SEEN}|{written}|\"")),
            "{listing}"
        );
        let mut json = command.to_vec();
        json.push("--json");
        let json = place.run(&json);
        assert_harmless(&out(&json));
        assert!(out(&json).contains(SEEN), "{}", out(&json));
        parsed(&json);
    }
    let json = parsed(&place.run(&["node", "status", "--json"]));
    assert_eq!(json["properties"]["text"], value);
}

#[test]
fn what_cannot_be_seen_in_a_target_is_written_out_and_can_be_pasted_back() {
    // A line break cannot be in a root id that is its path, but nothing relies
    // on that.
    let path = format!("r\u{e9}'\\{UNSEEN}z");
    let place = Place::new();
    let root = button(&path, &path);
    let _app = FakeApp::start(&place, move |_| {
        Ok(json!({ "backend": "fake", "roots": [root] }))
    });

    let tree = place.run(&["tree"]);
    assert_eq!(code(&tree), 0, "{}", err(&tree));
    let listing = out(&tree);
    assert_harmless(&listing);
    #[cfg(unix)]
    for locale in LOCALES {
        let target = targets(&listing)[0];
        let echoed = place.shell(locale, &format!("printf %s {target}"));
        assert_eq!(out(&echoed), path, "{locale}: {target}");
    }

    let json = place.run(&["tree", "--json"]);
    assert_harmless(&out(&json));
    assert_eq!(parsed(&json)["roots"][0]["path"], path);
}

/// Windows cannot limit the size of a file.
#[test]
#[cfg(unix)]
fn a_picture_that_cannot_be_written_leaves_the_old_one() {
    let place = Place::new();
    let _app = FakeApp::start(&place, |_| Ok(json!({ "png": "iVBORw0KGgoA/w==" })));
    let file = place.path().join("picture.png");
    // No file may grow, and writing says so instead of killing the process.
    let limited = "trap '' XFSZ; ulimit -f 0; exec \"$NATIVANE\" screenshot -o picture.png";
    let entries = || std::fs::read_dir(place.path()).unwrap().count();

    let failed = place.shell("C", limited);
    assert_eq!(code(&failed), 3, "{}", err(&failed));
    assert!(err(&failed).contains("cannot write"), "{}", err(&failed));
    // Only the directory of the socket.
    assert_eq!(entries(), 1);

    std::fs::write(&file, "keep").unwrap();
    let failed = place.shell("C", &format!("{limited} --force"));
    assert_eq!(code(&failed), 3, "{}", err(&failed));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
    assert_eq!(entries(), 2);
}

#[test]
fn a_picture_does_not_replace_what_appeared_in_the_meantime() {
    let place = Place::new();
    let file = place.path().join("picture.png");
    let link = place.path().join("link.png");
    let (other, dangling) = (file.clone(), link.clone());
    let _app = FakeApp::start(&place, move |request| {
        // Somebody else creates the file while the picture is taken.
        match request["params"]["target"].as_str() {
            Some("file") => std::fs::write(&other, "keep").unwrap(),
            _ => symlink("nowhere.png", &dangling),
        }
        Ok(json!({ "png": "iVBORw0KGgoA/w==" }))
    });
    for (target, name) in [("file", "picture.png"), ("link", "link.png")] {
        let refused = place.run(&["screenshot", target, "-o", name]);
        assert_eq!(code(&refused), 2, "{}", err(&refused));
        assert!(err(&refused).contains("--force"), "{}", err(&refused));
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
    assert_eq!(
        std::fs::read_link(&link).unwrap().to_str(),
        Some("nowhere.png")
    );
    assert!(!place.path().join("nowhere.png").exists());
    // The directory of the socket, the file and the link: nothing is left over.
    assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 3);
}

#[test]
fn a_host_is_shown_as_what_the_application_calls_it() {
    let place = Place::new();
    let host = || {
        let mut node = button("sales", "r/native_host[0]");
        node["kind"] = json!("NativeHost");
        node["content"] = json!("GtkDrawingArea");
        node["properties"] = json!({
            "accessible_label": "Sold in a month", "kind_name": "Canvas", "value": "Mar"
        });
        node["parts"] = json!([
            { "name": "Jan", "text": "Jan: 40", "frame": [0, 50, 37, 40], "window_frame": null }
        ]);
        node["more_parts"] = json!(2);
        node
    };
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(host()),
        Some("action") => {
            assert_eq!(request["params"]["action"], "click");
            assert_eq!(request["params"]["value"], "Jan");
            Ok(json!({ "node": host() }))
        }
        _ => Ok(json!({ "backend": "fake", "roots": [host()] })),
    });
    let output = place.run(&["node", "sales"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    let out = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = out.lines().collect();
    let start = "sales  Canvas  \"Sold in a month\"  value=\"Mar\"  ";
    assert!(lines[0].starts_with(start), "{out}");
    assert!(!lines[0].contains("kind_name"), "{out}");
    assert_eq!(lines[1], "  part \"Jan\": \"Jan: 40\"  0,50 37x40");
    assert_eq!(lines[2], "  2 more parts");

    let output = place.run(&["click", "sales", "Jan"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
}

#[test]
fn a_value_that_a_host_has_not_taken_is_told() {
    let place = Place::new();
    let host = || {
        let mut node = button("rating", "r/native_host[0]");
        node["kind"] = json!("NativeHost");
        node["properties"] = json!({ "value": "3" });
        node
    };
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(host()),
        _ => Ok(json!({ "node": host(), "value_unchanged": "3" })),
    });
    let output = place.run(&["set-value", "rating", "4"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    let note = "the value is still \"3\"; the application may take it later or not at all, \
                look again";
    assert!(err(&output).contains(note), "{}", err(&output));
}

#[test]
fn a_slider_takes_a_number() {
    let place = Place::new();
    let slider = || {
        let mut node = button("s", "r/slider[0]");
        node["kind"] = json!("Slider");
        node["properties"] = json!({ "value": 30 });
        node
    };
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(slider()),
        Some("action") => {
            assert_eq!(request["params"]["action"], "set_value");
            assert_eq!(request["params"]["value"].as_f64(), Some(-2.5));
            Ok(json!({ "node": slider() }))
        }
        _ => Ok(json!({ "backend": "fake", "roots": [slider()] })),
    });
    let output = place.run(&["set-value", "s", "-2.5"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    for wrong in ["loud", "inf"] {
        let output = place.run(&["set-value", "s", wrong]);
        assert_eq!(code(&output), 2);
        assert!(
            err(&output).contains("a Slider takes a number"),
            "{}",
            err(&output)
        );
    }
}

#[test]
fn a_menu_is_one_line_until_it_is_asked_for() {
    let place = Place::new();
    let node = |id: &str, path: &str, kind: &str, properties: Value, children: Value| {
        let mut node = button(id, path);
        node["kind"] = json!(kind);
        node["properties"] = properties;
        node["children"] = children;
        node
    };
    let of_file = |index: usize, kind: &str, properties: Value| {
        let path = format!("main/menu[0]/{}[{index}]", kind.to_lowercase());
        node("", &path, kind, properties, json!([]))
    };
    let mut save = of_file(
        0,
        "MenuItem",
        json!({ "text": "Save", "shortcut": "Ctrl+S" }),
    );
    save["enabled"] = json!(false);
    let items = json!([
        save,
        of_file(1, "Separator", json!({})),
        of_file(2, "MenuItem", json!({ "role": "quit" })),
    ]);
    let file = node("", "main/menu[0]", "Menu", json!({ "text": "File" }), items);
    let wrap = json!([of_file(
        0,
        "MenuItem",
        json!({ "text": "Wrap", "checked": true })
    )]);
    let view = node("", "main/menu[1]", "Menu", json!({ "text": "View" }), wrap);
    let mut window = node("main", "main", "Window", json!({}), json!([file, view]));
    window["frame"] = json!([0, 0, 100, 50]);
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(file.clone()),
        _ => Ok(json!({ "backend": "fake", "roots": [window] })),
    });
    assert_eq!(
        out(&place.run(&["tree"])),
        concat!(
            "main  Window  0,0 100x50\n",
            "  'main/menu[0]'  Menu  \"File\"  (2 items)\n",
            "  'main/menu[1]'  Menu  \"View\"  (1 item)\n",
        )
    );
    // Nothing in a menu has a frame, so the lines do not say `not-shown`.
    assert_eq!(
        out(&place.run(&["node", "main/menu[0]"])),
        concat!(
            "'main/menu[0]'  Menu  \"File\"\n",
            "  'main/menu[0]/menuitem[0]'  MenuItem  \"Save\"  shortcut=\"Ctrl+S\"  disabled\n",
            "  'main/menu[0]/separator[1]'  Separator\n",
            "  'main/menu[0]/menuitem[2]'  MenuItem  role=\"quit\"\n",
        )
    );
}

#[test]
fn a_context_menu_is_a_line_below_its_node() {
    let place = Place::new();
    let mut delete = button("", "main/button[0]/menu[0]/menu_item[0]");
    delete["kind"] = json!("MenuItem");
    let mut menu = button("", "main/button[0]/menu[0]");
    menu["kind"] = json!("Menu");
    menu["properties"] = json!({});
    menu["children"] = json!([delete]);
    let mut node = button("go", "main/button[0]");
    node["context_menu"] = menu;
    let _app = FakeApp::start(&place, move |_| {
        Ok(json!({ "backend": "fake", "roots": [node] }))
    });
    let tree = out(&place.run(&["tree"]));
    let second = tree.lines().nth(1);
    let line = "  'main/button[0]/menu[0]'  Menu  (context menu, 1 item)";
    assert_eq!(second, Some(line), "{tree}");
}

#[test]
fn a_table_is_shown_with_its_rows_and_takes_keys() {
    let place = Place::new();
    let table = |first: usize| {
        let mut node = button("files", "r/table[0]");
        node["kind"] = json!("Table");
        node["properties"] = json!({ "selection": ["src/a", "b"] });
        node["rows"] = json!({ "count": 100000, "first": first, "shown": [
            { "key": "src/a", "cells": ["a", "4 \u{200b}kB"], "selected": true },
            { "key": "c", "cells": [] },
        ] });
        node
    };
    let _app = FakeApp::start(&place, move |request| {
        let params = &request["params"];
        match (request["method"].as_str(), params["action"].as_str()) {
            (Some("node"), _) if params["rows"] == "500-501" => Ok(table(500)),
            (_, Some("set_value")) => {
                let keys = &params["value"];
                let taken = [json!(["b"]), json!(["b", "c"]), json!(["-a", "-b"])];
                assert!(taken.contains(keys), "{keys}");
                Ok(json!({ "node": table(0) }))
            }
            (_, Some("scroll_to")) => {
                assert!(params["value"] == "-c" || params.get("value").is_none());
                Ok(json!({ "node": table(0) }))
            }
            (Some("node"), _) => Ok(table(0)),
            _ => Ok(json!({ "backend": "fake", "roots": [table(0)] })),
        }
    });
    let output = place.run(&["tree"]);
    let tree = out(&output);
    let lines: Vec<_> = tree.lines().collect();
    assert!(lines[0].contains(r#"selection=["src/a","b"]  100000 rows, 0-1 shown"#));
    assert_eq!(lines[1], r#"  row "src/a": "a", "4 \u{200b}kB"  selected"#);
    assert_eq!(lines[2], r#"  row "c""#);
    let output = place.run(&["node", "files", "--rows", "500-501"]);
    assert!(out(&output).contains("500-501 shown"), "{}", out(&output));
    assert_eq!(code(&place.run(&["node", "files", "--rows", "5-4"])), 2);
    let help = out(&place.run(&["set-value", "--help"]));
    assert!(help.contains("set-value files -- -a -b"), "{help}");
    for arguments in [
        &["set-value", "files", "b"][..],
        &["set-value", "files", "b", "c", "--json"],
        &["scroll-to", "files", "--json"],
        &["scroll-to", "files", "--", "-c"],
        // Keys that look like options go behind `--`, as the help says.
        &["set-value", "files", "--", "-a", "-b"],
    ] {
        let output = place.run(arguments);
        assert_eq!(code(&output), 0, "{arguments:?}: {}", err(&output));
    }
}

/// Its rows are nodes, so each says on its own line which record it shows.
#[test]
fn the_rows_of_a_list_are_shown_as_nodes_with_their_keys() {
    let place = Place::new();
    let mut list = button("tasks", "r/list[0]");
    list["kind"] = json!("List");
    list["children"] = json!([
        button("", "r/list[0]/button[0]"),
        button("", "r/list[0]/button[1]")
    ]);
    list["rows"] = json!({ "count": 100000, "first": 7, "shown": [
        { "key": "a b", "cells": [], "node": "r/list[0]/button[0]" },
        { "key": "c", "cells": [] },
    ] });
    let _app = FakeApp::start(&place, move |_| {
        Ok(json!({ "backend": "fake", "roots": [list] }))
    });
    let output = place.run(&["tree"]);
    let tree = out(&output);
    let lines: Vec<_> = tree.lines().collect();
    assert!(lines[0].contains("100000 rows, 7-8 shown"), "{tree}");
    // Not built, so there is no node.
    assert_eq!(lines[1], r#"  row "c""#);
    assert!(lines[2].ends_with(r#"  row="a b""#), "{tree}");
    assert!(!lines[3].contains("row="), "{tree}");
}

#[test]
fn a_toggle_takes_a_truth_value() {
    let place = Place::new();
    let toggle = |checked: bool| {
        let mut node = button("t", "r/toggle[0]");
        node["kind"] = json!("Toggle");
        node["properties"] = json!({ "checked": checked });
        node
    };
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(toggle(false)),
        Some("action") => {
            assert_eq!(request["params"]["action"], "toggle");
            Ok(json!({ "node": toggle(true) }))
        }
        _ => Ok(json!({ "backend": "fake", "roots": [toggle(false)] })),
    });
    let output = place.run(&["set-value", "t", "true"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(out(&output).contains("checked"), "{}", out(&output));
    let wrong = place.run(&["set-value", "t", "yes"]);
    assert_eq!(code(&wrong), 2);
    assert!(
        err(&wrong).contains("a Toggle takes `true`"),
        "{}",
        err(&wrong)
    );
}

#[test]
fn a_check_mark_that_has_changed_in_between_is_reported() {
    let place = Place::new();
    let checkbox = |checked: bool| {
        let mut node = button("t", "r/checkbox[0]");
        node["kind"] = json!("Checkbox");
        node["properties"] = json!({ "checked": checked });
        node
    };
    // Unchecked when it is read, and checked by somebody else before the toggle
    // arrives, which therefore unchecks it.
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(checkbox(false)),
        Some("action") => Ok(json!({ "node": checkbox(false) })),
        _ => Ok(json!({ "backend": "fake", "roots": [checkbox(false)] })),
    });
    for json in [false, true] {
        let mut arguments = vec!["set-value", "t", "true"];
        arguments.extend(json.then_some("--json"));
        let output = place.run(&arguments);
        assert_eq!(code(&output), 3, "{}", err(&output));
        assert!(out(&output).contains("Checkbox"), "{}", out(&output));
        assert!(
            err(&output).contains("t is unchecked, not as asked"),
            "{}",
            err(&output)
        );
    }
}

#[test]
fn the_help_of_set_value_says_how_to_give_a_value_that_starts_with_a_dash() {
    const EXAMPLE: &str = "nativane set-value name -- --help";
    let place = Place::new();
    let _app = App::start(&place);
    let help = place.run(&["set-value", "--help"]);
    assert_eq!(code(&help), 0);
    assert!(out(&help).contains(EXAMPLE), "{}", out(&help));

    let words: Vec<_> = EXAMPLE.split(' ').skip(1).collect();
    let set = place.run(&words);
    assert_eq!(code(&set), 0, "{}", err(&set));
    assert!(out(&set).contains("value=\"--help\""), "{}", out(&set));
}

#[test]
fn node_tells_the_nodes_own_state_from_that_of_a_parent() {
    let place = Place::new();
    let off = |path: &str, own: bool| {
        let mut node = button("", path);
        node["enabled"] = json!(false);
        node["visible"] = json!(false);
        if own {
            node["properties"] = json!({ "enabled": false, "visible": false });
        }
        node
    };
    let mut root = off("r", true);
    root["children"] = json!([off("r/button[0]", false)]);
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(root.clone()),
        _ => Ok(json!({ "backend": "fake", "roots": [root] })),
    });
    let node = place.run(&["node", "r"]);
    assert_eq!(code(&node), 0, "{}", err(&node));
    assert_eq!(
        out(&node),
        "r  Button  enabled=false  visible=false  disabled  hidden\n  \
         'r/button[0]'  Button  disabled  hidden\n"
    );
}

/// The type of the content is the application's word, like any text.
#[test]
fn a_native_host_is_listed_with_its_content() {
    let place = Place::new();
    let mut root = button("", "w");
    root["kind"] = json!("Window");
    let host = |path: &str, content: Value| {
        let mut node = button("", path);
        node["kind"] = json!("NativeHost");
        node["frame"] = json!([0, 0, 300, 200]);
        if content != Value::Null {
            node["content"] = content;
        }
        node
    };
    root["children"] = json!([
        host("w/native_host[0]", json!("GtkDrawingArea")),
        host("w/native_host[1]", json!("x\u{202e}y")),
        host("w/native_host[2]", Value::Null),
    ]);
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => Ok(root.clone()),
        _ => Ok(json!({ "backend": "fake", "roots": [root] })),
    });
    let expected = "w  Window\n  \
        'w/native_host[0]'  NativeHost  content=\"GtkDrawingArea\"  0,0 300x200\n  \
        'w/native_host[1]'  NativeHost  content=\"x\\u{202e}y\"  0,0 300x200\n  \
        'w/native_host[2]'  NativeHost  0,0 300x200\n";
    for command in [&["tree"] as &[_], &["node", "w"]] {
        let output = place.run(command);
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert_eq!(out(&output).replace("  not-shown", ""), expected);
    }
}

/// The window is minimized, for example.
#[test]
fn an_answer_from_before_the_last_change_says_what_to_do() {
    let place = Place::new();
    let _app = FakeApp::start(&place, |request| {
        let mut root = button("main", "main");
        root["outdated"] = json!(true);
        Ok(match request["method"].as_str().unwrap() {
            "node" => root,
            "action" => json!({ "node": root }),
            "issues" => json!({ "issues": [], "outdated": ["main", "window[1]"] }),
            "screenshot" => json!({ "png": "", "outdated": true }),
            _ => json!({ "backend": "fake", "roots": [root] }),
        })
    });
    let commands: [(&[&str], &str); 5] = [
        (&["tree"], "drawn main since"),
        (&["node", "main"], "drawn main since"),
        (&["click", "main"], "drawn main since"),
        (&["issues"], "drawn main, 'window[1]' since"),
        (&["screenshot"], "the picture is from before"),
    ];
    for (arguments, expected) in commands {
        let output = place.run(arguments);
        assert_eq!(code(&output), 0, "{arguments:?}: {}", err(&output));
        let note = err(&output);
        assert!(note.contains(expected), "{arguments:?}: {note}");
        assert!(note.contains("minimized"), "{arguments:?}: {note}");
        assert!(note.contains("ask again"), "{arguments:?}: {note}");
        // Whoever reads the JSON reads the member.
        let json = place.run(&[arguments, &["--json"]].concat());
        assert!(out(&json).contains("\"outdated\":"));
        assert_eq!(err(&json), "");
    }
}

#[test]
fn an_application_that_ends_during_a_request() {
    for method in ["tree", "action"] {
        let place = Place::new();
        let _app = FakeApp::start(&place, |_| HANG_UP);
        let arguments: &[&str] = match method {
            "tree" => &["tree"],
            _ => &["click", "submit"],
        };
        let output = place.run(arguments);
        assert_eq!((code(&output), out(&output).as_str()), (3, ""));
        let message = err(&output);
        assert!(message.contains("may have ended"), "{message}");
        assert!(message.contains("may still have taken effect"), "{message}");
    }
    // And one that still says so.
    let place = Place::new();
    let _app = FakeApp::start(&place, |_| {
        Err(json!({ "code": -32005, "message": "the application is ending" }))
    });
    let output = place.run(&["tree"]);
    assert_eq!(code(&output), 3);
    assert!(err(&output).contains("is ending"), "{}", err(&output));
}

/// Whoever writes `screenshot picture.png` means the file, not a node.
#[test]
fn a_file_in_the_place_of_the_target_is_told_from_a_node() {
    let place = Place::new();
    // The headless backend refuses a screenshot before it looks for the node.
    let _app = FakeApp::start(&place, |request| {
        let message = format!("no node has the id or path {}", request["params"]["target"]);
        Err(json!({ "code": -32001, "message": message }))
    });
    std::fs::create_dir(place.path().join("some")).unwrap();
    for (target, expected) in [
        ("no/such.PNG", Some("--output no/such.PNG")),
        ("a picture.png", Some("--output 'a picture.png'")),
        ("some/picture", Some("--output some/picture")),
        ("nothing", None),
        ("/nothing", None),
        ("main/column[7]", None),
    ] {
        let output = place.run(&["screenshot", target]);
        let message = err(&output);
        assert_eq!(code(&output), 3, "{target}: {message}");
        assert!(message.contains("no node has"), "{target}: {message}");
        match expected {
            Some(expected) => assert!(message.contains(expected), "{target}: {message}"),
            None => assert!(!message.contains("--output"), "{target}: {message}"),
        }
    }
    let help = out(&place.run(&["screenshot", "--help"]));
    assert!(help.contains("nativane screenshot -o window.png"), "{help}");
}

/// In a page the element decides the size, so a frame that differs from what
/// the application asks for is no defect.
#[test]
fn a_window_that_does_not_decide_its_size_is_marked() {
    let app = |place: &Place, capabilities: Value, width: Value| {
        let mut root = button("main", "main");
        root["kind"] = json!("Window");
        root["frame"] = json!([0, 0, 1280, 720]);
        root["properties"] = json!({ "width": width });
        FakeApp::start(place, move |request| {
            Ok(match request["method"].as_str().unwrap() {
                "node" => root.clone(),
                "action" => json!({ "node": root }),
                _ => json!({ "backend": "fake", "capabilities": capabilities, "roots": [root] }),
            })
        })
    };
    let mark = "0,0 1280x720  sized-by-platform\n";
    for (capabilities, width, is_marked) in [
        (json!(["native_host"]), json!(320), true),
        (json!(["native_host"]), json!(1280.4), false),
        (json!(["native_host"]), json!("auto"), false),
        // The user may have changed it.
        (json!(["multiple_windows"]), json!(320), false),
    ] {
        let place = Place::new();
        let _app = app(&place, capabilities.clone(), width.clone());
        for command in [&["tree"] as &[_], &["node", "main"], &["focus", "main"]] {
            let output = place.run(command);
            assert_eq!(code(&output), 0, "{}", err(&output));
            let line = out(&output);
            assert_eq!(
                line.ends_with(mark),
                is_marked,
                "{capabilities} {width}: {line}"
            );
        }
    }
}

/// Both belong to the same user, but only what runs as administrator may do what
/// administrators do.
#[test]
#[cfg(windows)]
fn an_application_of_an_administrator_is_closed_to_the_users_other_programs() {
    use std::time::{Duration, Instant};

    let run = |program: &str, arguments: &[&str]| {
        let output = Command::new(program).args(arguments).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    // The integrity level of this process.
    if !run("whoami", &["/groups"]).contains("S-1-16-12288") {
        return;
    }
    let place = Place::new();
    let app = App::start(&place);
    assert_eq!(code(&place.run(&["tree"])), 0);

    // `runas` takes the privileges away, and the program gets the integrity
    // level of its file. That is what the user's programs have normally.
    let normal = place.path().join("normal.exe");
    std::fs::copy(support::BINARY, &normal).unwrap();
    run(
        "icacls",
        &[normal.to_str().unwrap(), "/setintegritylevel", "M"],
    );
    let script = place.path().join("normal.cmd");
    let lines = [
        "@echo off".to_string(),
        format!("set {}={}", support::PLACE, place.path().display()),
        "\"%~dp0normal.exe\" tree > \"%~1\" 2>&1".into(),
        "echo exit code %errorlevel% >> \"%~1\"".into(),
    ];
    std::fs::write(&script, lines.join("\r\n")).unwrap();
    let normal = |name: &str| {
        let output = place.path().join(name);
        let command = format!("cmd /c {} {}", script.display(), output.display());
        run("runas", &["/trustlevel:0x20000", &command]);
        // `runas` does not wait for it.
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let says = std::fs::read_to_string(&output).unwrap_or_default();
            if says.contains("exit code") {
                assert!(says.contains("exit code 3"), "{says}");
                break says;
            }
            assert!(Instant::now() < deadline, "{says}");
            std::thread::yield_now();
        }
    };
    let says = normal("running");
    assert!(says.contains("as administrator"), "{says}");

    // It leaves its socket, which a normal process cannot remove.
    drop(app);
    let says = normal("killed");
    assert!(says.contains("no application"), "{says}");
}

/// The widget of the application may well end it, and then the name says what has done it.
#[test]
fn input_that_ends_the_application_is_named() {
    let place = Place::new();
    let (sender, sent) = std::sync::mpsc::channel();
    let _app = FakeApp::start(&place, move |request| {
        let _ = sender.send(request["params"].clone());
        HANG_UP
    });
    let output = place.run(&["drag", "level", "10,12", "92,12", "--with", "Shift"]);
    assert_eq!(code(&output), 3);
    let message = err(&output);
    assert!(message.contains("drag on level: "), "{message}");
    assert!(message.contains("it may have ended"), "{message}");
    let params = sent.recv().unwrap();
    let places = json!(["10,12", "92,12"]);
    let drag = json!({"target": "level", "action": "drag", "value": places, "with": "Shift"});
    assert_eq!(params, drag);
    place.run(&["press", "stars", "4", "--double", "--button", "right"]);
    let press = json!({
        "target": "stars", "action": "press", "value": "4", "button": "right", "double": true
    });
    assert_eq!(sent.recv().unwrap(), press);
    place.run(&["wheel", "level", "92,12", "-3"]);
    assert_eq!(sent.recv().unwrap()["value"], json!(["92,12", "-3"]));
    place.run(&["key", "level", "Right", "-", "Shift+End"]);
    assert_eq!(
        sent.recv().unwrap()["value"],
        json!(["Right", "-", "Shift+End"])
    );
    place.run(&["type", "level", "-1.5"]);
    assert_eq!(sent.recv().unwrap()["value"], json!("-1.5"));
}
