//! A running application and the command `nativane`, which reaches it.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::Result;

/// How long anything that is waited for may take.
const PATIENCE: Duration = Duration::from_secs(30);

/// The programs that are built next to this one.
pub struct Programs {
    directory: PathBuf,
}

impl Programs {
    pub fn beside_this_one() -> Result<Programs> {
        let this = std::env::current_exe()?;
        let directory = this.parent().ok_or("no directory of this program")?.into();
        Ok(Programs { directory })
    }

    fn program(&self, name: &str) -> PathBuf {
        self.directory
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    /// The application that shows the interface of the shot `id`.
    pub fn scene(&self, id: &str) -> Result<Command> {
        let mut command = Command::new(std::env::current_exe()?);
        command.env("NATIVANE_GALLERY", id);
        Ok(command)
    }

    pub fn example(&self, name: &str) -> Command {
        let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        Command::new(self.directory.join("examples").join(file))
    }

    /// An application of `site/showcase`.
    pub fn showcase(&self, name: &str) -> Command {
        Command::new(self.program(name))
    }

    pub fn nativane(&self) -> PathBuf {
        self.program("nativane")
    }
}

/// An application, which ends with this object.
pub struct App {
    child: Child,
    nativane: PathBuf,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl App {
    pub fn start(mut command: Command, nativane: &Path) -> Result<App> {
        let child = command
            .env("NATIVANE_INSPECT", "1")
            .stdout(Stdio::null())
            .spawn()?;
        Ok(App {
            child,
            nativane: nativane.into(),
        })
    }

    /// Waits until the command `nativane` reaches the application.
    pub fn reach(&mut self) -> Result<()> {
        let mut last = String::new();
        let reached = self.wait_for("the application", |app| {
            Ok(app
                .call(&["tree"])
                .map_err(|error| last = error.to_string())
                .ok())
        });
        reached.map_err(|error| format!("{error}: {last}"))?;
        Ok(())
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn wait_for<T>(
        &mut self,
        what: &str,
        mut find: impl FnMut(&mut App) -> Result<Option<T>>,
    ) -> Result<T> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(found) = find(self)? {
                return Ok(found);
            }
            if let Some(status) = self.child.try_wait()? {
                return Err(
                    format!("waited for {what}, but the application ended: {status}").into(),
                );
            }
            if Instant::now() > deadline {
                return Err(format!("waited too long for {what}").into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Runs `nativane` for this application and returns what it prints.
    pub fn call(&self, arguments: &[&str]) -> Result<Vec<u8>> {
        let output = Command::new(&self.nativane)
            .args(["--pid", &self.pid().to_string()])
            .args(arguments)
            .output()?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr);
            return Err(format!("nativane {}: {message}", arguments.join(" ")).into());
        }
        Ok(output.stdout)
    }

    pub fn node(&self, target: &str) -> Result<Value> {
        let answer: Value = serde_json::from_slice(&self.call(&["--json", "node", target])?)?;
        Ok(answer.get("node").cloned().unwrap_or(answer))
    }

    /// `[x, y, width, height]` of the node in its window.
    pub fn frame(&self, target: &str) -> Result<[f64; 4]> {
        let node = self.node(target)?;
        let frame = serde_json::from_value(node["window_frame"].clone())
            .map_err(|_| format!("{target} has no frame: {node}"))?;
        Ok(frame)
    }
}
