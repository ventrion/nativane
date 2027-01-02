//! The programs with the chart and the stars, as an agent operates them, and a user with a
//! mouse, a keyboard and a screen reader. With `NATIVANE_CANVAS_CHART` and
//! `NATIVANE_CANVAS_STARS` those of these command lines, whose words have a `|` between them.
#![cfg(any(unix, windows))]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use nativane_inspect::client::{self, Client};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Issues, Node, NodeParams, PropertyValue,
};

#[cfg_attr(windows, path = "user/windows.rs")]
#[cfg(all(any(target_os = "linux", windows), feature = "widget"))]
mod user;

struct Program {
    process: Child,
    client: Client,
    _place: tempfile::TempDir,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn soon<T>(what: &str, mut ask: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(answer) = ask() {
            return answer;
        }
        assert!(Instant::now() < deadline, "{what} has not happened in time");
        std::thread::yield_now();
    }
}

/// `cargo test` has built it.
fn example(name: &str) -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let examples = test.ancestors().nth(2).unwrap().join("examples");
    examples.join(name)
}

impl Program {
    fn start(name: &str, variable: &str) -> Program {
        let line =
            std::env::var(variable).unwrap_or_else(|_| example(name).to_str().unwrap().to_owned());
        Program::run(&line)
    }

    /// Runs a command line, whose words have a `|` between them.
    fn run(line: &str) -> Program {
        let place = tempfile::tempdir().unwrap();
        let mut words = line.split('|');
        let directory = match cfg!(windows) {
            true => "LOCALAPPDATA",
            false => "XDG_RUNTIME_DIR",
        };
        let mut process = Command::new(words.next().unwrap())
            .args(words)
            .env("NATIVANE_INSPECT", "1")
            .env("NATIVANE_BACKGROUND", "1")
            // Others need no bus of screen readers, but this one does (`containers/gtk`).
            .env("GTK_A11Y", "atspi")
            .env(directory, place.path())
            .spawn()
            .unwrap();
        let sockets: &Path = &place.path().join("nativane");
        let client = soon("the start", || {
            assert!(process.try_wait().unwrap().is_none(), "it has ended");
            client::connect(sockets, Some(process.id())).ok()
        });
        Program {
            process,
            client,
            _place: place,
        }
    }

    /// What the program says to an action, if it refuses it.
    fn act(&mut self, target: &str, action: ActionKind, value: Option<&str>) -> Result<(), String> {
        let action = Call::Action(ActionParams::new(
            target,
            action,
            value.map(|text| Argument::String(text.into())),
        ));
        let answer = self
            .client
            .call(action)
            .map_err(|error| error.to_string())?;
        let result: ActionResult = answer.read().unwrap();
        assert_eq!(result.turn_error, None);
        Ok(())
    }

    fn node(&mut self, target: &str) -> Node {
        let node = Call::Node(NodeParams {
            target: target.into(),
            rows: None,
        });
        self.client.call(node).unwrap().read().unwrap()
    }

    fn text(&mut self, target: &str, property: &str) -> String {
        match self.node(target).properties.remove(property) {
            Some(PropertyValue::String(text)) => text,
            other => format!("{other:?}"),
        }
    }

    /// Waits for the words that the state of the application gives, and then for the value.
    #[track_caller]
    fn shows(&mut self, canvas: &str, value: &str, words: &str) {
        soon(words, || {
            (self.text("words", "text") == words).then_some(())
        });
        soon(value, || {
            (self.text(canvas, "value") == value).then_some(())
        });
    }

    /// Each part, with its frame.
    fn parts(&mut self, canvas: &str) -> Vec<(String, String, [f64; 4])> {
        let parts = self.node(canvas).parts.into_iter().map(|part| {
            let frame = part.frame;
            let frame = [frame.x, frame.y, frame.width, frame.height];
            (part.name, part.text, frame)
        });
        parts.collect()
    }

    fn has_no_issues(&mut self) {
        let issues: Issues = self.client.call(Call::Issues).unwrap().read().unwrap();
        assert_eq!(issues.issues, vec![]);
    }

    fn close(mut self) {
        self.act("main", ActionKind::Close, None).unwrap();
        let status = soon("the end", || self.process.try_wait().unwrap());
        assert!(status.success(), "{status}");
    }
}

/// There is one keyboard, and one window has it. That of each program comes to the front as it
/// starts, also in the middle of what a user does in another one, so they run one by one.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static USER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    USER.lock().unwrap_or_else(|failed| failed.into_inner())
}

/// Whether there is a canvas here, or the stand-in, which has a size of its own.
const HAS_WIDGET: bool = cfg!(all(
    any(target_os = "linux", target_os = "macos", windows),
    feature = "widget"
));

