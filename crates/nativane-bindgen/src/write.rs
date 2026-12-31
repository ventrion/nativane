use std::io::{self, ErrorKind};
use std::path::Path;
use std::{error, fmt, fs};

/// A generated file that cannot be read or written.
#[derive(Debug)]
pub struct WriteError {
    /// Its path below the directory.
    pub path: String,
    /// What is wrong with it.
    pub source: io::Error,
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.source)
    }
}

impl error::Error for WriteError {}

/// Writes those of the files, each with its path below `root` and its content, that are not
/// up to date, or with `check` only looks at them. Returns their paths.
pub fn update(
    root: &Path,
    files: Vec<(String, String)>,
    check: bool,
) -> Result<Vec<String>, WriteError> {
    let mut stale = Vec::new();
    for (path, content) in files {
        let file = root.join(&path);
        let write = || {
            fs::create_dir_all(file.parent().unwrap_or(root))?;
            fs::write(&file, &content)
        };
        let is_stale = match fs::read_to_string(&file) {
            Ok(current) => Ok(current != content),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
            Err(e) => Err(e),
        };
        let result = match is_stale {
            Ok(true) if !check => write().map(|()| true),
            other => other,
        };
        match result {
            Ok(true) => stale.push(path),
            Ok(false) => {}
            Err(source) => return Err(WriteError { path, source }),
        }
    }
    Ok(stale)
}
