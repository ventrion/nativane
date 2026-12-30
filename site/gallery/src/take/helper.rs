//! Windows and macOS: a script of the platform reads the screen and acts as the
//! user, `screen.ps1` or `screen.swift`. Both take the same arguments.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::image::{Picture, Rect};
use super::{Key, Platform, Result};

pub struct Helper {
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
            command: command.map(String::from).into(),
            directory: directory.into(),
        }
    }

    /// `program` is `screen.swift`, compiled.
    pub fn macos(program: String, directory: &Path) -> Helper {
        Helper {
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
        self.run(&["scheme", scheme])?;
        Ok(())
    }

    fn windows(&mut self, pid: u32) -> Result<Vec<Rect>> {
        self.rects(&["windows", &pid.to_string()])
    }

    fn screen(&mut self) -> Result<Picture> {
        let file = self.directory.join("screen.png");
        self.run(&["screen", &file.to_string_lossy()])?;
        Picture::read(std::fs::File::open(&file)?)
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

    fn context_click(&mut self, x: i64, y: i64) -> Result<()> {
        self.run(&["context", &x.to_string(), &y.to_string()])?;
        Ok(())
    }
}