#[test]
fn an_agent_operates_the_chart() {
    let _alone = alone();
    let mut chart = Program::start("chart", "NATIVANE_CANVAS_CHART");
    chart.shows("sales", "Mar", "Mar: 82");
    assert_eq!(chart.text("sales", "kind_name"), "Canvas");
    let bar = |place: f64, sold: f64, wide: f64| [place * (wide + 8.0), 90.0 - sold, wide, sold];
    let width = if HAS_WIDGET { 268.0 } else { 300.0 };
    let wide = width / 4.0 - 8.0;
    // The first drawing comes with the size.
    let parts = soon("a drawing", || {
        Some(chart.parts("sales")).filter(|parts| !parts.is_empty())
    });
    let expected = [
        ("Jan", "Jan: 40", bar(0.0, 40.0, wide)),
        ("Feb", "Feb: 65", bar(1.0, 65.0, wide)),
        ("Mar", "Mar: 82", bar(2.0, 82.0, wide)),
        ("Apr", "Apr: 54", bar(3.0, 54.0, wide)),
    ];
    let expected = expected.map(|(name, text, frame)| (name.into(), text.into(), frame));
    assert_eq!(parts, expected);
    chart.has_no_issues();

    chart
        .act("sales", ActionKind::SetValue, Some("Apr"))
        .unwrap();
    chart.shows("sales", "Apr", "Apr: 54");
    chart.act("sales", ActionKind::Click, Some("Jan")).unwrap();
    chart.shows("sales", "Jan", "Jan: 40");
    let refused = chart.act("sales", ActionKind::Click, Some("Dec"));
    assert!(refused.unwrap_err().contains("there is no part \"Dec\""));
    // The program goes on after a value that no part has.
    let _ = chart.act("sales", ActionKind::SetValue, Some("Dec"));
    chart.shows("sales", "Jan", "Jan: 40");

    // The bars glide, and end exactly there.
    chart.act("halve", ActionKind::Click, None).unwrap();
    chart.shows("sales", "Jan", "Jan: 20");
    soon("the end of the way", || {
        let parts = chart.parts("sales");
        (parts[2].2 == bar(2.0, 41.0, wide) && parts[0].2[3] == 20.0).then_some(())
    });
    chart.close();
}

#[test]
fn an_agent_operates_the_stars() {
    let _alone = alone();
    let mut stars = Program::start("stars", "NATIVANE_CANVAS_STARS");
    stars.shows("rating", "3", "3 stars");
    let parts = soon("a drawing", || {
        Some(stars.parts("rating")).filter(|parts| !parts.is_empty())
    });
    let texts: Vec<_> = parts
        .iter()
        .map(|(name, text, _)| format!("{name}: {text}"))
        .collect();
    let expected = [
        "1: 1 star",
        "2: 2 stars",
        "3: 3 stars",
        "4: 4 stars",
        "5: 5 stars",
    ];
    assert_eq!(texts, expected);
    stars.has_no_issues();
    stars.act("rating", ActionKind::Click, Some("5")).unwrap();
    stars.shows("rating", "5", "5 stars");
    // None of the parts.
    stars.act("none", ActionKind::Click, None).unwrap();
    stars.shows("rating", "0", "0 stars");
    stars.act("open", ActionKind::Toggle, None).unwrap();
    soon("it is closed", || {
        stars.act("rating", ActionKind::Click, Some("1")).err()
    });
    stars.shows("rating", "0", "0 stars");
    stars.close();
}

/// As a user would, and not as the application is asked above.
#[cfg(feature = "widget")]
#[test]
fn an_agent_has_the_pointer_and_the_keys_for_the_chart() {
    let _alone = alone();
    let mut chart = Program::start("chart", "NATIVANE_CANVAS_CHART");
    chart.shows("sales", "Mar", "Mar: 82");
    soon("a drawing", || {
        (!chart.parts("sales").is_empty()).then_some(())
    });
    if cfg!(target_os = "macos") {
        // A click gives it none there, as with a button of macOS.
        chart.act("sales", ActionKind::Focus, None).unwrap();
    }
    for (action, value, chosen) in [
        (ActionKind::Press, "Feb", "Feb: 65"),
        (ActionKind::Key, "Right", "Mar: 82"),
        (ActionKind::Key, "Left", "Feb: 65"),
        // Above a bar is no part.
        (ActionKind::Press, "1,1", "Feb: 65"),
        (ActionKind::Hover, "Apr", "Feb: 65"),
        (ActionKind::Press, "Jan", "Jan: 40"),
    ] {
        chart.act("sales", action, Some(value)).unwrap();
        chart.shows("sales", &chosen[..3], chosen);
    }
    chart.close();
}

