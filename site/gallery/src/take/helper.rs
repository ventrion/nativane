//! Windows and macOS: a script of the platform reads the screen and acts as the
//! user, `screen.ps1` or `screen.swift`. Both take the same arguments.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::image::{Picture, Rect};
use super::{Key, Platform, Result};

pub struct Helper {
    /// Whether each window is pictured alone, as macOS can.
    has_layers: bool,
    /// The look that the session has been set to.
    scheme: Option<String>,
    /// The program and its first arguments.
    command: Vec<String>,
    directory: PathBuf,
}

impl Helper {
    pub fn windows(directory: &Path) -> Helper {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/screen.ps1");
        let command = [
            "pwsh",
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            script,
        ];
        Helper {
            has_layers: false,
            scheme: None,
            command: command.map(String::from).into(),
            directory: directory.into(),
        }
    }

    /// `program` is `screen.swift`, compiled.
    pub fn macos(program: String, directory: &Path) -> Helper {
        Helper {
            has_layers: true,
            scheme: None,
            command: vec![program],
            directory: directory.into(),
        }
    }

    fn run(&self, arguments: &[&str]) -> Result<String> {
        let output = Command::new(&self.command[0])
            .args(&self.command[1..])
            .args(arguments)
            .output()?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr);
            return Err(format!("screen helper {}: {message}", arguments.join(" ")).into());
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn rects(&self, arguments: &[&str]) -> Result<Vec<Rect>> {
        let text = self.run(arguments)?;
        let rect = |line: &str| {
            let mut numbers = line.split_whitespace().map(str::parse::<i64>);
            let mut next = || numbers.next().and_then(std::result::Result::ok);
            Some(Rect {
                x: next()?,
                y: next()?,
                w: next()?,
                h: next()?,
            })
        };
        Ok(text.lines().filter_map(rect).collect())
    }
}

impl Platform for Helper {
    fn scheme(&mut self, scheme: &str, _: &mut Command) -> Result<()> {
        // A setting of the session, which only a runner may change.
        if std::env::var_os("CI").is_none() {
            return Err("this changes the look of the whole session: run it on a runner".into());
        }
        // Once for each look: on macOS it takes long, the dark one most of all.
        if self.scheme.as_deref() != Some(scheme) {
            self.run(&["scheme", scheme])?;
            self.scheme = Some(scheme.into());
        }
        Ok(())
    }

    fn windows(&mut self, pid: u32) -> Result<Vec<Rect>> {
        self.rects(&["windows", &pid.to_string()])
    }

    fn no_own_dialogs(&mut self) -> Result<Option<&'static str>> {
        if !self.has_layers || self.run(&["icon"])?.trim() == "answered" {
            return Ok(None);
        }
        // AppKit waits for the icon of the application before it shows such a dialog,
        // and the IconServices of this Mac do not answer.
        Ok(Some(
            "the Mac that takes the pictures cannot show this dialog",
        ))
    }

    fn screen_scale(&mut self) -> Result<Option<f64>> {
        if !self.has_layers {
            return Ok(None);
        }
        Ok(Some(self.run(&["scale"])?.trim().parse()?))
    }

    fn screen(&mut self, pid: u32) -> Result<Picture> {
        let file = self.directory.join("screen.png");
        self.run(&["screen", &file.to_string_lossy()])?;
        let screen = Picture::read(std::fs::File::open(&file)?)?;
        if !self.has_layers {
            return Ok(screen);
        }
        let mut composed = Picture::empty(screen.width, screen.height);
        if let Some(bar) = self.menu_bar()? {
            composed.put(&screen.cut(bar, &[bar]), bar.x, bar.y);
        }
        let directory = self.directory.to_string_lossy().into_owned();
        let layers = self.run(&["layers", &pid.to_string(), &directory])?;
        for line in layers.lines() {
            let words: Vec<&str> = line.splitn(5, ' ').collect();
            let [x, y, _, _, file] = words[..] else {
                return Err(format!("no layer: {line}").into());
            };
            let layer = Picture::read(std::fs::File::open(file)?)?;
            composed.put(&layer, x.parse()?, y.parse()?);
            std::fs::remove_file(file)?;
        }
        Ok(composed)
    }

    fn menu_bar(&mut self) -> Result<Option<Rect>> {
        Ok(self.rects(&["menubar"])?.first().copied())
    }

    fn arrange(&mut self, pid: u32) -> Result<()> {
        self.run(&["arrange", &pid.to_string()])?;
        Ok(())
    }

    fn key(&mut self, pid: u32, key: Key) -> Result<()> {
        let key = match key {
            Key::Menu => "menu",
            Key::List => "list",
        };
        self.run(&["key", &pid.to_string(), key])?;
        Ok(())
    }

    fn open_list(&mut self, pid: u32, x: i64, y: i64) -> Result<()> {
        if !self.has_layers {
            return self.key(pid, Key::List);
        }
        // Space opens it only with the setting "Keyboard navigation".
        self.run(&["press", &x.to_string(), &y.to_string()])?;
        Ok(())
    }

    fn context_click(&mut self, x: i64, y: i64) -> Result<()> {
        self.run(&["context", &x.to_string(), &y.to_string()])?;
        Ok(())
    }
}
