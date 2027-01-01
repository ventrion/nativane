//! Takes the pictures of a platform and writes the lists of them.

mod app;
#[cfg(target_os = "linux")]
mod gtk;
mod helper;
mod image;
mod showcase;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use nativane_gallery::{Open, PLATFORMS, SCHEMES, SHOTS, Shot, Take, missing, spec};
use serde_json::{Value, json};

use app::{App, Programs};
use image::{Picture, Rect};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A key that opens something.
#[derive(Clone, Copy)]
pub enum Key {
    Menu,
    List,
}

/// The screen of a platform, and a user in front of it. Places are in pixels.
pub trait Platform {
    /// Sets the look of the applications that start from now on.
    fn scheme(&mut self, scheme: &str, command: &mut Command) -> Result<()>;
    /// The visible windows of the application, open menus among them.
    fn windows(&mut self, pid: u32) -> Result<Vec<Rect>>;
    /// The screen, with what the application shows. Where it can be told
    /// apart, the rest is transparent.
    fn screen(&mut self, pid: u32) -> Result<Picture>;
    /// A part of the screen as it is at this moment, for a recording.
    fn glance(&mut self, pid: u32, area: Rect) -> Result<Picture> {
        Ok(self.screen(pid)?.cut(area, &[area]))
    }
    /// The menu bar of the screen, where the platform has one there.
    fn menu_bar(&mut self) -> Result<Option<Rect>> {
        Ok(None)
    }
    /// The pixels for a point of the screen, if the platform can say them
    /// without the application.
    fn screen_scale(&mut self) -> Result<Option<f64>> {
        Ok(None)
    }
    /// Brings the application to the front and puts the pointer aside.
    fn arrange(&mut self, pid: u32) -> Result<()>;
    fn key(&mut self, pid: u32, key: Key) -> Result<()>;
    /// Why this machine shows no Message and no dialog for files, if it
    /// shows none.
    fn no_own_dialogs(&mut self) -> Result<Option<&'static str>> {
        Ok(None)
    }
    fn context_click(&mut self, x: i64, y: i64) -> Result<()>;
    /// Opens the list of the Select that has the focus and its middle there.
    fn open_list(&mut self, pid: u32, _x: i64, _y: i64) -> Result<()> {
        self.key(pid, Key::List)
    }
}

pub fn run(arguments: &[String]) -> Result<()> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["take", platform, directory, only @ ..] => take(platform, Path::new(directory), only),
        ["showcase", platform, directory, only @ ..] => {
            showcase::take(platform, Path::new(directory), only)
        }
        ["record", platform, directory, only @ ..] => {
            showcase::record(platform, Path::new(directory), only)
        }
        ["catalogue"] => {
            println!("{}", catalogue()?);
            Ok(())
        }
        ["merge", directory] => merge(Path::new(directory)),
        ["update", new, directory] => update(Path::new(new), Path::new(directory)),
        _ => Err(
            "usage: nativane-gallery take <platform> <directory> [<id>...] \
                  | showcase <platform> <directory> [<id>...] \
                  | record <platform> <directory> [light|dark] | catalogue | merge <directory> \
                  | update <new directory> <directory>"
                .into(),
        ),
    }
}

/// The shots with their reasons, for the script of the web.
fn catalogue() -> Result<Value> {
    let spec = spec()?;
    let shots = SHOTS.iter().map(|shot| {
        json!({
            "id": shot.id(),
            "kind": shot.kind,
            "state": shot.state,
            "alt": shot.alt,
            "take": format!("{:?}", shot.take).to_lowercase(),
            "open": format!("{:?}", shot.open).to_lowercase(),
            "missing": PLATFORMS
                .iter()
                .filter_map(|platform| Some((*platform, missing(&spec, shot, platform)?)))
                .collect::<std::collections::BTreeMap<_, _>>(),
        })
    });
    Ok(Value::Array(shots.collect()))
}

fn revision() -> String {
    std::env::var("GALLERY_REVISION").unwrap_or_else(|_| "unknown".into())
}

