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

/// What the generator of extensions puts into each of its files.
const MARK: &str = "@generated";

/// Like [`update`], for a directory that also has files written by hand: a file without a
/// line with `@generated` is not replaced. Either all files are written or, as far as
/// renaming them can tell, none.
pub fn update_generated(
    root: &Path,
    files: Vec<(String, String)>,
    check: bool,
) -> Result<Vec<String>, WriteError> {
    let mut stale = Vec::new();
    let mut written = Vec::new();
    for (path, content) in files {
        let failed = |source| WriteError {
            path: path.clone(),
            source,
        };
        let current = match fs::read(root.join(&path)) {
            Ok(current) => Some(current),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(failed(e)),
        };
        if current.as_deref() == Some(content.as_bytes()) {
            continue;
        }
        let by_hand = current.is_some_and(|c| !String::from_utf8_lossy(&c).contains(MARK));
        if by_hand && !check {
            let why = "it has no line with `@generated`, so it is not replaced; move it away";
            return Err(failed(io::Error::new(ErrorKind::AlreadyExists, why)));
        }
        stale.push(path.clone());
        written.push((path, content));
    }
    if check {
        return Ok(stale);
    }
    // All are written beside their places first, so that a failure changes no file.
    let beside = |path: &str| root.join(format!("{path}.nativane-new"));
    let discard = |count: usize| {
        for (path, _) in written.iter().take(count) {
            // What cannot be removed stays, and the next run writes over it.
            let _ = fs::remove_file(beside(path));
        }
    };
    for (at, (path, content)) in written.iter().enumerate() {
        let file = beside(path);
        let write = fs::create_dir_all(file.parent().unwrap_or(root))
            .and_then(|()| fs::write(&file, content));
        if let Err(source) = write {
            discard(at + 1);
            let path = path.clone();
            return Err(WriteError { path, source });
        }
    }
    for (path, _) in &written {
        if let Err(source) = fs::rename(beside(path), root.join(path)) {
            discard(written.len());
            let path = path.clone();
            return Err(WriteError { path, source });
        }
    }
    Ok(stale)
}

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