#[cfg(feature = "widget")]
#[test]
fn an_agent_has_the_pointer_and_the_keys_for_the_stars() {
    let _alone = alone();
    let mut stars = Program::start("stars", "NATIVANE_CANVAS_STARS");
    stars.shows("rating", "3", "3 stars");
    soon("a drawing", || {
        (!stars.parts("rating").is_empty()).then_some(())
    });
    if cfg!(target_os = "macos") {
        stars.act("rating", ActionKind::Focus, None).unwrap();
    }
    for (action, value, number) in [
        (ActionKind::Press, "5", "5"),
        (ActionKind::Key, "Left", "4"),
        (ActionKind::Hover, "1", "4"),
        (ActionKind::Press, "2", "2"),
    ] {
        stars.act("rating", action, Some(value)).unwrap();
        stars.shows("rating", number, &format!("{number} stars"));
    }
    stars.close();
}

#[cfg(all(any(target_os = "linux", windows), feature = "widget"))]
#[test]
fn a_user_operates_both_with_the_mouse_and_the_keys() {
    use user::{Key, User};

    let _alone = alone();
    let mut chart = Program::start("chart", "NATIVANE_CANVAS_CHART");
    chart.shows("sales", "Mar", "Mar: 82");
    soon("a drawing", || {
        (!chart.parts("sales").is_empty()).then_some(())
    });
    let user = User::at(chart.process.id());
    // The first click may only bring the window to the front.
    let height = chart.node("main").frame.unwrap().height;
    let place = |chart: &mut Program, name: &str| {
        let canvas = chart.node("sales").window_frame.unwrap();
        let parts = chart.parts("sales");
        let part = parts.iter().find(|part| part.0 == name).unwrap().2;
        [
            canvas.x + part[0] + part[2] / 2.0,
            canvas.y + part[1] + part[3] / 2.0,
        ]
    };
    let feb = place(&mut chart, "Feb");
    user.click(feb, height);
    chart.shows("sales", "Feb", "Feb: 65");
    // Above a bar is no part.
    user.click([feb[0], feb[1] - 60.0], height);
    // At the end it does what the platform does: GTK stays, Windows goes around.
    let [before, back] = match cfg!(windows) {
        true => ["Apr: 54", "Jan: 40"],
        false => ["Jan: 40", "Jan: 40"],
    };
    let back_key = if cfg!(windows) { Key::Right } else { Key::Left };
    for (key, value) in [
        (Key::Right, "Mar: 82"),
        (Key::Up, "Feb: 65"),
        (Key::Left, "Jan: 40"),
        (Key::Left, before),
        (back_key, back),
        // These are none of its keys.
        (Key::End, "Jan: 40"),
        (Key::Home, "Jan: 40"),
        // Nor of the primary button, as the canvas is the widget of a NativeHost.
        (Key::Enter, "Jan: 40"),
        (Key::Down, "Feb: 65"),
    ] {
        user.press(key);
        chart.shows("sales", &value[..3], value);
    }
    // Tab leaves it at once and comes back to the chosen part, whose neighbour is next.
    user.press(Key::Tab);
    user.press(Key::Space);
    chart.shows("sales", "Feb", "Feb: 32.5");
    user.press(Key::ShiftTab);
    user.press(Key::Right);
    chart.shows("sales", "Mar", "Mar: 41");
    chart.close();

    let mut stars = Program::start("stars", "NATIVANE_CANVAS_STARS");
    stars.shows("rating", "3", "3 stars");
    soon("a drawing", || {
        (!stars.parts("rating").is_empty()).then_some(())
    });
    let user = User::at(stars.process.id());
    stars.act("none", ActionKind::Click, None).unwrap();
    stars.shows("rating", "0", "0 stars");
    // The window has given it the first focus, on the star that was chosen then.
    stars.act("open", ActionKind::Focus, None).unwrap();
    stars.act("rating", ActionKind::Focus, None).unwrap();
    // The first has the focus and is not chosen before the user says so.
    stars.shows("rating", "0", "0 stars");
    user.press(Key::Space);
    stars.shows("rating", "1", "1 star");
    stars.close();
}