fn platform(name: &str, directory: &Path) -> Result<Box<dyn Platform>> {
    Ok(match name {
        #[cfg(target_os = "linux")]
        "gtk" => Box::new(gtk::Gtk::new()?),
        "win32" => Box::new(helper::Helper::windows(directory)),
        "appkit" => {
            let program = std::env::var("GALLERY_SCREEN_HELPER")
                .map_err(|_| "GALLERY_SCREEN_HELPER names no compiled screen.swift")?;
            Box::new(helper::Helper::macos(program, directory))
        }
        other => return Err(format!("no pictures of {other} from this program").into()),
    })
}

fn take(name: &str, directory: &Path, only: &[&str]) -> Result<()> {
    std::fs::create_dir_all(directory)?;
    let spec = spec()?;
    let programs = Programs::beside_this_one()?;
    let mut platform = platform(name, directory)?;
    let (mut pictures, mut absent, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    let no_dialogs = platform.no_own_dialogs()?;
    for scheme in SCHEMES {
        for shot in SHOTS {
            if !only.is_empty() && !only.contains(&shot.id().as_str()) {
                continue;
            }
            let reason = missing(&spec, shot, name).or_else(|| {
                no_dialogs
                    .filter(|_| is_own_dialog(shot.kind))
                    .map(Into::into)
            });
            if let Some(reason) = reason {
                if scheme == SCHEMES[0] {
                    absent.push(json!({
                        "kind": shot.kind, "state": shot.state,
                        "platform": name, "reason": reason,
                    }));
                }
                continue;
            }
            let file = format!("{name}/{scheme}/{}.png", shot.id());
            let taken = picture(&mut *platform, &programs, name, scheme, shot).and_then(
                |(picture, scale)| {
                    picture.write(&directory.join(&file))?;
                    Ok((picture, scale))
                },
            );
            match taken {
                Ok((picture, scale)) => {
                    println!("{file} {}x{} @{scale}", picture.width, picture.height);
                    pictures.push(json!({
                        "kind": shot.kind, "state": shot.state, "platform": name,
                        "scheme": scheme, "file": file, "width": picture.width,
                        "height": picture.height, "scale": scale, "alt": shot.alt,
                        "revision": revision(),
                    }));
                }
                Err(error) => {
                    eprintln!("FAILED {file}: {error}");
                    failed.push(format!("{file}: {error}"));
                }
            }
            // Written again and again, so that a run that is stopped has a list.
            let list = json!({ "pictures": pictures, "missing": absent, "failed": failed });
            std::fs::write(
                directory.join(format!("gallery.{name}.json")),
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

/// The dialogs that the platform draws itself.
fn is_own_dialog(kind: &str) -> bool {
    matches!(kind, "Message" | "OpenDialog" | "SaveDialog")
}

/// A home with a folder of documents, for the dialogs of files to show.
fn invented_home() -> Result<std::path::PathBuf> {
    let home = std::env::temp_dir().join("nativane-gallery-home");
    let documents = home.join("Documents");
    std::fs::create_dir_all(documents.join("Archive"))?;
    for name in ["budget.txt", "meeting-notes.txt", "travel-plan.txt"] {
        std::fs::write(documents.join(name), "Invented for a picture.\n")?;
    }
    // Else GTK starts with the files that were used last, of which there are none.
    let settings = home.join(".config/glib-2.0/settings");
    std::fs::create_dir_all(&settings)?;
    std::fs::write(
        settings.join("keyfile"),
        "[org/gtk/gtk4/settings/file-chooser]\nstartup-mode='cwd'\n",
    )?;
    Ok(home)
}

/// One picture and its pixels for a point.
fn picture(
    platform: &mut dyn Platform,
    programs: &Programs,
    name: &str,
    scheme: &str,
    shot: &Shot,
) -> Result<(Picture, f64)> {
    let mut command = match shot.take {
        Take::Example => programs.example(shot.state),
        _ => programs.scene(&shot.id())?,
    };
    platform.scheme(scheme, &mut command)?;
    if matches!(shot.kind, "OpenDialog" | "SaveDialog") {
        let home = invented_home()?;
        command
            .current_dir(home.join("Documents"))
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"));
    }
    // While AppKit shows a dialog of its own, the application may be too busy
    // to answer the inspection, so it is not asked.
    let is_sheet = name == "appkit" && is_own_dialog(shot.kind);
    let mut app = App::start(command, &programs.nativane())?;
    let pid = app.pid();
    if is_sheet {
        // AppKit shows its own dialogs, and sometimes their window too, only
        // once the application is in front, which may take more than one try.
        let mut seen = Vec::new();
        let shown = app.wait_for("the dialog", |_| {
            platform.arrange(pid)?;
            seen = platform.windows(pid)?;
            Ok((seen.len() > 1).then_some(()))
        });
        shown.map_err(|error| format!("{error}, the windows are {seen:?}"))?;
    } else {
        app.wait_for("a window", |_| {
            Ok((!platform.windows(pid)?.is_empty()).then_some(()))
        })?;
        app.reach()?;
        platform.arrange(pid)?;
    }
    if shot.take == Take::Example {
        fill(&app, shot.state)?;
    }

    // GTK's screen has two pixels for a point by `GDK_SCALE`. The others say
    // it with the size of their own picture of a node.
    let own = |app: &App, target: &str| -> Result<(Picture, f64)> {
        let file = app.call(&["screenshot", target])?;
        let picture = Picture::read(file.as_slice())?;
        let scale = picture.width as f64 / app.frame(target)?[2];
        Ok((picture, (scale * 4.0).round() / 4.0))
    };
    // What the views of AppKit draw into a picture of their own has text that is
    // heavier than on the screen, and neither the rows of a table nor an
    // animation: there everything comes from the screen.
    let is_from_screen = name != "win32";
    if shot.take == Take::Area && !is_from_screen {
        open(platform, &mut app, shot, 1.0)?;
        return settled(|| own(&app, "shot"));
    }
    // Asked before anything is open, which could be in the way of it.
    let scale = match platform.screen_scale()? {
        Some(scale) => scale,
        None => own(&app, "main")?.1,
    };
    open(platform, &mut app, shot, scale)?;
    settled(|| {
        let windows = platform.windows(pid)?;
        let screen = platform.screen(pid)?;
        let main = *windows
            .iter()
            .max_by_key(|rect| rect.w * rect.h)
            .ok_or("no window")?;
        if shot.take == Take::Area {
            let area = in_window(&app, main, scale, "shot")?;
            return Ok((screen.cut(area, &windows), scale));
        }
        let mut shown = windows
            .iter()
            .copied()
            .reduce(Rect::union)
            .ok_or("no window")?;
        let bar = platform.menu_bar()?;
        let mut keep = windows.clone();
        let picture = match bar {
            // The open menu hangs below its bar: one part of the screen.
            Some(bar) if shot.open == Open::MenuBar => {
                keep.push(bar);
                let menus = windows.iter().filter(|rect| **rect != main);
                let wide = Rect {
                    w: (360.0 * scale) as i64,
                    ..bar
                };
                shown = menus.copied().fold(wide, Rect::union);
                screen.cut(shown, &keep)
            }
            // The bar is on top of the screen and the window in its middle:
            // the picture has the one above the other.
            // Those of the canvas and of the embedded page have no menus of their own.
            Some(bar)
                if shot.take == Take::Example && !matches!(shot.state, "chart" | "embedded") =>
            {
                let top = Rect { w: shown.w, ..bar };
                Picture::stack(&screen.cut(top, &[bar]), &screen.cut(shown, &keep))
            }
            _ => screen.cut(shown, &keep),
        };
        Ok((picture, scale))
    })
}

/// Where a node is on the screen. A window has no border below its content that
/// is wider than those at its sides.
fn in_window(app: &App, window: Rect, scale: f64, target: &str) -> Result<Rect> {
    let content = app.frame("main")?;
    let [x, y, width, height] = app.frame(target)?;
    let pixels = |length: f64| (length * scale).round() as i64;
    let side = (window.w - pixels(content[2])).max(0) / 2;
    Ok(Rect {
        x: window.x + side + pixels(x),
        y: window.bottom() - side - pixels(content[3]) + pixels(y),
        w: pixels(width),
        h: pixels(height),
    })
}

/// Takes pictures until two in a row are the same. An animation never is, so
/// after some seconds the last one does.
fn settled(mut take: impl FnMut() -> Result<(Picture, f64)>) -> Result<(Picture, f64)> {
    let mut last = take()?;
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(250));
        let next = take()?;
        let is_same = next.0 == last.0;
        last = next;
        if is_same {
            break;
        }
    }
    Ok(last)
}

/// Does what the user does before the picture, on a screen with `scale` pixels
/// for a point.
fn open(platform: &mut dyn Platform, app: &mut App, shot: &Shot, scale: f64) -> Result<()> {
    let pid = app.pid();
    let before = platform.windows(pid)?.len();
    match shot.open {
        Open::Nothing => return Ok(()),
        Open::Scroll => {
            app.call(&["scroll-to", "line-12"])?;
            return Ok(());
        }
        Open::Focus => {
            app.call(&["focus", "target"])?;
            return Ok(());
        }
        Open::List => {
            app.call(&["focus", "target"])?;
            let windows = platform.windows(pid)?;
            let main = *windows.first().ok_or("no window")?;
            let target = in_window(app, main, scale, "target")?;
            platform.open_list(pid, target.x + target.w / 2, target.y + target.h / 2)?;
        }
        Open::MenuBar => platform.key(pid, Key::Menu)?,
        Open::ContextMenu => {
            let windows = platform.windows(pid)?;
            let main = *windows
                .iter()
                .max_by_key(|rect| rect.w * rect.h)
                .ok_or("no window")?;
            let target = in_window(app, main, scale, "target")?;
            platform.context_click(target.x + target.w / 2, target.y + target.h / 2)?;
        }
    }
    app.wait_for("what opens", |_| {
        Ok((platform.windows(pid)?.len() > before).then_some(()))
    })
}

/// What a user has done in an example before its picture.
fn fill(app: &App, name: &str) -> Result<()> {
    match name {
        "contacts" => {
            let table = app.node("people")?;
            let key = table["rows"]["shown"][0]["key"]
                .as_str()
                .ok_or("the table has no row")?;
            app.call(&["set-value", "people", key])?;
        }
        "tasks" => {
            for task in ["Water the plants", "Book the train", "Send the invoice"] {
                app.call(&["set-value", "new", task])?;
                app.call(&["click", "add"])?;
            }
            app.call(&["toggle", "done-1"])?;
        }
        "counter" => {
            for _ in 0..3 {
                app.call(&["click", "increment"])?;
            }
        }
        // They start as they are to be seen.
        "chart" | "embedded" => {}
        other => return Err(format!("no steps for the example {other}").into()),
    }
    Ok(())
}

/// Puts the pictures of a run that has taken only some of them, or those of one
/// platform, among the others. What the run lacks stays as it was.
fn update(new: &Path, directory: &Path) -> Result<()> {
    merge(new)?;
    let (from, all) = (gallery(new)?, gallery(directory)?);
    let from = from.ok_or("the run has no pictures")?;
    let all = all.ok_or("there is no gallery.json to put them into")?;
    for picture in entries(&from, "pictures") {
        let file = picture["file"].as_str().ok_or("a picture has no file")?;
        let to = directory.join(file);
        std::fs::create_dir_all(to.parent().ok_or("no directory")?)?;
        std::fs::copy(new.join(file), to)?;
    }
    // `gallery.json` says what is there: the lists of the platforms may be older
    // than it, or missing, as in the branch `site-media`.
    for platform in PLATFORMS {
        let list = joined(&of_platform(&all, platform), &of_platform(&from, platform));
        if !is_empty(&list) {
            write_json(&directory.join(format!("gallery.{platform}.json")), &list)?;
        }
    }
    println!("{} new", entries(&from, "pictures").len());
    merge(directory)
}

/// The list of a platform after a run that gave `new`: what the run tells of a
/// picture takes the place of what was told before, and the rest stays.
fn joined(old: &Value, new: &Value) -> Value {
    let has = |list: &[Value], one: &Value, keys: &[&str]| {
        let is_same = |other: &Value| keys.iter().all(|key| one[*key] == other[*key]);
        list.iter().any(is_same)
    };
    let taken = entries(new, "pictures");
    let mut pictures = entries(old, "pictures");
    pictures.retain(|one| !has(&taken, one, &["file"]));
    pictures.extend(taken.iter().cloned());

    // A picture that is there needs no reason: some come from another machine than
    // that of the run, such as the dialogs of macOS.
    let shot = ["kind", "state"];
    let reasons = entries(new, "missing");
    let mut missing = entries(old, "missing");
    missing.retain(|one| !has(&reasons, one, &shot));
    missing.extend(reasons);
    missing.retain(|one| !has(&pictures, one, &shot));

    let failures = entries(new, "failed");
    let mut failed = entries(old, "failed");
    failed.retain(|one| {
        let file = file_of(one);
        !taken.iter().any(|picture| picture["file"] == *file)
            && !failures.iter().any(|other| file_of(other) == file)
    });
    failed.extend(failures);
    json!({ "pictures": pictures, "missing": missing, "failed": failed })
}

/// Whether a list tells of nothing: no picture, no reason and no failure.
fn is_empty(list: &Value) -> bool {
    ["pictures", "missing", "failed"]
        .iter()
        .all(|key| entries(list, key).is_empty())
}

/// One `gallery.json` of the lists of the platforms. Of a platform without a list
/// it keeps what it had.
fn merge(directory: &Path) -> Result<()> {
    let before = gallery(directory)?;
    let (mut pictures, mut absent, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    let mut platforms = Vec::new();
    for platform in PLATFORMS {
        let file = directory.join(format!("gallery.{platform}.json"));
        let list = match (read_json(&file)?, &before) {
            (Some(list), _) => list,
            (None, Some(before)) => of_platform(before, platform),
            (None, None) => Value::Null,
        };
        if entries(&list, "pictures").is_empty() {
            println!("no pictures of {platform}");
        }
        if is_empty(&list) {
            continue;
        }
        pictures.append(&mut entries(&list, "pictures"));
        absent.append(&mut entries(&list, "missing"));
        failed.append(&mut entries(&list, "failed"));
        platforms.push(platform);
    }
    let gallery = json!({
        "platforms": platforms, "pictures": pictures,
        "missing": absent, "failed": failed,
    });
    write_json(&directory.join("gallery.json"), &gallery)?;
    println!("{} pictures of {platforms:?}", pictures.len());
    Ok(())
}

/// The `gallery.json` of a directory, if it has one.
fn gallery(directory: &Path) -> Result<Option<Value>> {
    read_json(&directory.join("gallery.json"))
}

/// What is in a file, if it is there. One that cannot be read is an error, or its
/// pictures would be taken for lost.
fn read_json(file: &Path) -> Result<Option<Value>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some(serde_json::from_str(&text)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn entries(list: &Value, key: &str) -> Vec<Value> {
    list[key].as_array().cloned().unwrap_or_default()
}

/// The file that a failure is about: a failure is a text that begins with it.
fn file_of(failure: &Value) -> &str {
    let text = failure.as_str().unwrap_or_default();
    text.split_once(": ").map_or(text, |(file, _)| file)
}

/// The part of a `gallery.json` that is the list of one platform.
fn of_platform(all: &Value, platform: &str) -> Value {
    let of = |key| {
        let mut list = entries(all, key);
        list.retain(|one| one["platform"] == platform);
        list
    };
    let mut failed = entries(all, "failed");
    failed.retain(|one| file_of(one).starts_with(&format!("{platform}/")));
    json!({ "pictures": of("pictures"), "missing": of("missing"), "failed": failed })
}

fn write_json(file: &Path, value: &Value) -> Result<()> {
    Ok(std::fs::write(file, serde_json::to_string_pretty(value)?)?)
}