/// Not what our own inspection says, but what comes over the bus of AT-SPI, or with UI
/// Automation.
#[cfg(all(any(target_os = "linux", windows), feature = "widget"))]
#[test]
fn a_screen_reader_gets_the_parts_and_chooses_one() {
    use user::{Heard, reader};

    let _alone = alone();
    let mut stars = Program::start("stars", "NATIVANE_CANVAS_STARS");
    stars.shows("rating", "3", "3 stars");
    let process = stars.process.id();
    let one = |place: usize, is_chosen: bool| Heard {
        name: if place == 1 {
            "1 star".into()
        } else {
            format!("{place} stars")
        },
        role: "radio".into(),
        is_chosen,
        is_enabled: true,
        size: [28, 26],
    };
    let expected =
        |chosen: usize| -> Vec<_> { (1..=5).map(|place| one(place, place == chosen)).collect() };
    soon("a part on the bus", || {
        (!reader::parts_of(process, "Rating").is_empty()).then_some(())
    });
    assert_eq!(reader::parts_of(process, "Rating"), expected(3));
    // GTK does not tell the bus the place of a part. A screen reader counts the buttons that
    // are in one group, so there is nothing else.
    let roles = reader::inside(process, "Rating").into_iter();
    let roles: Vec<_> = roles.map(|(role, _)| role).collect();
    assert_eq!(
        roles,
        ["radio group", "radio", "radio", "radio", "radio", "radio"]
    );
    #[cfg(windows)]
    let ears = reader::Listener::at(process);
    reader::choose(process, "Rating", 3);
    stars.shows("rating", "4", "4 stars");
    assert_eq!(reader::parts_of(process, "Rating"), expected(4));
    #[cfg(windows)]
    {
        let places: Vec<_> = (1..=5).map(|place| [place, 5]).collect();
        assert_eq!(reader::places(process, "Rating"), places);
        ears.hears("chosen 4 stars");
        let user = user::User::at(process);
        reader::give_focus(process, "Rating", 1);
        ears.hears("focus 2 stars");
        assert_eq!(reader::focused(), "2 stars");
        // The focus alone chooses nothing, and the arrow goes on from there.
        stars.shows("rating", "4", "4 stars");
        user.press(user::Key::Right);
        stars.shows("rating", "3", "3 stars");
        ears.hears("focus 3 stars");
    }
    stars.act("open", ActionKind::Toggle, None).unwrap();
    soon("disabled parts", || {
        let parts = reader::parts_of(process, "Rating");
        (parts.len() == 5 && parts.iter().all(|part| !part.is_enabled)).then_some(())
    });
    stars.close();
}

/// No test, but the program of the next one: a gauge, which gets parts and loses them.
#[cfg(all(any(target_os = "linux", windows), feature = "widget"))]
#[test]
#[ignore = "a program, which the test after it runs"]
fn program_with_a_gauge() {
    use nativane_canvas::{Color, Rect, canvas};

    let app = nativane::App::new("dev.nativane.Gauge");
    let done = app.run(|ui| {
        let has_parts = ui.state(false);
        let gauge = canvas(ui, has_parts, |pen, has_parts| {
            let all = Rect::new(0.0, 0.0, pen.width(), pen.height());
            pen.fill(Color::Accent).rect(all);
            if *has_parts {
                pen.part("all", "All of it", all);
            }
        });
        gauge.id("gauge").accessible_label("Fuel");
        let change = ui.checkbox().id("parts").text("Parts");
        change
            .checked(has_parts)
            .on_change(move |now| has_parts.set(now));
        let all = ui.column().child(gauge.width(60).height(20)).child(change);
        ui.window().id("main").title("Gauge").child(all);
    });
    done.unwrap();
}

#[cfg(all(any(target_os = "linux", windows), feature = "widget"))]
#[test]
fn a_screen_reader_gets_a_picture_where_nothing_can_be_chosen() {
    use user::reader;

    let _alone = alone();
    let test = std::env::current_exe().unwrap();
    let words = [test.to_str().unwrap(), "program_with_a_gauge", "--ignored"];
    let mut gauge = Program::run(&words.join("|"));
    let process = gauge.process.id();
    let picture = [("image".to_owned(), "Fuel".to_owned())];
    let group = [
        // With GTK only the widget around the group has the name.
        (
            "radio group".to_owned(),
            if cfg!(windows) { "Fuel" } else { "" }.to_owned(),
        ),
        ("radio".to_owned(), "All of it".to_owned()),
    ];
    let hears = |what: &str, expected: &[(String, String)]| {
        let mut last = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while last != expected && Instant::now() < deadline {
            last = reader::inside(process, "Fuel");
        }
        assert_eq!(last, expected, "{what}");
    };
    hears("at first", &picture);
    gauge.act("parts", ActionKind::Toggle, None).unwrap();
    hears("with parts", &group);
    gauge.act("parts", ActionKind::Toggle, None).unwrap();
    hears("without them again", &picture);
    gauge.close();
}
